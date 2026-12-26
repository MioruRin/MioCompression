//! Host-owned UI services. The registry lives on the window thread, never in
//! Context, a drawing command, a worker or a global. Clones are snapshots.
use crate::{Color32, FontDefinitions, WindowMaterial};
use std::{
    any::{Any, TypeId},
    collections::HashMap,
    rc::Rc,
};

#[derive(Default, Clone)]
pub struct Extensions {
    entries: HashMap<TypeId, Rc<dyn Any>>,
}
impl Extensions {
    /// The contract (usually a dyn trait), not the implementation, is the key.
    /// Replacement returns the previous handle for explicit rollback.
    pub fn install<T: ?Sized + 'static>(&mut self, provider: Rc<T>) -> Option<Rc<T>> {
        self.entries
            .insert(TypeId::of::<T>(), Rc::new(provider))
            .map(|v| v.downcast_ref::<Rc<T>>().unwrap().clone())
    }
    /// Acquire an owned service for a window-thread adapter. Removal from the
    /// registry affects subsequent lookups, never revokes an in-flight request.
    pub fn provider<T: ?Sized + 'static>(&self) -> Option<Rc<T>> {
        self.entries
            .get(&TypeId::of::<T>())?
            .downcast_ref::<Rc<T>>()
            .cloned()
    }
    pub fn get<T: ?Sized + 'static>(&self) -> Option<&T> {
        self.entries
            .get(&TypeId::of::<T>())?
            .downcast_ref::<Rc<T>>()
            .map(Rc::as_ref)
    }
    pub fn remove<T: ?Sized + 'static>(&mut self) -> Option<Rc<T>> {
        self.entries
            .remove(&TypeId::of::<T>())
            .map(|v| v.downcast_ref::<Rc<T>>().unwrap().clone())
    }
    pub fn install_fonts(&self, fonts: &mut FontDefinitions) {
        if let Some(source) = self.get::<dyn SystemFonts>() {
            source.install(fonts);
        }
    }
    pub fn appearance(&self) -> Appearance {
        self.get::<dyn SystemAppearance>()
            .map_or_else(Default::default, SystemAppearance::read)
    }
}
/// None indicates no preference or no reliable reading. Keep the host's theme.
/// Missing transparency support defaults to an opaque surface.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Appearance {
    pub dark: Option<bool>,
    pub accent: Option<Color32>,
    pub effects: bool,
    pub reduce_motion: bool,
}
pub trait SystemAppearance {
    fn read(&self) -> Appearance;
}
pub trait SystemFonts {
    fn install(&self, fonts: &mut FontDefinitions);
}

/// Host chooses its own window type. Providers must not keep the borrowed window.
pub trait WindowEvents<W: ?Sized> {
    fn observe(&self, window: &W) -> bool;
    fn revision(&self) -> u64;
}
/// Optional native window operations. Close, cancel-close and capture are host
/// decisions and are never delegated. All borrows end at the callback boundary.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum Delivery {
    Delivered,
    Unsupported,
    Rejected,
}
pub trait WindowActions<W: ?Sized> {
    fn opened(&self, _: &W) {}
    fn closed(&self, _: &W) {}
    fn execute(&self, window: &W, action: &crate::ViewportCommand) -> Delivery;
}
/// Composition text lives only in input events. None dismisses the native editor.
/// The caret rectangle uses logical points in window coordinates.
pub trait InputMethod<W: ?Sized, E> {
    fn caret(&self, window: &W, area: Option<crate::Rect>) -> Delivery;
    fn translate(&self, event: E) -> Option<Composition>;
}
pub enum Composition {
    Preedit(String),
    Commit(String),
    End,
}
pub trait FileDrop<W: ?Sized, E> {
    fn translate(&self, window: &W, event: E) -> Option<DropInput>;
}
/// An outbound copy never transfers ownership of the source. The caller
/// retains the files while the native drag runs and through accepted delivery.
#[derive(Debug, Clone, Copy, Eq, PartialEq)]
pub enum DragResult {
    Copied,
    Cancelled,
    Unsupported,
    Rejected,
}
pub trait FileDrag<W: ?Sized> {
    fn copy(&self, window: &W, paths: &[std::path::PathBuf]) -> DragResult;
}
pub enum DropInput {
    Hover(crate::DroppedFile),
    Leave,
    Drop(crate::DroppedFile),
}
/// A host may intentionally isolate physical input (e.g. replay). This filter
/// cannot suppress OS damage, focus, close, timers, or background results.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum InputChannel {
    Pointer,
    Keyboard,
    Files,
}
pub trait InputPolicy {
    fn accepts(&self, channel: InputChannel) -> bool;
}
impl Extensions {
    pub fn accepts(&self, channel: InputChannel) -> bool {
        self.get::<dyn InputPolicy>()
            .is_none_or(|policy| policy.accepts(channel))
    }
    pub fn window_action<W: ?Sized + 'static>(
        &self,
        window: &W,
        action: &crate::ViewportCommand,
    ) -> Delivery {
        self.get::<dyn WindowActions<W>>()
            .map_or(Delivery::Unsupported, |provider| {
                provider.execute(window, action)
            })
    }
}
/// Result of a single OS write. Never contains the copied text.
#[derive(Debug, Clone, Copy, Eq, PartialEq)]
pub enum CopyResult {
    Written,
    Unsupported,
    Rejected,
}
pub trait Clipboard<W: ?Sized> {
    fn read(&self, owner: &W) -> Option<String>;
    fn write(&self, owner: &W, text: &str) -> bool;
}
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum MaterialResult {
    Applied,
    Opaque,
    Unsupported,
    Rejected,
}
pub trait Backdrop<W: ?Sized> {
    /// A provider must restore opaque output if the native operation fails.
    fn apply(&self, owner: &W, intent: WindowMaterial) -> MaterialResult;
}
impl Extensions {
    pub fn write_clipboard<W: ?Sized + 'static>(&self, owner: &W, text: &str) -> CopyResult {
        match self.get::<dyn Clipboard<W>>() {
            None => CopyResult::Unsupported,
            Some(provider) if provider.write(owner, text) => CopyResult::Written,
            Some(_) => CopyResult::Rejected,
        }
    }
    pub fn apply<W: ?Sized + 'static>(&self, owner: &W, intent: WindowMaterial) -> MaterialResult {
        match self.get::<dyn Backdrop<W>>() {
            Some(service) => service.apply(owner, intent),
            None => MaterialResult::Unsupported,
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn clipboard_distinguishes_absence_rejection_and_success() {
        struct Mock;
        impl Clipboard<bool> for Mock {
            fn read(&self, _: &bool) -> Option<String> {
                None
            }
            fn write(&self, allowed: &bool, _: &str) -> bool {
                *allowed
            }
        }
        let mut ext = Extensions::default();
        assert_eq!(ext.write_clipboard(&true, "a"), CopyResult::Unsupported);
        ext.install::<dyn Clipboard<bool>>(Rc::new(Mock));
        assert_eq!(ext.write_clipboard(&false, "a"), CopyResult::Rejected);
        assert_eq!(ext.write_clipboard(&true, "a"), CopyResult::Written);
    }
    struct TestStyle(bool);
    impl SystemAppearance for TestStyle {
        fn read(&self) -> Appearance {
            Appearance {
                dark: Some(self.0),
                ..Default::default()
            }
        }
    }
    #[test]
    fn registry_scope_replacement_rollback_and_release() {
        let mut a = Extensions::default();
        assert_eq!(a.appearance(), Appearance::default());
        let provider = Rc::new(TestStyle(true));
        let weak = Rc::downgrade(&provider);
        a.install::<dyn SystemAppearance>(provider);
        let b = a.clone();
        let old = a
            .install::<dyn SystemAppearance>(Rc::new(TestStyle(false)))
            .unwrap();
        assert_eq!(a.appearance().dark, Some(false));
        assert_eq!(b.appearance().dark, Some(true));
        a.install::<dyn SystemAppearance>(old);
        assert_eq!(a.appearance().dark, Some(true));
        a.remove::<dyn SystemAppearance>();
        assert_eq!(a.appearance().dark, None);
        drop(b);
        assert!(weak.upgrade().is_none());
    }
    #[test]
    fn optional_backdrop_reports_rejection_and_recovers() {
        struct Native;
        impl Backdrop<bool> for Native {
            fn apply(&self, owner: &bool, _: WindowMaterial) -> MaterialResult {
                if *owner {
                    MaterialResult::Applied
                } else {
                    MaterialResult::Rejected
                }
            }
        }
        let mut set = Extensions::default();
        assert_eq!(
            set.apply(&true, WindowMaterial::Mica),
            MaterialResult::Unsupported
        );
        set.install::<dyn Backdrop<bool>>(Rc::new(Native));
        assert_eq!(
            set.apply(&false, WindowMaterial::Mica),
            MaterialResult::Rejected
        );
        assert_eq!(
            set.apply(&true, WindowMaterial::Mica),
            MaterialResult::Applied
        );
        assert_eq!(
            set.apply(&0u32, WindowMaterial::Mica),
            MaterialResult::Unsupported
        );
    }
}

#[test]
fn replay_and_window_requests_are_optional_and_scoped() {
    struct Test;
    impl InputPolicy for Test {
        fn accepts(&self, kind: InputChannel) -> bool {
            kind != InputChannel::Pointer
        }
    }
    impl WindowActions<bool> for Test {
        fn execute(&self, allowed: &bool, _: &crate::ViewportCommand) -> Delivery {
            if *allowed {
                Delivery::Delivered
            } else {
                Delivery::Rejected
            }
        }
    }
    let mut services = Extensions::default();
    let previous = services.clone();
    let action = crate::ViewportCommand::Focus;
    assert_eq!(
        services.window_action(&false, &action),
        Delivery::Unsupported
    );
    services.install::<dyn WindowActions<bool>>(Rc::new(Test));
    services.install::<dyn InputPolicy>(Rc::new(Test));
    assert_eq!(services.window_action(&false, &action), Delivery::Rejected);
    assert_eq!(services.window_action(&true, &action), Delivery::Delivered);
    assert!(!services.accepts(InputChannel::Pointer));
    assert!(services.accepts(InputChannel::Keyboard));
    assert!(previous.accepts(InputChannel::Pointer));
}
