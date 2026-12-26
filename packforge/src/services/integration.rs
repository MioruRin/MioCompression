//! Product adapters for shell state. Serial work advances without a window pump.
use crate::{assoc, background, Wake};
use std::sync::{mpsc, Arc};
pub struct IntegrationSnapshot {
    pub associations: (assoc::State, usize, Vec<bool>, Vec<bool>),
    pub menu: (bool, bool),
}
pub trait Integration: Send + Sync {
    fn query(&self) -> IntegrationSnapshot;
    fn menu(&self, install: bool) -> anyhow::Result<String>;
    fn associate(&self, op: &assoc::Op, paint: bool) -> anyhow::Result<String>;
    fn defaults(&self);
}
pub struct Windows;
impl Integration for Windows {
    fn query(&self) -> IntegrationSnapshot {
        IntegrationSnapshot {
            associations: (
                assoc::state(),
                assoc::registered_count(),
                assoc::registered_exts(),
                assoc::default_exts(),
            ),
            menu: (crate::menu::installed(), crate::menu::available()),
        }
    }
    fn menu(&self, install: bool) -> anyhow::Result<String> {
        if install {
            crate::menu::install()
        } else {
            crate::menu::uninstall()
        }
    }
    fn associate(&self, op: &assoc::Op, paint: bool) -> anyhow::Result<String> {
        assoc::run_op(op, paint)
    }
    fn defaults(&self) {
        assoc::open_default_apps()
    }
}

pub fn read(host: Arc<dyn Integration>, wake: Wake) -> mpsc::Receiver<IntegrationSnapshot> {
    background(wake, move || host.query())
}
pub fn menu(
    host: Arc<dyn Integration>,
    install: bool,
    wake: Wake,
) -> mpsc::Receiver<Result<String, String>> {
    background(wake, move || {
        host.menu(install).map_err(|e| format!("{e:#}"))
    })
}
pub struct ResultEvent {
    pub result: Result<String, String>,
    pub icon: Option<crate::icons::Family>,
}
struct Worker {
    tx: mpsc::Sender<(assoc::Op, bool)>,
    rx: mpsc::Receiver<ResultEvent>,
}
#[derive(Default)]
pub struct Associations {
    worker: Option<Worker>,
    pending: usize,
}
impl Associations {
    pub fn busy(&self) -> bool {
        self.pending != 0
    }
    pub fn enqueue(
        &mut self,
        host: Arc<dyn Integration>,
        op: assoc::Op,
        paint: bool,
        wake: Wake,
    ) -> Result<(), String> {
        let worker = self.worker.get_or_insert_with(|| {
            let (tx, rx) = mpsc::channel();
            let (done, events) = mpsc::channel();
            std::thread::spawn(move || {
                while let Ok((op, paint)) = rx.recv() {
                    let _notify = crate::Notify(wake.clone());
                    let icon = if let assoc::Op::FileIcons(family) = &op {
                        Some(*family)
                    } else {
                        None
                    };
                    let result = host.associate(&op, paint).map_err(|e| format!("{e:#}"));
                    if done.send(ResultEvent { result, icon }).is_err() {
                        break;
                    }
                }
            });
            Worker { tx, rx: events }
        });
        worker
            .tx
            .send((op, paint))
            .map_err(|_| "文件关联操作已中断".to_owned())?;
        self.pending += 1;
        Ok(())
    }
    pub fn poll(&mut self) -> Option<ResultEvent> {
        match self.worker.as_ref()?.rx.try_recv() {
            Ok(event) => {
                self.pending -= 1;
                Some(event)
            }
            Err(mpsc::TryRecvError::Empty) => None,
            Err(_) => {
                self.worker = None;
                self.pending = 0;
                Some(ResultEvent {
                    result: Err("文件关联操作已中断".into()),
                    icon: None,
                })
            }
        }
    }
}

#[derive(Default)]
pub struct Changes {
    pub reg: Vec<bool>,
    pub def: Vec<bool>,
    pub toggle_reg: Vec<usize>,
    pub toggle_def: Vec<usize>,
    pub do_register: bool,
    pub do_unregister: bool,
    pub clear_all_default: bool,
    pub set_all_default: bool,
    pub open_settings: bool,
    pub menu_install: bool,
    pub menu_uninstall: bool,
}
pub struct Plan {
    pub operations: Vec<assoc::Op>,
    pub expected: Vec<String>,
    pub reg: Vec<bool>,
    pub def: Vec<bool>,
    pub open_settings: bool,
    pub menu: Option<bool>,
}
pub fn plan(changes: Changes) -> Option<Plan> {
    let mut operations = Vec::new();
    if !changes.requested() {
        return None;
    }
    let Changes {
        mut reg,
        mut def,
        toggle_reg,
        toggle_def,
        do_register,
        do_unregister,
        clear_all_default,
        set_all_default,
        open_settings,
        menu_install,
        menu_uninstall,
    } = changes;
    let kinds = assoc::KINDS;
    if reg.len() != kinds.len()
        || def.len() != kinds.len()
        || toggle_reg
            .iter()
            .chain(&toggle_def)
            .any(|&i| i >= kinds.len())
    {
        return None;
    }
    for &i in &toggle_reg {
        if !reg[i] {
            def[i] = false;
        }
    }
    for &i in &toggle_def {
        if def[i] {
            reg[i] = true;
        }
    }
    if do_register {
        // 一个都没勾时按全部处理（首次启用 / 图标丢失后的修复），否则只应用勾选
        if !reg.iter().any(|&b| b) {
            reg.iter_mut().for_each(|b| *b = true);
        }
        operations.push(crate::assoc::Op::Register(reg.clone()));
    }
    if do_unregister {
        reg.iter_mut().for_each(|b| *b = false);
        def.iter_mut().for_each(|b| *b = false);
        operations.push(crate::assoc::Op::Unregister);
    }
    if !toggle_reg.is_empty() {
        operations.push(crate::assoc::Op::Register(reg.clone()));
    }
    if !toggle_def.is_empty() {
        operations.push(crate::assoc::Op::SetDefault(
            toggle_def
                .iter()
                .map(|&i| (kinds[i].ext.to_string(), def[i]))
                .collect(),
        ));
    }
    if set_all_default {
        def.iter_mut().for_each(|b| *b = true);
        reg.iter_mut().for_each(|b| *b = true);
        operations.push(crate::assoc::Op::SetDefault(
            kinds.iter().map(|k| (k.ext.to_string(), true)).collect(),
        ));
    }
    if clear_all_default {
        def.iter_mut().for_each(|b| *b = false);
        operations.push(crate::assoc::Op::ClearDefaults);
    }
    // 记下这次设为默认的格式：后台写完后核对系统有没有把 UserChoice 改回去
    let mut expect_on: Vec<String> = Vec::new();
    for &i in &toggle_def {
        if def[i] {
            expect_on.push(kinds[i].ext.to_string());
        }
    }
    if set_all_default {
        expect_on.extend(kinds.iter().map(|k| k.ext.to_string()));
    }

    Some(Plan {
        operations,
        expected: expect_on,
        reg,
        def,
        open_settings,
        menu: if menu_install {
            Some(true)
        } else if menu_uninstall {
            Some(false)
        } else {
            None
        },
    })
}
impl Changes {
    fn requested(&self) -> bool {
        !self.toggle_reg.is_empty()
            || !self.toggle_def.is_empty()
            || self.do_register
            || self.do_unregister
            || self.clear_all_default
            || self.set_all_default
            || self.open_settings
            || self.menu_install
            || self.menu_uninstall
    }
}

#[derive(Default)]
pub struct Expectations(Vec<(String, std::time::Instant)>);
impl Expectations {
    pub fn add(&mut self, extensions: Vec<String>) {
        for ext in extensions {
            self.0.retain(|(x, _)| x != &ext);
            self.0.push((ext, std::time::Instant::now()))
        }
    }
    pub fn check(&mut self, def: &[bool]) -> Vec<String> {
        let mut refused = Vec::new();
        self.0.retain(|(ext, t0)| {
            let Some(i) = crate::assoc::KINDS.iter().position(|k| k.ext == ext) else {
                return false;
            };
            if def.get(i).copied().unwrap_or(false) {
                // 3 秒后仍然成立才算真的写住了
                return t0.elapsed() < std::time::Duration::from_secs(3);
            }
            // 刚写完就读，Explorer 还没来得及校验；给它 1.2 秒
            if t0.elapsed() < std::time::Duration::from_millis(1200) {
                return true;
            }
            refused.push(format!(".{ext}"));
            false
        });

        refused
    }
}
#[test]
fn association_plan_validates_indices_and_orders_dependencies() {
    let n = assoc::KINDS.len();
    let mut c = Changes {
        reg: vec![false; n],
        def: vec![true; n],
        toggle_def: vec![n],
        ..Default::default()
    };
    assert!(plan(c).is_none());
    c = Changes {
        reg: vec![false; n],
        def: vec![true; n],
        toggle_def: vec![0],
        toggle_reg: vec![1],
        ..Default::default()
    };
    let p = plan(c).unwrap();
    assert!(p.reg[0]);
    assert!(!p.def[1]);
    assert_eq!(p.expected, [assoc::KINDS[0].ext]);
    assert!(matches!(
        p.operations.as_slice(),
        [assoc::Op::Register(_), assoc::Op::SetDefault(_)]
    ))
}

#[test]
fn association_worker_keeps_order_without_polling_the_view() {
    struct Mock(mpsc::Sender<assoc::Op>);
    impl Integration for Mock {
        fn query(&self) -> IntegrationSnapshot {
            unreachable!()
        }
        fn menu(&self, _: bool) -> anyhow::Result<String> {
            unreachable!()
        }
        fn associate(&self, op: &assoc::Op, _: bool) -> anyhow::Result<String> {
            self.0.send(op.clone()).unwrap();
            Ok(String::new())
        }
        fn defaults(&self) {
            unreachable!()
        }
    }
    let (tx, rx) = mpsc::channel();
    let host = Arc::new(Mock(tx));
    let mut jobs = Associations::default();
    let ops = [
        assoc::Op::Register(vec![true]),
        assoc::Op::ClearDefaults,
        assoc::Op::Unregister,
    ];
    for op in &ops {
        jobs.enqueue(host.clone(), op.clone(), true, Arc::new(|| {}))
            .unwrap()
    }
    for op in ops {
        assert_eq!(
            rx.recv_timeout(std::time::Duration::from_secs(2)).unwrap(),
            op
        )
    }
}
