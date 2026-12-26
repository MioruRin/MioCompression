//! Portable UI logic. Native hosting and rasterization are optional.
#[cfg(feature = "android-canvas")]
pub mod canvas;
#[cfg(feature = "native-surfaces")]
mod surface;
#[cfg(feature = "native-surfaces")]
pub use surface::LocalBackdrop;
mod context;
mod controls;
#[cfg(any(test, all(windows, feature = "windows-d2d")))]
mod damage;
pub mod design;
#[cfg(all(windows, feature = "desktop"))]
pub mod desktop;
mod edit;
mod font;
mod geometry;
mod input;
mod material;
mod paint;
#[cfg(feature = "profiling")]
pub mod profile;
#[cfg(all(windows, feature = "windows-d2d"))]
pub mod raster;
pub mod render;
mod retain;
#[cfg(feature = "touch")]
pub mod touch;
pub use retain::*;
pub mod extensions;
mod selector;
mod style;
mod ui;
pub use context::*;
pub use controls::*;
pub use design::motion;
pub use edit::*;
pub use font::*;
pub use geometry::*;
pub use input::*;
pub use material::*;
pub use paint::*;
pub use selector::*;
pub use style::*;
pub use ui::*;
