//! Windows renderer. Native device objects stay on their creating thread.
//! Offscreen rendering uses the same commands as a composed window.
use crate::*;
use ::windows::{
    core::{Error, Interface, Result},
    Foundation::Numerics::Matrix3x2,
    Win32::{
        Foundation::{BOOL, E_FAIL, E_INVALIDARG, HMODULE, HWND, POINT, RECT},
        Graphics::{
            Direct2D::{Common::*, *},
            Direct3D::*,
            Direct3D11::*,
            DirectComposition::*,
            DirectWrite::*,
            Dxgi::{Common::*, *},
        },
    },
};
use std::{
    collections::HashMap,
    sync::{Arc, Weak},
};
mod composition;
mod draw;
mod font_source;
mod resources;
mod worker;
use render::{Acceleration, Adapter, DeviceInfo, Options, Statistics};
use resources::Resources;

/// Explicitly opt into the Windows D3D11/Direct2D implementation.
pub fn direct2d(options: Options) -> impl FnOnce(Context) -> desktop::Result<desktop::Backend> {
    move |ctx| Ok(std::rc::Rc::new(worker::Worker::new(options, ctx)?))
}

fn name(d: &DXGI_ADAPTER_DESC1) -> String {
    String::from_utf16_lossy(
        &d.Description[..d
            .Description
            .iter()
            .position(|v| *v == 0)
            .unwrap_or(d.Description.len())],
    )
}
fn enumerate() -> Result<Vec<(Adapter, IDXGIAdapter1)>> {
    let mut out = Vec::new();
    let mut copies = HashMap::new();
    unsafe {
        let factory: IDXGIFactory1 = CreateDXGIFactory1()?;
        for i in 0.. {
            let gpu = match factory.EnumAdapters1(i) {
                Ok(a) => a,
                Err(e) if e.code() == DXGI_ERROR_NOT_FOUND => break,
                Err(e) => return Err(e),
            };
            let desc = gpu.GetDesc1()?;
            if desc.Flags & DXGI_ADAPTER_FLAG_SOFTWARE.0 as u32 != 0 {
                continue;
            }
            // LUIDs are only valid until reboot. Distinguish identical boards
            // by occurrence within their vendor/device/subsystem group.
            let key = (desc.VendorId, desc.DeviceId, desc.SubSysId, desc.Revision);
            let index = copies.entry(key).or_insert(0u32);
            let mut label = name(&desc);
            if *index > 0 {
                label.push_str(&format!(" ({})", *index + 1))
            }
            let id = [key.0, key.1, key.2, key.3, *index]
                .into_iter()
                .fold(0xcbf29ce484222325u64, |v, n| {
                    (v ^ n as u64).wrapping_mul(0x100000001b3)
                });
            *index += 1;
            out.push((Adapter { id, name: label }, gpu));
        }
    }
    Ok(out)
}
pub fn adapters() -> Result<Vec<Adapter>> {
    Ok(enumerate()?.into_iter().map(|(a, _)| a).collect())
}
struct Device {
    info: DeviceInfo,
    d3d: ID3D11Device,
    d2d: ID2D1Device,
    resources: Resources,
}
fn props(flags: D2D1_BITMAP_OPTIONS) -> D2D1_BITMAP_PROPERTIES1 {
    D2D1_BITMAP_PROPERTIES1 {
        pixelFormat: D2D1_PIXEL_FORMAT {
            format: DXGI_FORMAT_B8G8R8A8_UNORM,
            alphaMode: D2D1_ALPHA_MODE_PREMULTIPLIED,
        },
        dpiX: 96.,
        dpiY: 96.,
        bitmapOptions: flags,
        ..Default::default()
    }
}
impl Device {
    fn new(options: Options) -> Result<Self> {
        options.open_with(|kind| Self::create(options, kind))
    }
    fn create(options: Options, kind: render::Device) -> Result<Self> {
        let software = kind == render::Device::Software;
        let selected: Option<IDXGIAdapter> = match kind {
            render::Device::Hardware(Some(id)) => Some(
                enumerate()?
                    .into_iter()
                    .find(|(a, _)| a.id == id)
                    .ok_or_else(|| Error::from(DXGI_ERROR_NOT_FOUND))?
                    .1
                    .cast()?,
            ),
            _ => None,
        };
        let driver = if software {
            D3D_DRIVER_TYPE_WARP
        } else if selected.is_some() {
            D3D_DRIVER_TYPE_UNKNOWN
        } else {
            D3D_DRIVER_TYPE_HARDWARE
        };
        unsafe {
            let mut device = None;
            D3D11CreateDevice(
                selected.as_ref(),
                driver,
                HMODULE::default(),
                D3D11_CREATE_DEVICE_BGRA_SUPPORT,
                None,
                D3D11_SDK_VERSION,
                Some(&mut device),
                None,
                None,
            )?;
            let d3d = device.ok_or_else(|| Error::from(E_FAIL))?;
            let dxgi: IDXGIDevice = d3d.cast()?;
            if let Ok(queue) = dxgi.cast::<IDXGIDevice1>() {
                // Bound queued work without overriding the system adapter policy.
                let _ = queue.SetMaximumFrameLatency(1);
            }
            let desc = dxgi.GetAdapter()?.cast::<IDXGIAdapter1>()?.GetDesc1()?;
            if !software && desc.Flags & DXGI_ADAPTER_FLAG_SOFTWARE.0 as u32 != 0 {
                return Err(E_FAIL.into());
            }
            let factory: ID2D1Factory1 =
                D2D1CreateFactory(D2D1_FACTORY_TYPE_SINGLE_THREADED, None)?;
            let d2d = factory.CreateDevice(&dxgi)?;
            let resources = Resources::new(factory.cast()?)?;
            Ok(Self {
                info: DeviceInfo {
                    requested: options,
                    name: name(&desc),
                    software,
                    fallback: software && options.mode != Acceleration::Software,
                },
                d3d,
                d2d,
                resources,
            })
        }
    }
    fn readback(
        dc: &ID2D1DeviceContext,
        [width, height]: [u32; 2],
        offset: POINT,
    ) -> Result<Vec<u8>> {
        unsafe {
            let bitmap = dc.CreateBitmap(
                D2D_SIZE_U { width, height },
                None,
                0,
                &props(D2D1_BITMAP_OPTIONS_CPU_READ | D2D1_BITMAP_OPTIONS_CANNOT_DRAW),
            )?;
            let left = offset.x as u32;
            let top = offset.y as u32;
            let src = D2D_RECT_U {
                left,
                top,
                right: left + width,
                bottom: top + height,
            };
            bitmap.CopyFromRenderTarget(None, dc, Some(&src))?;
            let map = bitmap.Map(D2D1_MAP_OPTIONS_READ)?;
            let mut bytes = Vec::with_capacity((width * height * 4) as usize);
            for y in 0..height {
                // Map guarantees a row of at least width * 4 bytes until Unmap.
                bytes.extend_from_slice(std::slice::from_raw_parts(
                    map.bits.add((y * map.pitch) as usize),
                    width as usize * 4,
                ));
            }
            bitmap.Unmap()?;
            for px in bytes.as_chunks_mut::<4>().0 {
                px.swap(0, 2)
            }
            Ok(bytes)
        }
    }
    fn offscreen(
        &mut self,
        size: [u32; 2],
        dpi: f32,
        clear: [f32; 4],
        list: &[ClippedShape],
    ) -> Result<Vec<u8>> {
        let [width, height] = size;
        self.resources.collect();
        unsafe {
            let dc = self
                .d2d
                .CreateDeviceContext(D2D1_DEVICE_CONTEXT_OPTIONS_NONE)?;
            let target = dc.CreateBitmap(
                D2D_SIZE_U { width, height },
                None,
                0,
                &props(D2D1_BITMAP_OPTIONS_TARGET),
            )?;
            dc.SetTarget(&target);
            dc.BeginDraw();
            let screen = Rect::from_min_size(Pos2::ZERO, vec2(width as f32, height as f32) / dpi);
            let result = self.resources.draw(
                &dc,
                list.iter().filter(|item| {
                    damage::extent(&item.shape)
                        .expand(2. / dpi)
                        .intersects(item.clip_rect.intersect(screen))
                }),
                dpi,
                clear,
                [0, 0, width, height],
                POINT::default(),
            );
            dc.EndDraw(None, None)?;
            result?;
            Self::readback(&dc, size, POINT::default())
        }
    }
}
/// Explicit readback for tests, printing and screenshots. No window required.
#[derive(Default)]
pub struct Renderer {
    device: Option<Device>,
    options: Options,
}
impl Renderer {
    pub fn new(options: Options) -> Self {
        Self {
            options,
            device: None,
        }
    }
    pub fn info(&self) -> Option<&DeviceInfo> {
        self.device.as_ref().map(|d| &d.info)
    }
    pub fn render(
        &mut self,
        size: [u32; 2],
        dpi: f32,
        clear: [f32; 4],
        list: &[ClippedShape],
    ) -> Option<Vec<u8>> {
        self.try_render(size, dpi, clear, list).ok()
    }
    pub fn try_render(
        &mut self,
        size: [u32; 2],
        dpi: f32,
        clear: [f32; 4],
        list: &[ClippedShape],
    ) -> Result<Vec<u8>> {
        if size.contains(&0) || !dpi.is_finite() || dpi <= 0. {
            return Err(E_INVALIDARG.into());
        }
        if self.device.is_none() {
            self.device = Some(Device::new(self.options)?)
        }
        let out = self
            .device
            .as_mut()
            .unwrap()
            .offscreen(size, dpi, clear, list);
        if out.is_err() {
            self.device = None
        }
        out
    }
}

#[cfg(test)]
#[test]
fn illustration_tiles_match_vector_reference_across_dpi_and_clip() {
    let c = Context::default();
    let mut r = Renderer::new(render::Options {
        mode: Acceleration::Software,
        adapter: None,
    });
    for dpi in [1., 1.25, 1.5, 2.] {
        c.set_pixels_per_point(dpi);
        let o = c.run(Default::default(), |c| {
            let paint = c
                .layer_painter(LayerId::default())
                .with_clip_rect(Rect::from_min_max(pos2(93., 61.), pos2(230., 227.)));
            design::paper::illustration(
                &paint,
                &design::pal(true),
                pos2(150.25, 140.75),
                1.,
                design::paper::Paper::Unknown,
                0.,
            );
        });
        let Shape::Cached(group) = &o.shapes[0].shape else {
            panic!()
        };
        let mut raw = o.shapes.clone();
        raw[0].shape = Shape::Vec(group.shapes().to_vec());
        let reference = r
            .try_render([600, 520], dpi, [0.13, 0.12, 0.13, 1.], &raw)
            .unwrap();
        let cached = r
            .try_render([600, 520], dpi, [0.13, 0.12, 0.13, 1.], &o.shapes)
            .unwrap();
        assert!(r
            .device
            .as_mut()
            .unwrap()
            .resources
            .illustration(group.serial(), dpi)
            .is_some());
        let replay = r
            .try_render([600, 520], dpi, [0.13, 0.12, 0.13, 1.], &o.shapes)
            .unwrap();
        assert!(cached == replay);
        let errors = reference
            .iter()
            .zip(cached.iter())
            .filter(|(a, b)| a.abs_diff(**b) > 4)
            .count();
        assert!(errors < 100, "scale {dpi} large channel errors: {errors}");
    }
}
