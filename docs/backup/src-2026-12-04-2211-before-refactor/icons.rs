//! 图标生成器：程序化绘制各格式的 ICO 与包清单所需的 PNG。
//!
//! 为什么不用现成图标：要给十几种归档格式成套的、风格统一且能随品牌色调整的图标，
//! 外部素材要么风格不齐、要么授权不明。这里用同一套几何绘制，输出 16–256 全尺寸。
//!
//! 用法：`MioCompression.exe --make-icons <输出目录>`
//! 会写出 `<目录>/icons/*.ico`、`<目录>/logo.png`（稀疏包用）与 `preview.png`（人工审查用）。

use std::fs;
use std::path::Path;

// ---------------------------------------------------------------------------
// 小工具：颜色与 5×7 点阵字体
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

/// 5×7 点阵字形（够覆盖 CSA/ZIP/RAR/7Z/TAR/GZ/XZ/BZ2/ZST/LZ4/BR/SZ 这些标签）
fn glyph(ch: char) -> [&'static str; 7] {
    match ch {
        'A' => ["01110", "10001", "10001", "11111", "10001", "10001", "10001"],
        'B' => ["11110", "10001", "10001", "11110", "10001", "10001", "11110"],
        'C' => ["01110", "10001", "10000", "10000", "10000", "10001", "01110"],
        'D' => ["11110", "10001", "10001", "10001", "10001", "10001", "11110"],
        'E' => ["11111", "10000", "10000", "11110", "10000", "10000", "11111"],
        'G' => ["01110", "10001", "10000", "10111", "10001", "10001", "01111"],
        'I' => ["11111", "00100", "00100", "00100", "00100", "00100", "11111"],
        'K' => ["10001", "10010", "10100", "11000", "10100", "10010", "10001"],
        'L' => ["10000", "10000", "10000", "10000", "10000", "10000", "11111"],
        'M' => ["10001", "11011", "10101", "10101", "10001", "10001", "10001"],
        'N' => ["10001", "11001", "10101", "10011", "10001", "10001", "10001"],
        'O' => ["01110", "10001", "10001", "10001", "10001", "10001", "01110"],
        'P' => ["11110", "10001", "10001", "11110", "10000", "10000", "10000"],
        'R' => ["11110", "10001", "10001", "11110", "10100", "10010", "10001"],
        'S' => ["01111", "10000", "10000", "01110", "00001", "00001", "11110"],
        'T' => ["11111", "00100", "00100", "00100", "00100", "00100", "00100"],
        'U' => ["10001", "10001", "10001", "10001", "10001", "10001", "01110"],
        'X' => ["10001", "10001", "01010", "00100", "01010", "10001", "10001"],
        'Z' => ["11111", "00001", "00010", "00100", "01000", "10000", "11111"],
        '0' => ["01110", "10001", "10011", "10101", "11001", "10001", "01110"],
        '2' => ["01110", "10001", "00001", "00110", "01000", "10000", "11111"],
        '4' => ["00010", "00110", "01010", "10010", "11111", "00010", "00010"],
        '7' => ["11111", "00001", "00010", "00100", "01000", "01000", "01000"],
        '3' => ["01110", "10001", "00001", "00110", "00001", "10001", "01110"],
        'V' => ["10001", "10001", "10001", "10001", "10001", "01010", "00100"],
        _ => ["00000", "00000", "00000", "00000", "00000", "00000", "00000"],
    }
}

fn glyph_bit(ch: char, cx: f32, cy: f32) -> bool {
    if !(0.0..5.0).contains(&cx) || !(0.0..7.0).contains(&cy) {
        return false;
    }
    let row = glyph(ch)[cy as usize];
    row.as_bytes()[cx as usize] == b'1'
}

/// 7×9 精细字形：大尺寸图标（≥40px）用它，笔画比 5×7 细腻近一倍，
/// 256px 下放大也不会呈现明显的方块马赛克。覆盖全部归档格式标签所需字符。
fn glyph_hi(ch: char) -> [&'static str; 9] {
    match ch {
        'A' => ["0011100","0100010","0100010","1111111","0100010","0100010","0100010","0100010","0000000"],
        'B' => ["1111110","0100010","0100010","1111110","0100010","0100010","0100010","1111110","0000000"],
        'C' => ["0011110","0100001","0100000","0100000","0100000","0100000","0100001","0011110","0000000"],
        'D' => ["1111110","0100010","0100010","0100010","0100010","0100010","0100010","1111110","0000000"],
        'E' => ["1111111","0100000","0100000","1111110","0100000","0100000","0100000","1111111","0000000"],
        'F' => ["1111111","0100000","0100000","1111110","0100000","0100000","0100000","0100000","0000000"],
        'G' => ["0011110","0100001","0100000","0100111","0100001","0100001","0100001","0011110","0000000"],
        'I' => ["1111111","0011100","0011100","0011100","0011100","0011100","0011100","1111111","0000000"],
        'K' => ["0100010","0100100","0101000","0110000","0101000","0100100","0100010","0100001","0000000"],
        'L' => ["0100000","0100000","0100000","0100000","0100000","0100000","0100000","1111111","0000000"],
        'M' => ["1000001","1100011","1010101","1010101","1001001","1000001","1000001","1000001","0000000"],
        'N' => ["0100001","0110001","0101001","0100101","0100011","0100001","0100001","0100001","0000000"],
        'O' => ["0011100","0100010","0100010","0100010","0100010","0100010","0100010","0011100","0000000"],
        'P' => ["1111110","0100010","0100010","1111110","0100000","0100000","0100000","0100000","0000000"],
        'R' => ["1111110","0100010","0100010","1111110","0101000","0100100","0100010","0100001","0000000"],
        'S' => ["0011111","0100000","0100000","0011110","0000001","0000001","0100001","1111110","0000000"],
        'T' => ["1111111","0011100","0011100","0011100","0011100","0011100","0011100","0011100","0000000"],
        'U' => ["0100010","0100010","0100010","0100010","0100010","0100010","0100010","0011100","0000000"],
        'V' => ["1000001","1000001","1000001","1000001","1000001","0100010","0100010","0011100","0000000"],
        'W' => ["1000001","1000001","1000001","1010101","1010101","1010101","1101011","1000001","0000000"],
        'X' => ["0100010","0100010","0010100","0001000","0001000","0001000","0010100","0100010","0000000"],
        'Y' => ["1000001","1000001","0100010","0010100","0001000","0001000","0001000","0001000","0000000"],
        'Z' => ["1111111","0000010","0000100","0001000","0010000","0100000","0100000","1111111","0000000"],
        '0' => ["0011100","0100010","0100110","0101010","0110010","0100010","0100010","0011100","0000000"],
        '1' => ["0011100","0100010","0000010","0000010","0000010","0000010","0000010","0000010","0000000"],
        '2' => ["0111110","1000001","0000001","0000010","0000100","0001000","0010000","1111111","0000000"],
        '3' => ["1111110","0000001","0000001","0111110","0000001","0000001","1000001","0111110","0000000"],
        '4' => ["0000010","0000110","0001010","0010010","0100010","1111111","0000010","0000010","0000000"],
        '5' => ["1111111","1000000","1111110","0000001","0000001","1000001","0100010","0011100","0000000"],
        '6' => ["0011110","0100000","1000000","1111110","1000001","1000001","1000001","0111110","0000000"],
        '7' => ["1111111","0000001","0000010","0000100","0001000","0001000","0001000","0001000","0000000"],
        '8' => ["0111110","1000001","1000001","0111110","1000001","1000001","1000001","0111110","0000000"],
        '9' => ["0111110","1000001","1000001","0111111","0000001","0000010","0000100","0111100","0000000"],
        _ => ["0000000","0000000","0000000","0000000","0000000","0000000","0000000","0000000","0000000"],
    }
}

fn glyph_hi_bit(ch: char, cx: f32, cy: f32) -> bool {
    if !(0.0..7.0).contains(&cx) || !(0.0..9.0).contains(&cy) {
        return false;
    }
    let row = glyph_hi(ch)[cy as usize];
    row.as_bytes()[cx as usize] == b'1'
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
// 纸型文件图标：白纸 + 折角 + 底部色带 + 三字母标签
// ---------------------------------------------------------------------------

// 纸张几何（单位坐标）。宽高比 0.87 : 0.89 ≈ 1 : 1.02，
// 刻意做得接近正方——太瘦的「纸片」在 16px 任务栏/资源管理器里认不出字形。
const SX0: f32 = 0.065;
const SX1: f32 = 0.935;
const SY0: f32 = 0.055;
const SY1: f32 = 0.945;
const SRAD: f32 = 0.10;
const FOLD_X: f32 = 0.725; // 折角起点（顶边）
const FOLD_Y: f32 = 0.265; // 折角终点（右边）；与 FOLD_X 一起保证 45° 斜切
const BAND_Y: f32 = 0.60; // 色带起点

fn sheet_inside(u: f32, v: f32) -> bool {
    if !in_rrect(u, v, SX0, SX1, SY0, SY1, SRAD) {
        return false;
    }
    // 右上角斜切
    if u > FOLD_X && v < FOLD_Y && (u - FOLD_X) > (v - SY0) {
        return false;
    }
    true
}

fn fold_inside(u: f32, v: f32) -> bool {
    u >= FOLD_X && v <= FOLD_Y && (u - FOLD_X) <= (v - SY0)
}

/// 文字排布：返回标签总宽度（单位坐标）
fn label_metrics(label: &str) -> (f32, f32) {
    let h = 0.185; // 字高
    let w = h * 5.0 / 7.0;
    let gap = h * 0.12;
    let n = label.chars().count() as f32;
    (n * w + (n - 1.0).max(0.0) * gap, h)
}

fn text_hit(u: f32, v: f32, label: &str) -> bool {
    let (total, h) = label_metrics(label);
    let x0 = 0.5 - total / 2.0;
    let y0 = (BAND_Y + SY1) / 2.0 - h / 2.0;
    text_hit_at(u, v, label, x0, y0, h)
}

/// 在任意位置排版标签：x0/y0 为左上角，h 为字高
fn text_hit_at(u: f32, v: f32, label: &str, x0: f32, y0: f32, h: f32) -> bool {
    let w = h * 5.0 / 7.0;
    let gap = h * 0.12;
    let n = label.chars().count() as f32;
    let total = n * w + (n - 1.0).max(0.0) * gap;
    if u < x0 || u > x0 + total || v < y0 || v > y0 + h {
        return false;
    }
    let mut cursor = x0;
    for ch in label.chars() {
        if u >= cursor && u <= cursor + w {
            let cx = (u - cursor) / w * 5.0;
            let cy = (v - y0) / h * 7.0;
            return glyph_bit(ch, cx, cy);
        }
        cursor += w + gap;
    }
    false
}

/// 7×9 精细字形排版：与 text_hit_at 同构，仅字形网格不同
fn text_hit_hi(u: f32, v: f32, label: &str, x0: f32, y0: f32, h: f32) -> bool {
    let w = h * 7.0 / 9.0;
    let gap = h * 0.16;
    let n = label.chars().count() as f32;
    let total = n * w + (n - 1.0).max(0.0) * gap;
    if u < x0 || u > x0 + total || v < y0 || v > y0 + h {
        return false;
    }
    let mut cursor = x0;
    for ch in label.chars() {
        if u >= cursor && u <= cursor + w {
            let cx = (u - cursor) / w * 7.0;
            let cy = (v - y0) / h * 9.0;
            return glyph_hi_bit(ch, cx, cy);
        }
        cursor += w + gap;
    }
    false
}

/// 大尺寸图标上的清晰标签：整段水平居中，字高 h，垂直中心 y_center
fn label_hi_hit(u: f32, v: f32, label: &str, y_center: f32, h: f32) -> bool {
    let w = h * 7.0 / 9.0;
    let gap = h * 0.16;
    let n = label.chars().count() as f32;
    let total = n * w + (n - 1.0).max(0.0) * gap;
    text_hit_hi(u, v, label, 0.5 - total / 2.0, y_center - h / 2.0, h)
}

fn sample_file(u: f32, v: f32, col: [f32; 3], label: &str, size: u32) -> Rgba {
    if !sheet_inside(u, v) {
        return NONE;
    }
    // 小尺寸（<40px）不画白纸：浅色背景上白纸等于隐形，改用实色纸型 + 亮折角
    let compact = size < 40;
    let with_text = size >= 40;
    // 描边至少 1px，保证浅色背景下轮廓成立
    let edge = (1.0 / size as f32).max(0.010);

    if fold_inside(u, v) {
        let c = if compact {
            shade(col, 0.55)
        } else {
            shade(col, 0.82)
        };
        return [c[0], c[1], c[2], 1.0];
    }

    // 近轮廓处压描边
    let near = !sheet_inside(u - edge, v)
        || !sheet_inside(u + edge, v)
        || !sheet_inside(u, v - edge)
        || !sheet_inside(u, v + edge);

    if compact {
        if near {
            let c = shade(col, -0.30);
            return [c[0], c[1], c[2], 1.0];
        }
        let c = mix(shade(col, 0.06), shade(col, -0.06), v);
        return [c[0], c[1], c[2], 1.0];
    }

    // 纸张
    let paper = [0.984, 0.988, 0.996];
    if v >= BAND_Y {
        let t = ((v - BAND_Y) / (SY1 - BAND_Y)).clamp(0.0, 1.0);
        let c = mix(shade(col, 0.16), shade(col, -0.10), t);
        let mut out = [c[0], c[1], c[2], 1.0];
        let hit = if size >= 64 {
            // 大尺寸：7×9 精细字形，笔画细腻，256px 下不糊
            label_hi_hit(u, v, label, (BAND_Y + SY1) / 2.0, 0.21)
        } else if with_text {
            text_hit(u, v, label)
        } else {
            false
        };
        if hit {
            out = [1.0, 1.0, 1.0, 1.0];
        }
        // 色带上沿一条亮线
        if (v - BAND_Y).abs() < 0.006 {
            out = [1.0, 1.0, 1.0, 1.0];
        }
        return out;
    }
    if near {
        let c = [0.70, 0.75, 0.81];
        return [c[0], c[1], c[2], 1.0];
    }
    [paper[0], paper[1], paper[2], 1.0]
}

// ---------------------------------------------------------------------------
// 备选风格：整块色卡 + 白字（与程序自身图标同一套语言）
// ---------------------------------------------------------------------------

fn sample_tile(u: f32, v: f32, col: [f32; 3], label: &str, size: u32) -> Rgba {
    if !in_rrect(u, v, 0.03, 0.97, 0.03, 0.97, 0.21) {
        return NONE;
    }
    let t = ((u * 0.30 + v * 0.70) - 0.03) / 0.94;
    let c = mix(shade(col, 0.12), shade(col, -0.10), t);
    // 顶部一条极淡高光，增加「按键/卡片」的立体感
    if v < 0.10 {
        let k = (1.0 - v / 0.10) * 0.18;
        let lit = mix(c, [1.0, 1.0, 1.0], k);
        return [lit[0], lit[1], lit[2], 1.0];
    }
    if size >= 40 {
        let hit = if size >= 64 {
            label_hi_hit(u, v, label, 0.5, 0.24)
        } else {
            let h = 0.26;
            let w = h * 5.0 / 7.0;
            let gap = h * 0.12;
            let n = label.chars().count() as f32;
            let total = n * w + (n - 1.0).max(0.0) * gap;
            text_hit_at(u, v, label, 0.5 - total / 2.0, 0.5 - h / 2.0, h)
        };
        if hit {
            return [1.0, 1.0, 1.0, 1.0];
        }
    }
    [c[0], c[1], c[2], 1.0]
}

fn tile_pixels(size: u32, color: u32, label: &'static str) -> Vec<u8> {
    let col = rgb(color);
    render(size, |u, v| sample_tile(u, v, col, label, size))
}

// ---------------------------------------------------------------------------
// 应用图标：蓝色渐变小方 + 白色归档箱（与运行时的窗口图标同一套造型）
// ---------------------------------------------------------------------------

fn sample_app(u: f32, v: f32) -> Rgba {
    if !in_rrect(u, v, 0.02, 0.98, 0.02, 0.98, 0.23) {
        return NONE;
    }
    let t = ((u * 0.35 + v * 0.65) - 0.02) / 0.96;
    let c = mix(rgb(0x0F6CBD), rgb(0x3F8FD8), t);
    // 归档箱（白色）
    let white = [1.0, 1.0, 1.0, 1.0];
    // 盖
    if (0.22..0.78).contains(&u) && (0.26..0.355).contains(&v) {
        return white;
    }
    // 箱体边框
    let th = 0.042;
    let body = (0.25..0.75).contains(&u) && (0.40..0.775).contains(&v);
    if body {
        let edge = u < 0.25 + th || u > 0.75 - th || v < 0.40 + th || v > 0.775 - th;
        if edge {
            return white;
        }
    }
    // 提手
    if (0.43..0.57).contains(&u) && (0.545..0.585).contains(&v) {
        return white;
    }
    [c[0], c[1], c[2], 1.0]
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

/// 把一张裸 RGBA 写成 PNG 文件。视觉回归截图用（窗口截图拿到的是裸像素）。
pub fn write_png(path: &std::path::Path, w: u32, h: u32, rgba: &[u8]) -> std::io::Result<()> {
    std::fs::write(path, png_encode(w, h, rgba))
}

fn crc32(data: &[u8]) -> u32 {    let mut hasher = crc32fast::Hasher::new();
    hasher.update(data);
    hasher.finalize()
}

// ---------------------------------------------------------------------------
// ICO 编码（≤64 用 BMP/DIB，128 与 256 用 PNG 载荷）
// ---------------------------------------------------------------------------

fn bmp_entry(size: u32, rgba: &[u8]) -> Vec<u8> {
    let mask_row = ((size + 31) / 32 * 4) as usize;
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
];

fn file_pixels(size: u32, color: u32, label: &'static str) -> Vec<u8> {
    let col = rgb(color);
    render(size, |u, v| sample_file(u, v, col, label, size))
}

fn app_pixels(size: u32) -> Vec<u8> {
    render(size, sample_app)
}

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
    fn text(&mut self, s: &str, x0: i32, y0: i32, scale: i32, color: [f32; 4]) {
        let mut cursor = x0;
        for ch in s.chars() {
            for gy in 0..7 {
                for gx in 0..5 {
                    if glyph_bit(ch, gx as f32, gy as f32) {
                        for dy in 0..scale {
                            for dx in 0..scale {
                                self.blend(cursor + gx * scale + dx, y0 + gy * scale + dy, color);
                            }
                        }
                    }
                }
            }
            cursor += 6 * scale;
        }
    }
}

fn build_preview(tile: bool) -> (u32, u32, Vec<u8>) {
    let px = |s: u32, color: u32, label: &'static str| {
        if tile {
            tile_pixels(s, color, label)
        } else {
            file_pixels(s, color, label)
        }
    };
    let cols = FORMATS.len() as u32;
    let cell = 120u32;
    let pad = 20u32;
    let light_h = pad + 76 + 24 + 3 * cell;
    let dark_h = 140u32;
    let w = pad * 2 + cell * cols;
    let h = light_h + dark_h + pad;

    let mut cv = Canvas::new(w, h, [0xF3, 0xF4, 0xF6, 255]);
    // 深色条
    for y in light_h..(light_h + dark_h) {
        for x in 0..w {
            let i = ((y * w + x) * 4) as usize;
            cv.px[i..i + 4].copy_from_slice(&[0x20, 0x20, 0x20, 255]);
        }
    }

    let sizes = [64u32, 32, 16];
    for (ci, (_, color, label)) in FORMATS.iter().enumerate() {
        let cx = pad + ci as u32 * cell;
        // 顶部：128 大图
        let big = px(128, *color, label);
        cv.blit(&big, 128, cx as i32 + 0, pad as i32 + 0);
        cv.text(label, cx as i32 + 4, pad as i32 + 134, 1, [0.28, 0.30, 0.34, 1.0]);
        for (ri, s) in sizes.iter().enumerate() {
            let img = px(*s, *color, label);
            let yy = pad + 160 + ri as u32 * cell + (64 - s) / 2;
            cv.blit(&img, *s, cx as i32 + 20, yy as i32);
        }
        // 深色条里放 48 与 24
        let img48 = px(48, *color, label);
        cv.blit(&img48, 48, cx as i32 + 10, light_h as i32 + 20);
        let img24 = px(24, *color, label);
        cv.blit(&img24, 24, cx as i32 + 70, light_h as i32 + 32);
    }
    // 应用图标单独一列位置不够，画在右上角留白处
    let app = app_pixels(64);
    cv.blit(&app, 64, (w - pad - 64) as i32, 6);
    (w, h, cv.px)
}

// ---------------------------------------------------------------------------
// 供文件关联使用：把全套 ICO 落到指定目录
// ---------------------------------------------------------------------------

/// 写出各格式的 ICO 与程序图标。文件关联的 `DefaultIcon` 必须指向一个**真实
/// 存在**的文件，所以注册前先把它们落地，而不是只依赖 exe 内嵌资源。
pub fn write_icons(dir: &Path) -> anyhow::Result<()> {
    fs::create_dir_all(dir)?;
    let sizes = [16u32, 24, 32, 48, 64, 128, 256];
    for (name, color, label) in FORMATS {
        let ico = make_ico(&|s| file_pixels(s, *color, label), &sizes);
        fs::write(dir.join(format!("{name}.ico")), ico)?;
    }
    let app = make_ico(&|s| logo_pixels(s), &sizes);
    fs::write(dir.join("miocompression.ico"), app)?;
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
    fs::create_dir_all(&icons_dir)?;
    let sizes = [16u32, 24, 32, 48, 64, 128, 256];

    // 程序自身图标（角色图，各尺寸由 128 基准重采样）
    let app = make_ico(&|s| logo_pixels(s), &sizes);
    fs::write(icons_dir.join("miocompression.ico"), &app)?;
    // 稀疏包清单要求的方形 Logo
    fs::write(out.join("logo.png"), logo_png(256)?)?;

    // 各格式的纸型文件图标（含 .csa：同一套纸型语言，只换主色与标签）
    for (name, color, label) in FORMATS {
        let ico = make_ico(&|s| file_pixels(s, *color, label), &sizes);
        fs::write(icons_dir.join(format!("{name}.ico")), &ico)?;
    }

    let (w, h, px) = build_preview(false);
    fs::write(out.join("preview.png"), png_encode(w, h, &px))?;
    let (w2, h2, px2) = build_preview(true);
    fs::write(out.join("preview_b.png"), png_encode(w2, h2, &px2))?;
    println!("图标已输出到 {}", out.display());
    println!("  icons/*.ico  ({} 个格式, 16/24/32/48/64/128/256)", FORMATS.len());
    println!("  logo.png     稀疏包方形 Logo (256)");
    println!("  preview.png  方案 A 预览（纸型）{}×{}", w, h);
    println!("  preview_b.png 方案 B 预览（色卡）{}×{}", w2, h2);
    Ok(())
}
