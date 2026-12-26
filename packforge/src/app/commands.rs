//! 主窗口命令和快捷键。菜单、工具栏、快捷键说明和键盘使用同一份定义。
use super::{inputs::Remove, App, Page, PendingPick};
use mioui::{Context, Event, Key};

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum Command {
    AddFiles,
    AddFolder,
    OpenArchive,
    SelectAll,
    Clear,
    Undo,
    RemoveSelected,
    Select(usize, bool, bool),
    RemoveOne(usize),
    Escape,
    Start,
}

use Command::*;

struct Binding {
    cmd: Command,
    key: Key,
    ctrl: bool,
    shift: bool,
    title: &'static str,
    keys: &'static str,
}

const fn binding(
    cmd: Command,
    key: Key,
    ctrl: bool,
    shift: bool,
    title: &'static str,
    keys: &'static str,
) -> Binding {
    Binding {
        cmd,
        key,
        ctrl,
        shift,
        title,
        keys,
    }
}

const BINDINGS: &[Binding] = &[
    binding(
        AddFiles,
        Key::O,
        true,
        false,
        "添加文件或压缩包",
        "Ctrl + O",
    ),
    binding(
        AddFolder,
        Key::O,
        true,
        true,
        "添加文件夹",
        "Ctrl + Shift + O",
    ),
    binding(SelectAll, Key::A, true, false, "全选文件", "Ctrl + A"),
    binding(
        RemoveSelected,
        Key::Delete,
        false,
        false,
        "移出清单，保留源文件",
        "Delete",
    ),
    binding(Undo, Key::Z, true, false, "撤销移除或清空", "Ctrl + Z"),
    binding(
        Start,
        Key::Enter,
        true,
        false,
        "开始任务或加入队列",
        "Ctrl + Enter",
    ),
    binding(
        Escape,
        Key::Escape,
        false,
        false,
        "关闭弹窗、取消选择或取消任务",
        "Esc",
    ),
];

impl Command {
    pub(super) fn shortcuts() -> impl Iterator<Item = (&'static str, &'static str)> {
        BINDINGS.iter().map(|b| (b.title, b.keys))
    }

    pub(super) fn keys(self) -> &'static str {
        BINDINGS
            .iter()
            .find(|b| b.cmd == self)
            .map_or("", |b| b.keys)
    }

    fn from_event(e: &Event) -> Option<Self> {
        let Event::Key {
            key,
            modifiers: m,
            pressed: true,
            repeat: false,
            ..
        } = e
        else {
            return None;
        };
        BINDINGS
            .iter()
            .find(|b| {
                *key == b.key && !m.alt && !m.mac_cmd && m.ctrl == b.ctrl && m.shift == b.shift
            })
            .map(|b| b.cmd)
    }
}

/// 只消费精确匹配的首次按下，避免长按连续打开文件或重复提交。
pub(super) fn take_key(ctx: &Context, mods: mioui::Modifiers, key: Key) -> bool {
    ctx.input_mut(|i| {
        let hit = i.events.iter().position(|event| {
            let Event::Key {
                key: k,
                modifiers,
                repeat: false,
                pressed: true,
                ..
            } = event
            else {
                return false;
            };
            *k == key
                && !modifiers.alt
                && !modifiers.mac_cmd
                && modifiers.ctrl == mods.ctrl
                && modifiers.shift == mods.shift
        });
        if let Some(index) = hit {
            i.events.remove(index);
            true
        } else {
            false
        }
    })
}

/// mioui 在帧开始时会清掉 Esc 所在输入框的焦点。保留上一帧的归属，避免再取消任务。
pub(super) fn remember_focus(ctx: &Context) {
    let focused = ctx.wants_keyboard_input();
    let id = mioui::Id::new(("keyboard-owner", ctx.viewport_id()));
    ctx.data_mut(|d| d.insert_temp(id, focused));
}

pub(super) fn editing(ctx: &Context) -> bool {
    let id = mioui::Id::new(("keyboard-owner", ctx.viewport_id()));
    ctx.wants_keyboard_input()
        || (ctx.input(|i| i.key_pressed(Key::Escape))
            && ctx.data(|d| d.get_temp::<bool>(id)).unwrap_or(false))
}

impl App {
    pub(super) fn dispatch(&mut self, ctx: &Context, cmd: Command) {
        let workspace = matches!(self.ui.page, Page::Compress | Page::Extract)
            && !self.task_root
            && !self.pv_root;
        match cmd {
            OpenArchive => self.pick(PendingPick::OpenArchive),
            AddFiles if self.ui.page == Page::Tools && !self.tools.busy() => {
                self.pick(PendingPick::ToolFiles(self.tools.mode()))
            }
            AddFiles if workspace && !(self.quick && self.busy()) => {
                self.pick(PendingPick::AddInputs)
            }
            AddFolder
                if workspace && self.ui.page == Page::Compress && !(self.quick && self.busy()) =>
            {
                self.pick(PendingPick::AddFolders)
            }
            Escape if workspace && !self.edit().selected.is_empty() => self.edit_mut().deselect(),
            Escape if self.jobs.running() => {
                self.cancel_job();
                self.toast_job("正在取消…", false);
            }
            RemoveOne(i) if workspace && !(self.quick && self.busy()) => {
                self.remove_inputs(Remove::One(i))
            }
            Start
                if workspace
                    && (!self.quick || self.taskwin.setup)
                    && self.start_blocker().is_none() =>
            {
                self.start(ctx)
            }
            _ if !workspace || self.quick => (),
            Select(i, toggle, extend) if i < self.list().len() => {
                self.edit_mut().select(i, toggle, extend)
            }
            SelectAll => {
                let n = self.list().len();
                self.edit_mut().select_all(n);
            }
            RemoveSelected if !self.edit().selected.is_empty() => {
                self.remove_inputs(Remove::Selected)
            }
            Clear => self.remove_inputs(Remove::All),
            Undo => self.undo_inputs(),
            _ => (),
        }
    }

    pub(super) fn shortcuts(&mut self, ctx: &Context) {
        if self.pv_root || ctx.memory(|m| m.any_popup_open()) {
            return;
        }
        let Some(cmd) = ctx.input(|i| i.events.iter().find_map(Command::from_event)) else {
            return;
        };
        if cmd == Escape {
            if self.ui.confirm_close {
                self.ui.confirm_close = false;
                return;
            }
            // The prompt consumes Esc in its own viewport, including child windows.
            if self.pw.pw_ask.is_some() {
                return;
            }
            if self.pw.pw_edit.take().is_some() {
                return;
            }
            if self.pw.picker {
                self.pw.picker = false;
                return;
            }
        }
        if editing(ctx)
            || self.desk.modal_open(&self.work)
            || self.pw.picker
            || self.task.conflict.is_some()
            || self.pw.pw_edit.is_some()
            || self.pw.pw_ask.is_some()
            || self.pending.pickq.is_some()
            || self.pending.pick_job.is_some()
            || self.ui.confirm_close
        {
            return;
        }
        ctx.input_mut(|i| i.events.retain(|e| Command::from_event(e) != Some(cmd)));
        self.dispatch(ctx, cmd);
    }
}

#[test]
fn command_bindings_are_unambiguous_and_ignore_held_keys() {
    for b in BINDINGS {
        let event = |alt, repeat| Event::Key {
            key: b.key,
            physical_key: None,
            pressed: true,
            repeat,
            modifiers: mioui::Modifiers {
                ctrl: b.ctrl,
                command: b.ctrl,
                shift: b.shift,
                alt,
                ..Default::default()
            },
        };
        assert_eq!(Command::from_event(&event(false, false)), Some(b.cmd));
        assert_eq!(Command::from_event(&event(false, true)), None);
        assert_eq!(Command::from_event(&event(true, false)), None);
        assert_eq!(b.cmd.keys(), b.keys);
    }
}
