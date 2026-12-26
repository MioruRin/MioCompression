//! Presentation contract. Hosts supply the target type and select an implementation.
use crate::ClippedShape;
use std::sync::Arc;

pub type Result<T> = std::result::Result<T, Box<dyn std::error::Error>>;

/// Acceleration policy is independent of the graphics API.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum Acceleration {
    #[default]
    Auto,
    /// Only accept a hardware device. Never fall back silently.
    Hardware,
    Software,
}
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Options {
    pub mode: Acceleration,
    /// An opaque ID from the active backend. None delegates selection to the platform.
    pub adapter: Option<u64>,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Device {
    Hardware(Option<u64>),
    Software,
}

impl Options {
    /// Use the same negotiation for windowed and offscreen renderers.
    pub fn open_with<T, E>(
        self,
        mut create: impl FnMut(Device) -> std::result::Result<T, E>,
    ) -> std::result::Result<T, E> {
        let hardware = Device::Hardware(self.adapter);
        match self.mode {
            Acceleration::Hardware => create(hardware),
            Acceleration::Software => create(Device::Software),
            Acceleration::Auto => create(hardware).or_else(|_| create(Device::Software)),
        }
    }
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Adapter {
    pub id: u64,
    pub name: String,
}

/// One independently composited span. The key identifies an occurrence across
/// submissions. Geometry is always measured at its final layout coordinates.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Transition {
    pub key: crate::Id,
    pub offset: crate::Vec2,
    pub opacity: f32,
    pub scale: f32,
    pub duration: f32,
    pub reverse: bool,
}
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Plane {
    pub start: usize,
    pub transition: Option<Transition>,
}

/// An owned display list. Backends can consume it inline or on their own thread.
pub struct Frame {
    pub size: [u32; 2],
    pub dpi: f32,
    pub clear: [f32; 4],
    pub planes: Vec<Plane>,
    pub list: Vec<ClippedShape>,
    /// Return premultiplied RGBA for the full target before returning from submit.
    pub capture: bool,
    /// Recreate invalid contents synchronously before the target becomes visible.
    pub force: bool,
}

#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct DeviceInfo {
    pub requested: Options,
    pub name: String,
    pub software: bool,
    pub fallback: bool,
}

#[derive(Clone, Copy, Debug, Default)]
pub struct Statistics {
    #[cfg(feature = "profiling")]
    pub profile: crate::profile::Report,
    pub submitted: u64,
    pub superseded: u64,
    pub unchanged: u64,
    pub commits: u64,
    pub pixels: u64,
    pub full_pixels: u64,
    pub last_submit_us: u64,
    pub rebuilds: u64,
}

/// A target owns its native binding until dropped. Submitted frames may replace
/// older pending ones, except when a capture or restoration barrier is requested.
pub trait Target {
    fn supports_composition(&self) -> bool {
        false
    }
    fn submit(&self, frame: Frame) -> Result<Option<Vec<u8>>>;
}

/// W is supplied by the host. No OS handle, graphics object or driver policy
/// appears in the portable UI contract.
pub trait Backend<W> {
    fn attach(&self, window: W) -> Result<Box<dyn Target>>;
    fn info(&self) -> Arc<DeviceInfo>;
    fn adapters(&self) -> Result<Vec<Adapter>> {
        Ok(Vec::new())
    }
    fn stats(&self) -> Statistics {
        Statistics::default()
    }
}

#[cfg(feature = "render-stream")]
pub mod stream;
