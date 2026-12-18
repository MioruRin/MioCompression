//! 图标生成器：程序化绘制各格式的 ICO 与包清单所需的 PNG。
//!
//! 为什么不用现成图标：要给十几种归档格式成套的、风格统一且能随品牌色调整的图标，
//! 外部素材要么风格不齐、要么授权不明。这里用同一套几何绘制，输出 16–256 全尺寸。
//!
//! 用法：`MioCompression.exe --make-icons <输出目录>`
//! 会写出 `<目录>/icons/*.ico`、`<目录>/logo.png`（稀疏包用）与 `preview.png`（人工审查用）。

use std::fs;
use std::path::Path;

use ab_glyph::{Font, FontRef, Point, PxScale, ScaleFont};

// ---------------------------------------------------------------------------
// 小工具：颜色与几何
// ---------------------------------------------------------------------------

type Rgba = [f32; 4];

const NONE: Rgba = [0.0, 0.0, 0.0, 0.0];

fn rgb(hex: u32) -> [f32; 3] {
    [
        ((hex >> 16) & 0xFF) as f32 / 255.0,
        ((hex >> 8) & 0xFF) as f32 / 255.0,
        (hex & 0xFF) as f32 / 255.0,
    ]
}

fn mix(a: [f32; 3], b: [f32; 3], t: f32) -> [f32; 3] {
    [
        a[0] + (b[0] - a[0]) * t,
        a[1] + (b[1] - a[1]) * t,
        a[2] + (b[2] - a[2]) * t,
    ]
}

fn shade(c: [f32; 3], k: f32) -> [f32; 3] {
    // k>0 变亮，k<0 变暗
    if k >= 0.0 {
        mix(c, [1.0, 1.0, 1.0], k)
    } else {
        mix(c, [0.0, 0.0, 0.0], -k)
    }
}

// ---------------------------------------------------------------------------
// 几何判定
// ---------------------------------------------------------------------------

fn in_rrect(u: f32, v: f32, l: f32, r: f32, t: f32, b: f32, rad: f32) -> bool {
    if u < l || u > r || v < t || v > b {
        return false;
    }
    let cx = if u < l + rad {
        l + rad
    } else if u > r - rad {
        r - rad
    } else {
        return true;
    };
    let cy = if v < t + rad {
        t + rad
    } else if v > b - rad {
        b - rad
    } else {
        return true;
    };
    if (u - cx).abs() < rad && (v - cy).abs() < rad {
        let (dx, dy) = (u - cx, v - cy);
        return dx * dx + dy * dy <= rad * rad;
    }
    true
}

// ---------------------------------------------------------------------------
// 标签排版：真实字形光栅化（Outfit，SIL OFL 1.1）
//
// 此前是手绘骨架笔画，小尺寸发糊、边缘带点阵感。这里把字体子集按需光栅化成
// alpha 掩码再采样：图标里的字就是几何无衬线的真字形（近正圆的 O、单层 a、
// 匀称字重），与 Google Sans 同一门语言。掩码按图标坐标归一化，四套风格只是
// 位置和字高不同，共用同一套字形。
// ---------------------------------------------------------------------------

const LABEL_TTF: &[u8] = include_bytes!("../res/label.ttf");
/// Outfit 的 sCapHeight / unitsPerEm = 706 / 1000
const CAP_RATIO: f32 = 0.706;
/// 掩码相对最终图标像素的超采样倍率。双线性放大后仍然锐利，2.4 足够。
const MASK_SS: f32 = 2.4;
/// 字距（em）。几何体排得紧，0.02 刚好不粘。
const TRACK_EM: f32 = 0.02;

/// 一段标签的光栅结果。矩形用图标单位（0..1）给出，内部是 alpha 掩码。
struct Label {
    x0: f32,
    y0: f32,
    w: f32,
    h: f32,
    mw: usize,
    mh: usize,
    a: Vec<f32>,
}

impl Label {
    fn empty() -> Self {
        Self {
            x0: 0.0,
            y0: 0.0,
            w: 0.0,
            h: 0.0,
            mw: 0,
            mh: 0,
            a: Vec::new(),
        }
    }

    /// 双线性采样：(u,v) 为图标单位坐标，返回覆盖率 0..1。
    fn alpha(&self, u: f32, v: f32) -> f32 {
        if self.mw == 0 || self.w <= 0.0 || self.h <= 0.0 {
            return 0.0;
        }
        let tx = (u - self.x0) / self.w;
        let ty = (v - self.y0) / self.h;
        if tx < 0.0 || ty < 0.0 || tx > 1.0 || ty > 1.0 {
            return 0.0;
        }
        let x = tx * (self.mw - 1) as f32;
        let y = ty * (self.mh - 1) as f32;
        let ix = x.floor() as usize;
        let iy = y.floor() as usize;
        let ix1 = (ix + 1).min(self.mw - 1);
        let iy1 = (iy + 1).min(self.mh - 1);
        let fx = x - ix as f32;
        let fy = y - iy as f32;
        let at = |x: usize, y: usize| self.a[y * self.mw + x];
        let top = at(ix, iy) * (1.0 - fx) + at(ix1, iy) * fx;
        let bot = at(ix, iy1) * (1.0 - fx) + at(ix1, iy1) * fx;
        top * (1.0 - fy) + bot * fy
    }

    fn hit(&self, u: f32, v: f32) -> bool {
        self.alpha(u, v) >= 0.42
    }
}

/// 把一段标签光栅成 alpha 掩码（像素坐标）。
/// 返回 (宽, 高, 掩码, 大写顶相对掩码顶的偏移, 大写高度像素)。
/// 图标标签与预览画布标题共用它，字形只有一个来源。
fn raster_label(label: &str, em: f32, max_w_px: f32) -> (usize, usize, Vec<f32>, f32, f32) {
    let Ok(font) = FontRef::try_from_slice(LABEL_TTF) else {
        return (0, 0, Vec::new(), 0.0, 0.0);
    };
    let width_at = |em: f32| -> f32 {
        let sf = font.as_scaled(PxScale::from(em));
        label
            .chars()
            .map(|ch| sf.h_advance(sf.glyph_id(ch)) + em * TRACK_EM)
            .sum::<f32>()
            - em * TRACK_EM
    };
    let natural = width_at(em);
    // 超宽就整体缩字号：宁可字小一点，也绝不顶到边界
    let em = if natural > max_w_px && natural > 0.0 {
        em * max_w_px / natural
    } else {
        em
    };
    let sf = font.as_scaled(PxScale::from(em));
    let asc = sf.ascent();
    let desc = sf.descent();
    let pad = (em * 0.06).ceil().max(1.0);
    let mw = (width_at(em) + pad * 2.0).ceil().max(1.0) as usize;
    let mh = (asc - desc + pad * 2.0).ceil().max(1.0) as usize;
    let mut a = vec![0f32; mw * mh];

    let baseline = pad + asc;
    let mut pen = pad;
    for ch in label.chars() {
        let adv = sf.h_advance(sf.glyph_id(ch));
        let g = font.glyph_id(ch).with_scale_and_position(
            PxScale::from(em),
            Point {
                x: pen,
                y: baseline,
            },
        );
        if let Some(og) = sf.outline_glyph(g) {
            let b = og.px_bounds();
            let ox = b.min.x.round() as i32;
            let oy = b.min.y.round() as i32;
            og.draw(|gx, gy, c| {
                let ix = ox + gx as i32;
                let iy = oy + gy as i32;
                if ix >= 0 && iy >= 0 && (ix as usize) < mw && (iy as usize) < mh && c > 0.0 {
                    let i = iy as usize * mw + ix as usize;
                    if c > a[i] {
                        a[i] = c;
                    }
                }
            });
        }
        pen += adv + em * TRACK_EM;
    }
    let cap_px = em * CAP_RATIO;
    (mw, mh, a, baseline - cap_px, cap_px)
}

/// 排一段标签：cx/cy 是字的视觉中心，cap_h 是大写高度，
/// max_w 是允许的最大宽度——超了就整体缩字号，标签永远不顶边。
fn label_build(label: &str, cx: f32, cy: f32, cap_h: f32, max_w: f32, size: u32) -> Label {
    // 16/24 那两档不画字：字高不到 8px 只会糊成一团脏点
    if size < 40 || label.is_empty() {
        return Label::empty();
    }
    let em = cap_h * size as f32 * MASK_SS / CAP_RATIO;
    let (mw, mh, a, cap_top, cap_px) = raster_label(label, em, max_w * size as f32 * MASK_SS);
    if mw == 0 {
        return Label::empty();
    }
    // 像素 → 图标单位。垂直用大写字母那一段的中线对齐 cy，
    // 而不是含升降部的整块——否则基线以下的空白会把字顶偏。
    let unit = 1.0 / (size as f32 * MASK_SS);
    let w = mw as f32 * unit;
    let h = mh as f32 * unit;
    let mid = cap_top + cap_px * 0.5;
    Label {
        x0: cx - w * 0.5,
        y0: cy - mid * unit,
        w,
        h,
        mw,
        mh,
        a,
    }
}

// ---------------------------------------------------------------------------
// 光栅化：8×8 超采样，输出直通 alpha 的 RGBA
// ---------------------------------------------------------------------------

fn render(size: u32, f: impl Fn(f32, f32) -> Rgba) -> Vec<u8> {
    const SS: u32 = 8;
    let mut out = vec![0u8; (size * size * 4) as usize];
    let inv = 1.0 / size as f32;
    for y in 0..size {
        for x in 0..size {
            let mut acc = [0f32; 4];
            for sy in 0..SS {
                for sx in 0..SS {
                    let u = (x as f32 + (sx as f32 + 0.5) / SS as f32) * inv;
                    let v = (y as f32 + (sy as f32 + 0.5) / SS as f32) * inv;
                    let c = f(u, v);
                    if c[3] > 0.0 {
                        acc[0] += c[0] * c[3];
                        acc[1] += c[1] * c[3];
                        acc[2] += c[2] * c[3];
                        acc[3] += c[3];
                    }
                }
            }
            let n = (SS * SS) as f32;
            let a = acc[3] / n;
            if a <= 0.0005 {
                continue;
            }
            let i = ((y * size + x) * 4) as usize;
            out[i] = ((acc[0] / acc[3]).clamp(0.0, 1.0) * 255.0).round() as u8;
            out[i + 1] = ((acc[1] / acc[3]).clamp(0.0, 1.0) * 255.0).round() as u8;
            out[i + 2] = ((acc[2] / acc[3]).clamp(0.0, 1.0) * 255.0).round() as u8;
            out[i + 3] = (a.clamp(0.0, 1.0) * 255.0).round() as u8;
        }
    }
    out
}

// ---------------------------------------------------------------------------
// PNG 编码（zlib 用 flate2，避免图标体积失控）
// ---------------------------------------------------------------------------

fn png_encode(w: u32, h: u32, rgba: &[u8]) -> Vec<u8> {
    use std::io::Write;

    let mut raw = Vec::with_capacity((w * h * 4 + h) as usize);
    for y in 0..h {
        raw.push(0u8); // 每行 filter=None
        let s = (y * w * 4) as usize;
        raw.extend_from_slice(&rgba[s..s + (w * 4) as usize]);
    }
    let mut enc = flate2::write::ZlibEncoder::new(Vec::new(), flate2::Compression::best());
    enc.write_all(&raw).expect("压缩 IDAT 失败");
    let z = enc.finish().expect("结束 IDAT 失败");

    let mut out = vec![0x89, b'P', b'N', b'G', 0x0D, 0x0A, 0x1A, 0x0A];
    let mut chunk = |kind: &[u8; 4], data: &[u8]| {
        out.extend_from_slice(&(data.len() as u32).to_be_bytes());
        let mut body = Vec::with_capacity(4 + data.len());
        body.extend_from_slice(kind);
        body.extend_from_slice(data);
        out.extend_from_slice(&body);
        out.extend_from_slice(&crc32(&body).to_be_bytes());
    };
    let mut ihdr = Vec::new();
    ihdr.extend_from_slice(&w.to_be_bytes());
    ihdr.extend_from_slice(&h.to_be_bytes());
    ihdr.extend_from_slice(&[8, 6, 0, 0, 0]); // 8bit RGBA
    chunk(b"IHDR", &ihdr);
    chunk(b"IDAT", &z);
    chunk(b"IEND", &[]);
    out
}

fn crc32(data: &[u8]) -> u32 {
    let mut hasher = crc32fast::Hasher::new();
    hasher.update(data);
    hasher.finalize()
}

// ---------------------------------------------------------------------------
// ICO 编码（≤64 用 BMP/DIB，128 与 256 用 PNG 载荷）
// ---------------------------------------------------------------------------

fn bmp_entry(size: u32, rgba: &[u8]) -> Vec<u8> {
    let mask_row = (size.div_ceil(32) * 4) as usize;
    let mut b = Vec::with_capacity((size * size * 4) as usize + size as usize * mask_row + 40);
    // BITMAPINFOHEADER：高度为双倍（XOR + AND 掩码）
    b.extend_from_slice(&40u32.to_le_bytes());
    b.extend_from_slice(&(size as i32).to_le_bytes());
    b.extend_from_slice(&((size * 2) as i32).to_le_bytes());
    b.extend_from_slice(&1u16.to_le_bytes());
    b.extend_from_slice(&32u16.to_le_bytes());
    b.extend_from_slice(&0u32.to_le_bytes());
    b.extend_from_slice(&0u32.to_le_bytes());
    b.extend_from_slice(&0i32.to_le_bytes());
    b.extend_from_slice(&0i32.to_le_bytes());
    b.extend_from_slice(&0u32.to_le_bytes());
    b.extend_from_slice(&0u32.to_le_bytes());
    // 像素：BGRA，自下而上
    for y in (0..size).rev() {
        for x in 0..size {
            let i = ((y * size + x) * 4) as usize;
            b.push(rgba[i + 2]);
            b.push(rgba[i + 1]);
            b.push(rgba[i]);
            b.push(rgba[i + 3]);
        }
    }
    // AND 掩码：透明像素置 1
    for y in (0..size).rev() {
        let mut row = vec![0u8; mask_row];
        for x in 0..size {
            let a = rgba[((y * size + x) * 4 + 3) as usize];
            if a == 0 {
                row[(x / 8) as usize] |= 0x80 >> (x % 8);
            }
        }
        b.extend_from_slice(&row);
    }
    b
}

struct Img {
    size: u32,
    data: Vec<u8>, // 已编码的条目载荷
}

fn ico_encode(imgs: &[Img]) -> Vec<u8> {
    let mut out = Vec::new();
    out.extend_from_slice(&0u16.to_le_bytes()); // reserved
    out.extend_from_slice(&1u16.to_le_bytes()); // type: icon
    out.extend_from_slice(&(imgs.len() as u16).to_le_bytes());
    let mut offset = 6 + 16 * imgs.len() as u32;
    for im in imgs {
        let dim = if im.size >= 256 { 0u8 } else { im.size as u8 };
        out.push(dim);
        out.push(dim);
        out.push(0);
        out.push(0);
        out.extend_from_slice(&1u16.to_le_bytes()); // planes
        out.extend_from_slice(&32u16.to_le_bytes()); // bpp
        out.extend_from_slice(&(im.data.len() as u32).to_le_bytes());
        out.extend_from_slice(&offset.to_le_bytes());
        offset += im.data.len() as u32;
    }
    for im in imgs {
        out.extend_from_slice(&im.data);
    }
    out
}

fn make_ico(f: &impl Fn(u32) -> Vec<u8>, sizes: &[u32]) -> Vec<u8> {
    let imgs: Vec<Img> = sizes
        .iter()
        .map(|&s| {
            let rgba = f(s);
            let data = if s >= 128 {
                png_encode(s, s, &rgba)
            } else {
                bmp_entry(s, &rgba)
            };
            Img { size: s, data }
        })
        .collect();
    ico_encode(&imgs)
}

// ---------------------------------------------------------------------------
// 格式清单
// ---------------------------------------------------------------------------

pub const FORMATS: &[(&str, u32, &str)] = &[
    // 文件名, 主色, 标签
    ("csa", 0x0F6CBD, "CSA"),
    ("zip", 0xF2A33C, "ZIP"),
    ("rar", 0x8B5CF6, "RAR"),
    ("7z", 0x14B8A6, "7Z"),
    ("tar", 0x64748B, "TAR"),
    ("gz", 0x22A06B, "GZ"),
    ("xz", 0x4F46E5, "XZ"),
    ("bz2", 0xEA580C, "BZ2"),
    ("zst", 0x0891B2, "ZST"),
    ("lz4", 0xDB2777, "LZ4"),
    ("br", 0xDC2626, "BR"),
    ("sz", 0x9333EA, "SZ"),
    ("iso", 0x2563EB, "ISO"),
    ("cab", 0x0891B2, "CAB"),
    ("lzh", 0xA855F7, "LZH"),
    ("cpio", 0x0D9488, "CPIO"),
    ("deb", 0xBE185D, "DEB"),
    ("rpm", 0xEA580C, "RPM"),
    ("wim", 0x4F46E5, "WIM"),
];

// ---------------------------------------------------------------------------
// 预览图（供人工审查）
// ---------------------------------------------------------------------------

struct Canvas {
    w: u32,
    h: u32,
    px: Vec<u8>, // 直通 alpha
}

impl Canvas {
    fn new(w: u32, h: u32, bg: [u8; 4]) -> Self {
        let mut px = vec![0u8; (w * h * 4) as usize];
        for i in 0..(w * h) as usize {
            px[i * 4..i * 4 + 4].copy_from_slice(&bg);
        }
        Self { w, h, px }
    }

    fn blend(&mut self, x: i32, y: i32, c: [f32; 4]) {
        if x < 0 || y < 0 || x >= self.w as i32 || y >= self.h as i32 || c[3] <= 0.0 {
            return;
        }
        let i = ((y as u32 * self.w + x as u32) * 4) as usize;
        let a = c[3];
        for k in 0..3 {
            let dst = self.px[i + k] as f32 / 255.0;
            self.px[i + k] = ((dst * (1.0 - a) + c[k] * a).clamp(0.0, 1.0) * 255.0).round() as u8;
        }
    }

    fn blit(&mut self, rgba: &[u8], size: u32, x0: i32, y0: i32) {
        let inv = 1.0 / 255.0;
        for y in 0..size as i32 {
            for x in 0..size as i32 {
                let i = ((y as u32 * size + x as u32) * 4) as usize;
                self.blend(
                    x0 + x,
                    y0 + y,
                    [
                        rgba[i] as f32 * inv,
                        rgba[i + 1] as f32 * inv,
                        rgba[i + 2] as f32 * inv,
                        rgba[i + 3] as f32 * inv,
                    ],
                );
            }
        }
    }

    /// 用点阵字体画标签（预览图里的格式名）
    /// 预览图上的说明文字：同一套笔画字体，`h` 为大写高度（像素）。
    /// 画一段文字：x0/y0 是大写字母的左上角，cap 是大写高度（像素）。
    /// 与图标标签共用同一套字体光栅，预览标题和图标里的字才是一致的。
    fn text(&mut self, s: &str, x0: i32, y0: i32, cap: u32, color: [f32; 4]) {
        if s.is_empty() || cap == 0 {
            return;
        }
        let (mw, mh, a, cap_top, _) = raster_label(s, cap as f32 / CAP_RATIO, f32::MAX);
        if mw == 0 {
            return;
        }
        let oy = y0 - cap_top.round() as i32;
        for my in 0..mh {
            for mx in 0..mw {
                let cov = a[my * mw + mx];
                if cov > 0.002 {
                    let c = [color[0], color[1], color[2], color[3] * cov];
                    self.blend(x0 + mx as i32, oy + my as i32, c);
                }
            }
        }
    }
}

// ---------------------------------------------------------------------------
// 标签排版小工具
// ---------------------------------------------------------------------------

/// 三角形内测
fn in_tri(u: f32, v: f32, a: (f32, f32), b: (f32, f32), c: (f32, f32)) -> bool {
    let d = |p: (f32, f32), q: (f32, f32), r: (f32, f32)| {
        (q.0 - p.0) * (r.1 - p.1) - (q.1 - p.1) * (r.0 - p.0)
    };
    let (p, q, r) = (d(a, b, (u, v)), d(b, c, (u, v)), d(c, a, (u, v)));
    (p >= 0.0 && q >= 0.0 && r >= 0.0) || (p <= 0.0 && q <= 0.0 && r <= 0.0)
}

/// 在该底色上能看清的字体色：亮底取深字，暗底取白字
fn on_color(col: [f32; 3]) -> [f32; 3] {
    let luma = 0.2126 * col[0] + 0.7152 * col[1] + 0.0722 * col[2];
    if luma > 0.58 {
        shade(col, -0.66)
    } else {
        [1.0, 1.0, 1.0]
    }
}

const PAPER: [f32; 3] = [0.984, 0.988, 0.996];

// ---------------------------------------------------------------------------
// 四套候选风格（只用于预览挑选，选定后再切 write_icons）
// ---------------------------------------------------------------------------

/// 风格 A「色头卡片」：圆角卡片，顶部一块主色头，下方白区放深色标签。
/// 最接近现代办公软件的文件图标：小尺寸退化成「色头 + 白卡」，仍然好认。
fn sample_head_card(u: f32, v: f32, col: [f32; 3], lb: &Label, size: u32) -> Rgba {
    const X0: f32 = 0.055;
    const X1: f32 = 0.945;
    const Y0: f32 = 0.055;
    const Y1: f32 = 0.945;
    const RAD: f32 = 0.19;
    if !in_rrect(u, v, X0, X1, Y0, Y1, RAD) {
        return NONE;
    }
    let edge = (1.0 / size as f32).max(0.009);
    let head = Y0 + 0.335;
    // 整圈 1px 主色描边
    if !in_rrect(u, v, X0 + edge, X1 - edge, Y0 + edge, Y1 - edge, RAD - edge) {
        return [col[0], col[1], col[2], 1.0];
    }
    if v < head {
        let t = (v - Y0) / (head - Y0);
        let c = mix(shade(col, 0.14), shade(col, -0.10), t);
        return [c[0], c[1], c[2], 1.0];
    }
    // 头部下沿压一道深线，让两块分得开
    if v < head + edge * 1.4 {
        let c = shade(col, -0.28);
        return [c[0], c[1], c[2], 1.0];
    }
    if lb.hit(u, v) {
        let c = shade(col, -0.36);
        return [c[0], c[1], c[2], 1.0];
    }
    [PAPER[0], PAPER[1], PAPER[2], 1.0]
}

/// 风格 B「实色砖」：整块圆角实心主色 + 白标签，最"应用图标"的一套。
/// 十六个格式之间靠色相区分，色盲/缩小后靠字形，标签用笔画字体所以不糊。
fn sample_solid_tile(u: f32, v: f32, col: [f32; 3], lb: &Label, size: u32) -> Rgba {
    const R: f32 = 0.055;
    const RAD: f32 = 0.235;
    if !in_rrect(u, v, R, 1.0 - R, R, 1.0 - R, RAD) {
        return NONE;
    }
    let edge = (1.0 / size as f32).max(0.008);
    if !in_rrect(
        u,
        v,
        R + edge,
        1.0 - R - edge,
        R + edge,
        1.0 - R - edge,
        RAD - edge,
    ) {
        let c = shade(col, -0.26);
        return [c[0], c[1], c[2], 1.0];
    }
    let t = (v - R) / (1.0 - 2.0 * R);
    let body = mix(shade(col, 0.20), shade(col, -0.16), t.powf(1.15));
    if lb.hit(u, v) {
        let c = on_color(body);
        return [c[0], c[1], c[2], 1.0];
    }
    [body[0], body[1], body[2], 1.0]
}

/// 风格 C「折角纸」：白纸 + 右上折角 + 底部主色带（带内白标签）。
/// 文档语义最直白的一套，与系统里「一张纸」的认知一致。
fn sample_fold_sheet(u: f32, v: f32, col: [f32; 3], lb: &Label, size: u32) -> Rgba {
    const X0: f32 = 0.075;
    const X1: f32 = 0.925;
    const Y0: f32 = 0.045;
    const Y1: f32 = 0.955;
    const RAD: f32 = 0.115;
    const FX: f32 = 0.675; // 折角起点（顶边）
    const FY: f32 = 0.255; // 折角终点（右边）
    if !in_rrect(u, v, X0, X1, Y0, Y1, RAD) {
        return NONE;
    }
    // 右上斜切：斜线右侧的角被折掉了
    if u > FX && v < FY && (u - FX) > (v - Y0) {
        return NONE;
    }
    let edge = (1.0 / size as f32).max(0.009);
    let band = Y1 - 0.30;
    // 折角翻面：斜边左下那块三角
    let flap = ((FX, Y0), (FX, FY), (FX + (FY - Y0), FY));
    if in_tri(u, v, flap.0, flap.1, flap.2) {
        if (v - Y0) - (u - FX) < edge * 1.4 {
            let c = shade(col, -0.12);
            return [c[0], c[1], c[2], 1.0];
        }
        // 翻面别用「主色提亮」：浅底色上会跟白纸糊在一起，改成跟纸色混→永远看得见折痕
        let c = mix(PAPER, col, 0.30);
        return [c[0], c[1], c[2], 1.0];
    }
    if v >= band {
        // 色带上沿一条亮线
        if v < band + edge * 1.2 {
            let c = shade(col, 0.38);
            return [c[0], c[1], c[2], 1.0];
        }
        if lb.hit(u, v) {
            return [1.0, 1.0, 1.0, 1.0];
        }
        let t = (v - band) / (Y1 - band);
        let c = mix(col, shade(col, -0.16), t);
        return [c[0], c[1], c[2], 1.0];
    }
    // 纸面描边
    if !in_rrect(u, v, X0 + edge, X1 - edge, Y0 + edge, Y1 - edge, RAD - edge) {
        return [col[0], col[1], col[2], 1.0];
    }
    [PAPER[0], PAPER[1], PAPER[2], 1.0]
}

/// 风格 D「双层」：后面一张深色卡 + 前面一张白卡（左侧主色背脊 + 深色标签）。
/// 把「套娃/打包」这件事直接画出来：看得见第二层。
fn sample_stack(u: f32, v: f32, col: [f32; 3], lb: &Label, size: u32) -> Rgba {
    const FX0: f32 = 0.045;
    const FX1: f32 = 0.755;
    const FY0: f32 = 0.075;
    const FY1: f32 = 0.805;
    const FRAD: f32 = 0.14;
    const BX0: f32 = 0.265;
    const BX1: f32 = 0.955;
    const BY0: f32 = 0.235;
    const BY1: f32 = 0.925;
    const BRAD: f32 = 0.14;
    let edge = (1.0 / size as f32).max(0.009);
    let spine = FX0 + 0.15;
    if in_rrect(u, v, FX0, FX1, FY0, FY1, FRAD) {
        if !in_rrect(
            u,
            v,
            FX0 + edge,
            FX1 - edge,
            FY0 + edge,
            FY1 - edge,
            FRAD - edge,
        ) {
            return [col[0], col[1], col[2], 1.0];
        }
        if u < spine {
            let t = (v - FY0) / (FY1 - FY0);
            let c = mix(shade(col, 0.12), shade(col, -0.18), t);
            return [c[0], c[1], c[2], 1.0];
        }
        if lb.hit(u, v) {
            let c = shade(col, -0.38);
            return [c[0], c[1], c[2], 1.0];
        }
        return [PAPER[0], PAPER[1], PAPER[2], 1.0];
    }
    if in_rrect(u, v, BX0, BX1, BY0, BY1, BRAD) {
        let t = (v - BY0) / (BY1 - BY0);
        let c = mix(shade(col, 0.02), shade(col, -0.36), t);
        return [c[0], c[1], c[2], 1.0];
    }
    NONE
}

fn style_pixels(style: usize, size: u32, color: u32, label: &'static str) -> Vec<u8> {
    let col = rgb(color);
    // 四套风格的标签位置 / 大写高度 / 可用宽度，与各 sample 函数里的几何一致
    let (cx, cy, cap, max_w) = match style {
        0 => (0.5, 0.6715, 0.20, 0.74),
        1 => (0.5, 0.515, 0.27, 0.72),
        2 => (0.5, 0.803, 0.165, 0.78),
        _ => (0.483, 0.44, 0.20, 0.50),
    };
    let lb = label_build(label, cx, cy, cap, max_w, size);
    render(size, |u, v| match style {
        0 => sample_head_card(u, v, col, &lb, size),
        1 => sample_solid_tile(u, v, col, &lb, size),
        2 => sample_fold_sheet(u, v, col, &lb, size),
        _ => sample_stack(u, v, col, &lb, size),
    })
}

// ---------------------------------------------------------------------------
// 定案预览：只展示 256 这一档
// ---------------------------------------------------------------------------

/// 整排缩到 96 看排面，挑两个 1:1 直出看锐度，底部深色条检查深色桌面下的可读性。
/// 预览上的说明文字同样走 Outfit 子集，所以只能是 ASCII（子集里没有 CJK）。
fn build_final_preview() -> (u32, u32, Vec<u8>) {
    let cols = FORMATS.len() as u32;
    let cell = 108u32;
    let pad = 24u32;
    let w = pad * 2 + cell * cols;
    let row1 = 54u32;
    let row2 = 186u32;
    let dark_y = row2 + ICON_SIZE + 30;
    let h = dark_y + 88 + pad;

    let mut cv = Canvas::new(w, h, [0xF3, 0xF4, 0xF6, 255]);
    cv.text(
        &format!(
            "D  STACKED      {} FORMATS      256 PX  ONLY",
            FORMATS.len()
        ),
        pad as i32,
        (pad - 10) as i32,
        13,
        [0.24, 0.27, 0.31, 1.0],
    );

    cv.text(
        "CSA  /  ZIP  AT 1:1  256 PX",
        (w / 2 - 78) as i32,
        (row2 + ICON_SIZE + 8) as i32,
        10,
        [0.44, 0.47, 0.51, 1.0],
    );

    for (ci, (_, color, label)) in FORMATS.iter().enumerate() {
        let cx = pad + ci as u32 * cell;
        let img = icon_pixels(96, *color, label);
        cv.blit(&img, 96, (cx + (cell - 96) / 2) as i32, row1 as i32);
        cv.text(
            label,
            (cx + 4) as i32,
            (row1 + 96 + 8) as i32,
            9,
            [0.40, 0.43, 0.47, 1.0],
        );
    }

    // 1:1 直出：不做任何缩放，看的就是 ICO 里那一条
    let demo = [
        ("CSA", FORMATS[0].1, FORMATS[0].2),
        ("ZIP", FORMATS[1].1, FORMATS[1].2),
    ];
    let total = ICON_SIZE * 2 + 40;
    for (i, (_, color, label)) in demo.iter().enumerate() {
        let x = (w - total) / 2 + i as u32 * (ICON_SIZE + 40);
        let img = icon_pixels(ICON_SIZE, *color, label);
        cv.blit(&img, ICON_SIZE, x as i32, row2 as i32);
    }

    for y in dark_y..h {
        for x in 0..w {
            let i = ((y * w + x) * 4) as usize;
            cv.px[i..i + 4].copy_from_slice(&[0x1C, 0x1C, 0x1E, 255]);
        }
    }
    for (ci, (_, color, label)) in FORMATS.iter().enumerate() {
        let cx = pad + ci as u32 * cell;
        let img = icon_pixels(56, *color, label);
        cv.blit(
            &img,
            56,
            (cx + (cell - 56) / 2) as i32,
            (dark_y + 16) as i32,
        );
    }
    (w, h, cv.px)
}

// ---------------------------------------------------------------------------
// 供文件关联使用：把全套 ICO 落到指定目录
// ---------------------------------------------------------------------------

/// 定案尺寸：**只出 256×256 一档**，降采样交给系统。
///
/// 256 是 ICO 容器的上限（再大 Windows 也不认），按这一档画到最细，
/// 资源管理器要 16/32/48 由它自己抽。ICO 里只放一个 PNG 条目，
/// 不做多档手绘——小尺寸手绘那套 16px 上认不出字形，反而是干扰。
pub const ICON_SIZE: u32 = 256;

/// 定案风格的裸像素：风格 D「双层」（后深前白、左侧主色背脊）。
/// 所有出口（ICO、PNG、预览）都走这里，避免两处几何走样。
pub fn icon_pixels(size: u32, color: u32, label: &'static str) -> Vec<u8> {
    style_pixels(3, size, color, label)
}

/// 图标集版本：图标画法变了就跟着改，缓存才会重画。集成面板上每勾一次都会走到
/// [`write_icons`]，二十张 256px 图标重画一遍没必要。
const ICON_SET: &str = env!("CARGO_PKG_VERSION");

/// 写出各格式的 ICO 与程序图标。文件关联的 `DefaultIcon` 必须指向一个**真实
/// 存在**的文件，所以注册前先把它们落地，而不是只依赖 exe 内嵌资源。
pub fn write_icons(dir: &Path) -> anyhow::Result<()> {
    fs::create_dir_all(dir)?;
    let stamp = dir.join(".version");
    let current = fs::read_to_string(&stamp).is_ok_and(|s| s.trim() == ICON_SET)
        && dir.join("miocompression.ico").is_file()
        && FORMATS
            .iter()
            .all(|(name, _, _)| dir.join(format!("{name}.ico")).is_file());
    if current {
        return Ok(());
    }
    let sizes = [ICON_SIZE];
    for (name, color, label) in FORMATS {
        let ico = make_ico(&|s| icon_pixels(s, *color, label), &sizes);
        fs::write(dir.join(format!("{name}.ico")), ico)?;
    }
    let app = make_ico(&|s| logo_pixels(s), &sizes);
    fs::write(dir.join("miocompression.ico"), app)?;
    fs::write(&stamp, ICON_SET)?;
    Ok(())
}

/// 双线性采样一个点，返回**未预乘**的 (r,g,b 0..255, a 0..1)
fn bilinear(src: &[u8], sw: u32, sh: u32, sx: f32, sy: f32) -> [f32; 4] {
    let x0 = sx.floor();
    let y0 = sy.floor();
    let fx = sx - x0;
    let fy = sy - y0;
    let x0i = x0.clamp(0.0, (sw - 1) as f32) as u32;
    let x1i = (x0i + 1).min(sw - 1);
    let y0i = y0.clamp(0.0, (sh - 1) as f32) as u32;
    let y1i = (y0i + 1).min(sh - 1);
    let mut out = [0f32; 4];
    for (px, py, w) in [
        (x0i, y0i, (1.0 - fx) * (1.0 - fy)),
        (x1i, y0i, fx * (1.0 - fy)),
        (x0i, y1i, (1.0 - fx) * fy),
        (x1i, y1i, fx * fy),
    ] {
        if w <= 0.0 {
            continue;
        }
        let i = ((py * sw + px) * 4) as usize;
        out[0] += src[i] as f32 * w;
        out[1] += src[i + 1] as f32 * w;
        out[2] += src[i + 2] as f32 * w;
        out[3] += (src[i + 3] as f32 / 255.0) * w;
    }
    out
}

/// 重采样（超采样 + 双线性，按 alpha 预乘加权）。
///
/// 缩小（128→44）时每个目标像素要走满源覆盖区，只取一个双线性点会糊成一片；
/// 放大（128→256）时源覆盖不足一个像素，一个采样点就是标准双线性。两件事
/// 用同一个采样密度公式 `ceil(scale)` 就都照顾到了。
pub fn resample_rgba(src: &[u8], sw: u32, sh: u32, dw: u32, dh: u32) -> Vec<u8> {
    let mut out = vec![0u8; (dw * dh * 4) as usize];
    let n = ((sw as f32 / dw as f32).ceil() as u32).clamp(1, 8);
    let taps = (n * n) as f32;

    for y in 0..dh {
        for x in 0..dw {
            let mut acc = [0f32; 4];
            for j in 0..n {
                for i in 0..n {
                    let ox = (i as f32 + 0.5) / n as f32;
                    let oy = (j as f32 + 0.5) / n as f32;
                    let sx = (x as f32 + ox) * sw as f32 / dw as f32 - 0.5;
                    let sy = (y as f32 + oy) * sh as f32 / dh as f32 - 0.5;
                    let c = bilinear(src, sw, sh, sx, sy);
                    acc[0] += c[0] * c[3];
                    acc[1] += c[1] * c[3];
                    acc[2] += c[2] * c[3];
                    acc[3] += c[3];
                }
            }
            let o = ((y * dw + x) * 4) as usize;
            if acc[3] > 0.0001 {
                // 颜色已经是 0..255 尺度（源就是 u8），只需 clamp，不能再乘 255
                for k in 0..3 {
                    out[o + k] = (acc[k] / acc[3]).clamp(0.0, 255.0).round() as u8;
                }
                out[o + 3] = ((acc[3] / taps).clamp(0.0, 1.0) * 255.0).round() as u8;
            }
        }
    }
    out
}

/// 角色图在任意尺寸下的裸 RGBA。ICO 与 PNG 都从这里出发。
fn logo_pixels(size: u32) -> Vec<u8> {
    let s = crate::LOGO_SIZE as u32;
    resample_rgba(crate::logo_data(), s, s, size, size)
}

/// 裸 RGBA 版本，给 egui 的窗口图标用（它要的是像素而不是编码后的 PNG）。
pub fn logo_rgba(size: u32) -> Vec<u8> {
    logo_pixels(size)
}

/// 稀疏包清单要求的方形 Logo：从界面用的角色图缩放而来。
///
/// 右键菜单里的图标必须是用户画的那张角色图，不能是程序化生成的替代品——
/// 清单里写的这几个 PNG 就是资源管理器里显示给用户看的脸。
pub fn logo_png(size: u32) -> anyhow::Result<Vec<u8>> {
    Ok(png_encode(size, size, &logo_pixels(size)))
}

// ---------------------------------------------------------------------------
// 入口
// ---------------------------------------------------------------------------

pub fn run(out: &Path) -> anyhow::Result<()> {
    let icons_dir = out.join("icons");
    let png_dir = out.join("png");
    fs::create_dir_all(&icons_dir)?;
    fs::create_dir_all(&png_dir)?;
    let sizes = [ICON_SIZE];

    // 程序自身图标（角色图，单档 256）
    let app = make_ico(&|s| logo_pixels(s), &sizes);
    fs::write(icons_dir.join("miocompression.ico"), &app)?;
    // 稀疏包清单要求的方形 Logo
    fs::write(out.join("logo.png"), logo_png(256)?)?;

    // 各格式的文件图标：风格 D，只出 256 一档
    for (name, color, label) in FORMATS {
        let ico = make_ico(&|s| icon_pixels(s, *color, label), &sizes);
        fs::write(icons_dir.join(format!("{name}.ico")), &ico)?;
        let px = icon_pixels(ICON_SIZE, *color, label);
        fs::write(
            png_dir.join(format!("{name}.png")),
            png_encode(ICON_SIZE, ICON_SIZE, &px),
        )?;
    }

    let (fw, fh, fpx) = build_final_preview();
    fs::write(out.join("final_preview.png"), png_encode(fw, fh, &fpx))?;

    println!("图标已输出到 {}", out.display());
    println!(
        "  icons/*.ico  {} 个格式，单档 {}×{}（PNG 条目）",
        FORMATS.len(),
        ICON_SIZE,
        ICON_SIZE
    );
    println!("  png/*.png    同上裸 PNG {}×{}", ICON_SIZE, ICON_SIZE);
    println!("  logo.png     稀疏包方形 Logo (256)");
    println!("  final_preview.png 定案预览 {}×{}", fw, fh);
    Ok(())
}
