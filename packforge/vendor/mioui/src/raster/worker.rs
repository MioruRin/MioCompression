//! A single compositor thread per host. Each viewport has one replaceable
//! pending display list. Input, application updates and captures never coalesce.
use super::*;
use ::windows::Win32::System::Com::{CoInitializeEx, CoUninitialize, COINIT_MULTITHREADED};
use std::{
    sync::{
        mpsc::{self, Sender},
        Mutex,
    },
    thread,
    time::Instant,
};

use raw_window_handle::RawWindowHandle;
struct State {
    info: Arc<DeviceInfo>,
    stats: Statistics,
    failed: Option<Error>,
}
struct Job {
    window: isize,
    size: [u32; 2],
    dpi: f32,
    clear: [f32; 4],
    list: Vec<ClippedShape>,
    planes: Vec<render::Plane>,
    capture: bool,
    force: bool,
}
type Reply = Sender<Result<Option<Vec<u8>>>>;
type Slot = Arc<Mutex<Option<Job>>>;
enum Message {
    Latest(Slot),
    Barrier(Job, Reply),
    Retire(isize, Sender<()>),
}
#[derive(Clone)]
pub(crate) struct Worker {
    send: Sender<Message>,
    state: Arc<Mutex<State>>,
}
struct Port {
    _owner: desktop::NativeWindow,
    window: isize,
    worker: Worker,
    slot: Slot,
}
impl Drop for Port {
    fn drop(&mut self) {
        // Release the composition target before the host releases the HWND.
        self.slot.lock().unwrap().take();
        let (tx, rx) = mpsc::channel();
        if self
            .worker
            .send
            .send(Message::Retire(self.window, tx))
            .is_ok()
        {
            let _ = rx.recv();
        }
    }
}
impl render::Target for Port {
    fn supports_composition(&self) -> bool {
        true
    }
    fn submit(&self, frame: render::Frame) -> render::Result<Option<Vec<u8>>> {
        let render::Frame {
            size,
            dpi,
            clear,
            list,
            planes,
            capture,
            force,
        } = frame;
        let job = Job {
            window: self.window,
            size,
            dpi,
            clear,
            list,
            planes,
            capture,
            force,
        };
        let mut state = self.worker.state.lock().unwrap();
        if let Some(e) = &state.failed {
            return Err(e.clone().into());
        }
        state.stats.submitted += 1;
        if capture || force {
            drop(state);
            let (tx, rx) = mpsc::channel();
            self.worker
                .send
                .send(Message::Barrier(job, tx))
                .map_err(|_| Error::from(E_FAIL))?;
            return Ok(rx.recv().map_err(|_| Error::from(E_FAIL))??);
        }
        if self.slot.lock().unwrap().replace(job).is_some() {
            state.stats.superseded += 1;
        } else {
            self.worker
                .send
                .send(Message::Latest(self.slot.clone()))
                .map_err(|_| Error::from(E_FAIL))?;
        }
        Ok(None)
    }
}
struct Surface {
    target: IDCompositionTarget,
    base: composition::Plane,
    children: Vec<composition::Plane>,
}
struct Scene {
    views: HashMap<isize, Surface>,
    comp: IDCompositionDesktopDevice,
    device: Device,
}
struct Submitted {
    pixels: u64,
    changed: bool,
    readback: Option<Vec<u8>>,
}
impl Scene {
    fn new(options: Options) -> Result<Self> {
        options.open_with(|kind| Self::create(options, kind))
    }
    fn create(options: Options, kind: render::Device) -> Result<Self> {
        let device = Device::create(options, kind)?;
        let comp = unsafe { DCompositionCreateDevice2(&device.d2d)? };
        Ok(Self {
            views: HashMap::new(),
            comp,
            device,
        })
    }
    fn present(&mut self, j: &Job) -> Result<Submitted> {
        #[cfg(feature = "profiling")]
        let _phase = crate::profile::span(crate::profile::Phase::Present);
        let full = [0, 0, j.size[0], j.size[1]];
        let mut result = Submitted {
            pixels: 0,
            changed: false,
            readback: None,
        };
        let comp = &self.comp;
        let view = match self.views.entry(j.window) {
            std::collections::hash_map::Entry::Vacant(e) => unsafe {
                let target = comp.CreateTargetForHwnd(HWND(j.window as *mut _), true)?;
                let base = composition::Plane::new(comp, full, j.dpi, None, false)?;
                target.SetRoot(&base.visual)?;
                e.insert(Surface {
                    target,
                    base,
                    children: Vec::new(),
                })
            },
            std::collections::hash_map::Entry::Occupied(e) => e.into_mut(),
        };
        if view.base.area != full {
            view.base = composition::Plane::new(comp, full, j.dpi, None, false)?;
            unsafe {
                view.target.SetRoot(&view.base.visual)?;
            }
            view.children.clear();
        }
        // Bound intermediate surfaces even for custom, deeply nested scenes.
        // Captures always flatten at layout coordinates.
        let planes = if j.capture
            || j.planes.len() > 6
            || j.planes.iter().any(|p| p.start >= j.list.len())
            || j.planes.windows(2).any(|p| p[0].start >= p[1].start)
        {
            &[][..]
        } else {
            &j.planes
        };
        let end = planes.first().map_or(j.list.len(), |p| p.start);
        Self::draw(
            &mut self.device,
            &mut view.base,
            j,
            &j.list[..end],
            j.clear,
            &mut result,
        )?;
        let mut reorder = view.children.len() != planes.len();
        for (i, p) in planes.iter().enumerate() {
            let end = planes.get(i + 1).map_or(j.list.len(), |p| p.start);
            let list = &j.list[p.start..end];
            let area = composition::bounds(j.size, j.dpi, list);
            if let Some(v) = view.children.get_mut(i) {
                let play = v.transition != p.transition;
                if play || v.area != area || v.dpi != j.dpi {
                    *v = composition::Plane::new(comp, area, j.dpi, p.transition, play)?;
                    reorder = true;
                }
            } else {
                view.children.push(composition::Plane::new(
                    comp,
                    area,
                    j.dpi,
                    p.transition,
                    true,
                )?);
            }
            Self::draw(
                &mut self.device,
                &mut view.children[i],
                j,
                list,
                [0.; 4],
                &mut result,
            )?;
        }
        unsafe {
            if reorder {
                view.base.visual.RemoveAllVisuals()?;
                view.children.truncate(planes.len());
                for v in &view.children {
                    view.base
                        .visual
                        .AddVisual(&v.visual, true, None::<&IDCompositionVisual>)?;
                }
            }
            result.changed = reorder || result.pixels > 0;
            if result.changed {
                #[cfg(feature = "profiling")]
                let _phase = crate::profile::span(crate::profile::Phase::Commit);
                comp.Commit()?;
            }
        }
        Ok(result)
    }
    fn draw(
        device: &mut Device,
        plane: &mut composition::Plane,
        j: &Job,
        list: &[ClippedShape],
        clear: [f32; 4],
        result: &mut Submitted,
    ) -> Result<()> {
        let areas = plane
            .damage
            .update(j.size, j.dpi, clear, list, j.force || j.capture);
        let [l, t, r, b] = plane.area;
        unsafe {
            for [x, y, w, h] in areas {
                let area = [l.max(x), t.max(y), r.min(w), b.min(h)];
                let [left, top, right, bottom] = area;
                if left >= right || top >= bottom {
                    continue;
                }
                if result.pixels == 0 {
                    device.d3d.GetDeviceRemovedReason()?;
                    device.resources.collect();
                }
                let mut offset = POINT::default();
                // BeginDraw is relative to this cropped surface. Commands and
                // damage remain in absolute window coordinates.
                let region = RECT {
                    left: (left - l) as i32,
                    top: (top - t) as i32,
                    right: (right - l) as i32,
                    bottom: (bottom - t) as i32,
                };
                let dc: ID2D1DeviceContext = plane.surface.BeginDraw(Some(&region), &mut offset)?;
                let drawn = device
                    .resources
                    .draw(
                        &dc,
                        plane.damage.visible(list, area),
                        j.dpi,
                        clear,
                        area,
                        offset,
                    )
                    .and_then(|_| {
                        if j.capture {
                            result.readback = Some(Device::readback(&dc, j.size, offset)?)
                        }
                        Ok(())
                    });
                drop(dc);
                plane.surface.EndDraw()?;
                drawn?;
                result.pixels += u64::from(right - left) * u64::from(bottom - top);
            }
        }
        Ok(())
    }
}
impl render::Backend<desktop::NativeWindow> for Worker {
    fn attach(&self, owner: desktop::NativeWindow) -> render::Result<Box<dyn render::Target>> {
        let RawWindowHandle::Win32(handle) = owner.window_handle()?.as_raw() else {
            return Err("Direct2D requires a Win32 window".into());
        };
        Ok(Box::new(Port {
            window: handle.hwnd.get(),
            _owner: owner,
            worker: self.clone(),
            slot: Default::default(),
        }))
    }
    fn info(&self) -> Arc<DeviceInfo> {
        self.state.lock().unwrap().info.clone()
    }
    fn adapters(&self) -> render::Result<Vec<Adapter>> {
        Ok(super::adapters()?)
    }
    fn stats(&self) -> Statistics {
        self.state.lock().unwrap().stats
    }
}
impl Worker {
    pub fn new(options: Options, ctx: Context) -> Result<Self> {
        let (send, recv) = mpsc::channel();
        let (ready, start) = mpsc::channel();
        thread::Builder::new()
            .name("MioUI compositor".into())
            .spawn(move || {
                if let Err(e) = unsafe { CoInitializeEx(None, COINIT_MULTITHREADED).ok() } {
                    let _ = ready.send(Err(e));
                    return;
                }
                struct Apartment;
                impl Drop for Apartment {
                    fn drop(&mut self) {
                        unsafe { CoUninitialize() }
                    }
                }
                let _apartment = Apartment;
                let mut scene = match Scene::new(options) {
                    Ok(s) => s,
                    Err(e) => {
                        let _ = ready.send(Err(e));
                        return;
                    }
                };
                let state = Arc::new(Mutex::new(State {
                    info: Arc::new(scene.device.info.clone()),
                    stats: Statistics::default(),
                    failed: None,
                }));
                if ready.send(Ok(state.clone())).is_err() {
                    return;
                }
                while let Ok(msg) = recv.recv() {
                    let (j, reply) = match msg {
                        Message::Latest(slot) => {
                            let Some(job) = slot.lock().unwrap().take() else {
                                continue;
                            };
                            (job, None)
                        }
                        Message::Barrier(job, reply) => (job, Some(reply)),
                        Message::Retire(handle, ack) => {
                            if scene.views.remove(&handle).is_some() {
                                unsafe {
                                    let _ = scene.comp.Commit();
                                }
                            }
                            scene.device.resources.collect();
                            let _ = ack.send(());
                            continue;
                        }
                    };
                    let begin = Instant::now();
                    let mut outcome = scene.present(&j);
                    if outcome.is_err() {
                        // Rebuild the entire device domain once. Previous target
                        // bindings and all dependent textures must be gone first.
                        drop(scene);
                        let mut recreated = Scene::new(options);
                        if let Ok(ref mut s) = recreated {
                            outcome = s.present(&j)
                        }
                        if (recreated.is_err() || outcome.is_err())
                            && options.mode == Acceleration::Auto
                        {
                            drop(recreated);
                            recreated = Scene::create(options, render::Device::Software);
                            if let Ok(ref mut s) = recreated {
                                outcome = s.present(&j)
                            }
                        }
                        if recreated.is_err() || outcome.is_err() {
                            let err = recreated.err().or_else(|| outcome.err()).unwrap();
                            state.lock().unwrap().failed = Some(err.clone());
                            if let Some(tx) = reply {
                                let _ = tx.send(Err(err));
                            }
                            ctx.request_repaint();
                            return;
                        }
                        scene = recreated.unwrap();
                        {
                            let mut s = state.lock().unwrap();
                            s.info = Arc::new(scene.device.info.clone());
                            s.stats.rebuilds += 1;
                        }
                        ctx.request_repaint()
                    }
                    let submitted = outcome.unwrap();
                    {
                        let mut shared = state.lock().unwrap();
                        let stats = &mut shared.stats;
                        #[cfg(feature = "profiling")]
                        {
                            stats.profile = crate::profile::snapshot();
                        }
                        if !submitted.changed {
                            stats.unchanged += 1
                        } else {
                            stats.commits += 1;
                            stats.pixels += submitted.pixels;
                            stats.full_pixels += u64::from(j.size[0]) * u64::from(j.size[1]);
                            stats.last_submit_us = begin.elapsed().as_micros() as u64;
                        }
                    }
                    if let Some(tx) = reply {
                        let _ = tx.send(Ok(submitted.readback));
                    }
                }
            })
            .map_err(|_| Error::from(E_FAIL))?;
        let state = start.recv().map_err(|_| Error::from(E_FAIL))??;
        Ok(Self { send, state })
    }
}
