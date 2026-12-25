//! 图标及字形映射。
use super::*;

/// 图标字形表。不是每个字形都时刻有人用（比如 ChevronDown 留给将来的下拉），
/// 但它们是同一套线条规格，拆掉反而难维护。
#[allow(dead_code)]
#[derive(Copy, Clone, PartialEq, Eq)]
pub enum Ic {
    Plus,
    Folder,
    FilePlus,
    /// 普通文件（选择器列表用）
    File,
    Trash,
    Pencil,
    Play,
    Stop,
    Archive,
    Extract,
    Cpu,
    Info,
    Sun,
    Moon,
    Close,
    Check,
    Bolt,
    ChevronDown,
    Gear,
    Warn,
    Layers,
    Key,
    Menu,
    ChevronLeft,
    ChevronRight,
    /// 窗口控制：最小化 / 最大化 / 还原
    WinMin,
    WinMax,
    WinRestore,
    /// 位置类（选择器侧栏）
    Home,
    Desktop,
    Download,
    Doc,
    Image,
    Video,
    Music,
    Drive,
    /// 文件夹 + 加号
    FolderPlus,
    FolderOutput,
    /// 向上箭头（上一级）
    ArrowUp,
    /// 压缩包（ZIP 等），与「单文件流」区分开
    Zip,
    /// 单文件流（.zst/.gz 这类无目录容器）
    Stream,
    /// 外观 / 主题色
    Palette,
    /// 预览窗口：列表 / 网格视图、左右两侧面板
    List,
    Grid,
    PanelLeft,
    PanelRight,
}

impl Ic {
    /// Lucide 子集里的码位。名称对应关系见 `res/subset_icons.py`：
    /// 换字形只改这张表，不用碰任何调用点。
    pub fn ch(self) -> char {
        match self {
            Ic::Plus => '\u{e13d}',         // plus
            Ic::Folder => '\u{e0d7}',       // folder
            Ic::FilePlus => '\u{e0c9}',     // file-plus
            Ic::File => '\u{e0c0}',         // file
            Ic::Trash => '\u{e18e}',        // trash-2
            Ic::Pencil => '\u{e1f9}',       // pencil
            Ic::Play => '\u{e13c}',         // play
            Ic::Stop => '\u{e167}',         // square
            Ic::Archive => '\u{e041}',      // archive
            Ic::Extract => '\u{e2cd}',      // archive-restore
            Ic::Cpu => '\u{e0a9}',          // cpu
            Ic::Info => '\u{e0f9}',         // info
            Ic::Sun => '\u{e178}',          // sun
            Ic::Moon => '\u{e11e}',         // moon
            Ic::Close => '\u{e1b2}',        // x
            Ic::Check => '\u{e06c}',        // check
            Ic::Bolt => '\u{e1b4}',         // zap
            Ic::ChevronDown => '\u{e06d}',  // chevron-down
            Ic::Gear => '\u{e154}',         // settings
            Ic::Warn => '\u{e193}',         // triangle-alert
            Ic::Layers => '\u{e529}',       // layers
            Ic::Key => '\u{e4a3}',          // key-round
            Ic::Menu => '\u{e115}',         // menu
            Ic::ChevronLeft => '\u{e06e}',  // chevron-left
            Ic::ChevronRight => '\u{e06f}', // chevron-right
            Ic::WinMin => '\u{e11c}',       // minus
            Ic::WinMax => '\u{e167}',       // square
            Ic::WinRestore => '\u{e09e}',   // copy
            Ic::Home => '\u{e0f5}',         // house
            Ic::Desktop => '\u{e11d}',      // monitor
            Ic::Download => '\u{e0b2}',     // download
            Ic::Doc => '\u{e0cc}',          // file-text
            Ic::Image => '\u{e0f6}',        // image
            Ic::Video => '\u{e321}',        // file-video
            Ic::Music => '\u{e55e}',        // file-music
            Ic::Drive => '\u{e0ed}',        // hard-drive
            Ic::FolderOutput => '\u{e337}', // folder-output
            Ic::FolderPlus => '\u{e0d9}',   // folder-plus
            Ic::ArrowUp => '\u{e04a}',      // arrow-up
            Ic::Zip => '\u{e30d}',          // file-archive
            Ic::Stream => '\u{e0cf}',       // files
            Ic::Palette => '\u{e1dd}',      // palette
            Ic::List => '\u{e106}',         // list
            Ic::Grid => '\u{e0ff}',         // layout-grid
            Ic::PanelLeft => '\u{e12a}',    // panel-left
            Ic::PanelRight => '\u{e431}',   // panel-right
        }
    }
}

/// 在给定尺寸内居中绘制图标（字形，不是几何）。
///
/// `sw` / `bg` 是自绘时代的参数（线宽、挖空底色），字体字形没有这两个概念；
/// 签名保留是为了不动 100 多处调用点。
pub fn icon(
    p: &egui::Painter,
    center: Pos2,
    size: f32,
    ic: Ic,
    color: Color32,
    sw: f32,
    bg: Color32,
) {
    let _ = (sw, bg);
    // Lucide 字形在 24 网格里四周留了约 2.5 的空隙，视觉边长约字号的 0.85；
    // 0.92 让 size 回到「看上去这么大」的语义——和 Remix 时代 1.15×0.68 的观感对齐。
    // 字形自然压在基线上（descent 为 0），垂直方向交给字体 tweak，不再额外下移。
    p.text(
        center,
        Align2::CENTER_CENTER,
        ic.ch(),
        theme::icon(size * 0.92),
        color,
    );
}
