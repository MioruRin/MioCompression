//! 界面偏好与工作状态：主题、侧栏、上次用的格式/算法/参数、输出目录。
//!
//! 位置 `%APPDATA%\MioCompression\ui.cfg`，纯文本 `key=value`——不用 JSON 是为了
//! 出问题时能用记事本一眼看出哪一行写坏了。
//! 读失败、写失败都不该影响主流程：偏好丢了最多是恢复默认外观。

use std::fs;
use std::path::PathBuf;

/// 配置格式版本。旧文件没有这一行，按 1 处理；更高版本直接回默认值。
pub const SCHEMA_VERSION: u32 = 1;

#[derive(Clone, PartialEq)]
pub struct Prefs {
    pub dark: bool,
    pub pink: bool,
    /// 浅色/深色跟随系统（`dark` 仍然记住上次手动选的，关掉开关就回到它）
    pub follow_dark: bool,
    /// 左侧导航是否收起成窄图标栏
    pub nav_collapsed: bool,
    /// 任务完成后自动打开输出目录
    pub open_after: bool,
    /// 启动时检查更新。关掉之后除「检查更新」按钮外不再有任何联网行为
    pub update_check: bool,

    // ---- 工作状态：下次启动沿用上次的设置 ----
    /// 输出格式：csa / zip / 7z / tar / raw
    pub format: String,
    pub profiles: std::collections::BTreeMap<String,String>,
    /// 压缩算法：zstd / lz4 / snappy / brotli / deflate / bzip2 / xz / store
    pub algo: String,
    /// 压缩等级；-1 表示沿用算法的默认等级
    pub level: i32,
    /// .csa 分块大小（MB）
    pub block_mb: u32,
    /// 7z / ZIP 分卷大小（MB）；0 = 不分卷
    pub vol_mb: u32,
    /// 7z 头加密（-hp）：文件名也加密
    pub head_encrypt: bool,
    /// 7z 固实（-ms）：多文件共享字典
    pub solid: bool,
    /// 7z 字典大小（MB，-md）
    pub dict_mb: u32,
    /// 并行线程；0 表示按物理核自动
    pub threads: usize,
    /// `.csa` 写入 BLAKE3 校验；其它格式不读
    pub verify: bool,
    /// 输出到源文件所在目录
    pub same_dir: bool,
    /// 自定义输出目录（空 = 默认桌面）
    pub out_dir: String,
    /// 解压成功后把密码存入常用库
    pub save_pw: bool,
    /// 预览窗「应用改动」写入归档前，先复制一份 `.bak`
    pub apply_backup: bool,
    /// 任务窗口上次关闭时的 (x, y, 宽, 高)，下次在同一个地方弹出来
    pub task_geom: Option<[i32; 4]>,

    // ---- 预览窗口：下次打开保持上次的样子 ----
    /// 左侧目录栏是否展开
    pub pv_side: bool,
    /// 右侧预览栏是否展开
    pub pv_panel: bool,
    /// 列表 / 网格视图（`list` / `grid`）
    pub pv_view: String,
    /// 预览窗口上次关闭时的 (x, y, 宽, 高)
    pub pv_geom: Option<[i32; 4]>,
    /// 主窗口上次关闭时的 (x, y, 宽, 高)
    pub main_geom: Option<[i32; 4]>,
}

impl Default for Prefs {
    fn default() -> Self {
        Self {
            dark: false,
            pink: false,
            follow_dark: false,
            nav_collapsed: false,
            open_after: true,
            update_check: true,
            format: "zip".into(),
            profiles: Default::default(),
            algo: "zstd".into(),
            level: 5,
            block_mb: 4,
            vol_mb: 0,
            head_encrypt: false,
            solid: true,
            dict_mb: 16,
            threads: 0,
            verify: true,
            same_dir: true,
            out_dir: String::new(),
            save_pw: false,
            apply_backup: true,
            task_geom: None,
            pv_side: true,
            pv_panel: true,
            pv_view: "list".into(),
            pv_geom: None,
            main_geom: None,
        }
    }
}

impl Prefs {
    fn path() -> Option<PathBuf> {
        let appdata = std::env::var("APPDATA").ok()?;
        let dir = PathBuf::from(appdata).join("MioCompression");
        let _ = fs::create_dir_all(&dir);
        Some(dir.join("ui.cfg"))
    }

    pub fn load() -> Self {
        let Some(p) = Self::path() else {
            return Self::default();
        };
        if !p.exists() {
            if let Ok(old) = std::env::var("APPDATA") {
                let old = PathBuf::from(old).join("PackForge").join("ui.cfg");
                if old.exists() {
                    let _ = fs::copy(old, &p);
                }
            }
        }
        match fs::read_to_string(p) {
            Ok(text) => Self::parse_text(&text),
            Err(_) => Self::default(),
        }
    }

    /// 纯文本解析，单独抽出来便于测试旧版本与未来版本的行为。
    pub fn parse_text(text: &str) -> Self {
        let mut me = Self::default();
        for line in text.lines() {
            let line = line.trim();
            if line.is_empty() || line.starts_with('#') {
                continue;
            }
            let Some((k, v)) = line.split_once('=') else {
                continue;
            };
            let (k, v) = (k.trim(), v.trim());
            let on = matches!(v, "1" | "true" | "on");
            match k {
                // 未来版本可能改了键的含义，看不懂就整体回默认，别猜
                "schema_version" => {
                    if v.parse::<u32>().unwrap_or(SCHEMA_VERSION) > SCHEMA_VERSION {
                        return Self::default();
                    }
                }
                "dark" => me.dark = on,
                "palette" => me.pink = v=="pink",
                "follow_dark" => me.follow_dark = on,
                // 只存 6 位；大小写、# 前缀、非法值都在这里洗掉
                "nav_collapsed" => me.nav_collapsed = on,
                "open_after" => me.open_after = on,
                "update_check" => me.update_check = on,
                "format" => me.format = v.to_ascii_lowercase(),
                "preset_zip"|"preset_7z"|"preset_tar"|"preset_raw"|"preset_csa" => {me.profiles.insert(k[7..].to_owned(),v.to_owned());},
                "algo" => me.algo = v.to_ascii_lowercase(),
                // 数字解析失败就保持默认，不让一行坏数据毁掉全部偏好
                "level" => me.level = v.parse().unwrap_or(-1),
                "block_mb" => me.block_mb = v.parse().unwrap_or(4),
                "vol_mb" => me.vol_mb = v.parse().unwrap_or(0),
                "head_encrypt" => me.head_encrypt = v.trim() == "1",
                "solid" => me.solid = v.trim() != "0",
                "dict_mb" => me.dict_mb = v.parse().unwrap_or(16).clamp(1, 1536),
                "threads" => me.threads = v.parse().unwrap_or(0),
                "verify" => me.verify = on,
                "same_dir" => me.same_dir = on,
                "out_dir" => me.out_dir = v.to_string(),
                "save_pw" => me.save_pw = on,
                "apply_backup" => me.apply_backup = v.trim() != "0",
                "task_geom" => {
                    let v: Vec<i32> = v.split(',').filter_map(|s| s.trim().parse().ok()).collect();
                    if v.len() == 4 {
                        me.task_geom = Some([v[0], v[1], v[2], v[3]]);
                    }
                }
                "pv_side" => me.pv_side = on,
                "pv_panel" => me.pv_panel = on,
                "pv_view" => {
                    let t = v.to_ascii_lowercase();
                    me.pv_view = if t == "list" { t } else { "grid".into() };
                }
                "pv_geom" => {
                    let v: Vec<i32> = v.split(',').filter_map(|s| s.trim().parse().ok()).collect();
                    if v.len() == 4 {
                        me.pv_geom = Some([v[0], v[1], v[2], v[3]]);
                    }
                }
                "main_geom" => {
                    let v: Vec<i32> = v.split(',').filter_map(|s| s.trim().parse().ok()).collect();
                    if v.len() == 4 {
                        me.main_geom = Some([v[0], v[1], v[2], v[3]]);
                    }
                }
                _ => {}
            }
        }
        me
    }

    pub fn save(&self) {
        let Some(p) = Self::path() else { return };
        let text = format!(
            "# MioCompression 界面偏好与工作状态\n\
             # 删掉本文件即恢复默认\n\
             schema_version={}\n\
             dark={}\n\
             follow_dark={}\n\
             nav_collapsed={}\n\
             open_after={}\n\
             update_check={}\n\
             format={}\n\
             algo={}\n\
             level={}\n\
             block_mb={}\n\
             vol_mb={}\n\
             head_encrypt={}\n\
             solid={}\n\
             dict_mb={}\n\
             threads={}\n\
             verify={}\n\
             same_dir={}\n\
             out_dir={}\n\
             save_pw={}\n\
             apply_backup={}\n\
             task_geom={}\n\
             pv_side={}\n\
             pv_panel={}\n\
             pv_view={}\n\
             pv_geom={}\n\
             main_geom={}\n",
            SCHEMA_VERSION,
            self.dark as u8,
            self.follow_dark as u8,
            self.nav_collapsed as u8,
            self.open_after as u8,
            self.update_check as u8,
            self.format,
            self.algo,
            self.level,
            self.block_mb,
            self.vol_mb,
            u8::from(self.head_encrypt),
            u8::from(self.solid),
            self.dict_mb,
            self.threads,
            self.verify as u8,
            self.same_dir as u8,
            self.out_dir,
            self.save_pw as u8,
            u8::from(self.apply_backup),
            self.task_geom
                .map(|g| format!("{},{},{},{}", g[0], g[1], g[2], g[3]))
                .unwrap_or_default(),
            self.pv_side as u8,
            self.pv_panel as u8,
            self.pv_view,
            self.pv_geom
                .map(|g| format!("{},{},{},{}", g[0], g[1], g[2], g[3]))
                .unwrap_or_default(),
            self.main_geom
                .map(|g| format!("{},{},{},{}", g[0], g[1], g[2], g[3]))
                .unwrap_or_default()
        );
        // 先写临时文件再改名：中途崩溃也不会留下半截配置
        let mut text=text;
        text.push_str(if self.pink{"palette=pink\n"}else{"palette=warm\n"});
        for (format,values) in &self.profiles {text.push_str(&format!("\npreset_{format}={values}\n"));}
        let tmp = p.with_extension("tmp");
        if fs::write(&tmp, text).is_ok() {
            let _ = fs::rename(&tmp, &p);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn old_file_without_version_still_loads() {
        let p = Prefs::parse_text("format=7z\nalgo=xz\nlevel=5\nhead_encrypt=1\n");
        assert_eq!(p.format, "7z");
        assert_eq!(p.algo, "xz");
        assert_eq!(p.level, 5);
        assert!(p.head_encrypt);
    }

    #[test]
    fn obsolete_accent_does_not_replace_palette() {
        let p=Prefs::parse_text("accent=00FF00\nfollow_accent=1\npalette=pink\nfollow_dark=1\n");
        assert!(p.pink && p.follow_dark);
        let colors=crate::theme::palette(false,p.pink);
        assert_eq!(colors.accent,egui::Color32::from_rgb(0xB8,0x43,0x60));
    }

    #[test]
    fn defaults_and_format_profiles() {
        let p=Prefs::parse_text("preset_zip=4,5,8,4,1,0,1,16\npreset_raw=3,3,8,4,1,0,1,16\nsave_pw=0");
        assert_eq!(p.format,"zip");
        assert!(!p.save_pw && !p.dark);
        assert_eq!(p.profiles.get("zip").unwrap(),"4,5,8,4,1,0,1,16");
        assert_eq!(p.profiles.len(),2);
    }

    #[test]
    fn version_one_is_accepted() {
        let p = Prefs::parse_text("schema_version=1\nformat=zip\n");
        assert_eq!(p.format, "zip");
    }

    #[test]
    fn future_version_falls_back_to_defaults() {
        let p = Prefs::parse_text("schema_version=99\nformat=zip\n");
        let d = Prefs::default();
        assert_eq!(p.format, d.format);
        assert_eq!(p.algo, d.algo);
        assert!(!p.head_encrypt);
    }
}
