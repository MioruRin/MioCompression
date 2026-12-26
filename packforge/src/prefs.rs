//! 界面偏好与工作状态：主题、侧栏、上次用的格式/算法/参数、输出目录。
//!
//! 位置 `%APPDATA%\MioCompression\ui.cfg`，纯文本 `key=value`——不用 JSON 是为了
//! 出问题时能用记事本一眼看出哪一行写坏了。
//! 读失败、写失败都不该影响主流程：偏好丢了最多是恢复默认外观。

use crate::engine::conflicts::{ConflictAct, Route};
use std::fs;
use std::path::PathBuf;

/// 配置格式版本。旧文件没有这一行，按 1 处理；更高版本直接回默认值。
pub const SCHEMA_VERSION: u32 = 1;

#[derive(Clone, PartialEq)]
pub struct Prefs {
    pub route: Route,
    pub conflict: Option<ConflictAct>,
    pub encrypt: bool,
    pub advanced: bool,
    pub last_options: std::collections::BTreeMap<String, String>,
    pub dark: bool,
    pub colors: crate::theme::Colors,
    /// 浅色/深色跟随系统（`dark` 仍然记住上次手动选的，关掉开关就回到它）
    pub follow_dark: bool,
    pub animations: bool,
    pub graphics: mioui::render::Options,
    pub frame_limit: u16,
    pub window_material: crate::material::WindowMaterial,
    pub file_icons: crate::icons::Family,
    /// 左侧导航是否收起成窄图标栏
    pub nav_collapsed: bool,
    /// 主窗口右栏宽度（逻辑像素），0 跟随窗口。
    pub options_width: u16,
    /// 任务完成后自动打开输出目录
    pub open_after: bool,
    /// 启动时检查更新。关掉之后除「检查更新」按钮外不再有任何联网行为
    pub update_check: bool,

    // ---- 工作状态：下次启动沿用上次的设置 ----
    /// 输出格式：csa / zip / 7z / tar / raw
    pub format: String,
    /// 压缩算法：zstd / lz4 / snappy / brotli / deflate / bzip2 / xz / store
    pub algo: String,
    /// 压缩等级；-1 表示沿用算法的默认等级
    pub level: i32,
    /// .csa 分块大小（MB）
    pub block_mb: u32,
    /// 自解压图标文件，空值使用程序图标
    pub sfx_icon: String,
    pub sfx_title: String,
    pub sfx_desktop: bool,
    pub codec: u32,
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
            route: Route::Direct,
            conflict: None,
            encrypt: false,
            advanced: false,
            last_options: Default::default(),
            dark: false,
            colors: Default::default(),
            follow_dark: false,
            animations: true,
            graphics: Default::default(),
            frame_limit: 0,
            window_material: Default::default(),
            file_icons: Default::default(),
            nav_collapsed: false,
            options_width: 0,
            open_after: true,
            update_check: true,
            format: "zip".into(),
            algo: "zstd".into(),
            level: 5,
            block_mb: 4,
            sfx_icon: String::new(),
            sfx_title: String::new(),
            sfx_desktop: false,
            codec: 0,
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
            pv_panel: false,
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
                "route" => {
                    me.route = match v {
                        "auto" => Route::Smart,
                        "source_auto" => Route::SourceSmart,
                        "source_folders" => Route::SourceFolders,
                        "folders" => Route::Folders,
                        "sources" => Route::Sources,
                        _ => Route::Direct,
                    }
                }
                "conflict" => {
                    me.conflict = match v {
                        "skip" => Some(ConflictAct::Skip),
                        "overwrite" => Some(ConflictAct::Overwrite),
                        _ => None,
                    }
                }
                "encrypt" => me.encrypt = on,
                "advanced" => me.advanced = on,
                "last_exe" | "last_zip" | "last_7z" | "last_tar" | "last_raw" | "last_csa" => {
                    me.last_options.insert(k[5..].to_owned(), v.to_owned());
                }
                "dark" => me.dark = on,
                "windows_accent" => me.colors.system_accent = on,
                "custom_colors" => me.colors.enabled = on,
                _ if k.starts_with("colors_") => me.colors.load(&k[7..], v),
                "follow_dark" => me.follow_dark = on,
                "animations" => me.animations = on,
                "render_mode" => {
                    me.graphics.mode = match v {
                        "hardware" => mioui::render::Acceleration::Hardware,
                        "warp" => mioui::render::Acceleration::Software,
                        _ => mioui::render::Acceleration::Auto,
                    }
                }
                "gpu_adapter" => me.graphics.adapter = v.parse().ok(),
                "frame_limit" => {
                    me.frame_limit = v
                        .parse()
                        .ok()
                        .filter(|n| matches!(n, 30 | 60 | 90 | 120 | 144 | 165 | 240))
                        .unwrap_or(0)
                }
                "window_material" => me.window_material = crate::material::WindowMaterial::parse(v),
                "file_icons" => me.file_icons = crate::icons::Family::parse(v),
                // 只存 6 位；大小写、# 前缀、非法值都在这里洗掉
                "nav_collapsed" => me.nav_collapsed = on,
                "options_width" => me.options_width = v.parse().unwrap_or_default(),
                "open_after" => me.open_after = on,
                "update_check" => me.update_check = on,
                "format" => me.format = v.to_ascii_lowercase(),

                "algo" => me.algo = v.to_ascii_lowercase(),
                // 数字解析失败就保持默认，不让一行坏数据毁掉全部偏好
                "level" => me.level = v.parse().unwrap_or(-1),
                "block_mb" => me.block_mb = v.parse().unwrap_or(4),
                "sfx_icon" => me.sfx_icon = v.to_owned(),
                "sfx_title" => {
                    me.sfx_title = v.chars().filter(|c| !c.is_control()).take(60).collect()
                }
                "sfx_desktop" => me.sfx_desktop = v == "1",
                "codec" => me.codec = v.parse().unwrap_or(0),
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
                "pv_panel_manual" => me.pv_panel = on,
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

    // 右键快捷窗口与主窗口共享配置，只合并本窗口实际修改过的项目。
    fn merge_into(&self, old: &Self, mut disk: Self) -> Self {
        macro_rules! changed {
            ($($key:ident),*) => {
                $(if self.$key != old.$key {
                    disk.$key.clone_from(&self.$key);
                })*
            }
        }
        changed!(
            dark,
            colors,
            follow_dark,
            animations,
            graphics,
            frame_limit,
            window_material,
            file_icons,
            nav_collapsed,
            options_width,
            open_after,
            update_check,
            route,
            conflict,
            advanced,
            save_pw,
            apply_backup,
            task_geom,
            pv_side,
            pv_panel,
            pv_view,
            pv_geom,
            main_geom
        );
        if self.same_dir != old.same_dir || self.out_dir != old.out_dir {
            disk.same_dir = self.same_dir;
            disk.out_dir.clone_from(&self.out_dir);
        }
        // 当前格式和对应的参数必须一起更新，否则可能把 7z 分卷值写给 ZIP。
        macro_rules! group {
            ($($key:ident),*) => {
                if $(self.$key != old.$key)||* {
                    $(disk.$key.clone_from(&self.$key);)*
                }
            }
        }
        group!(
            format,
            algo,
            level,
            block_mb,
            sfx_icon,
            sfx_title,
            sfx_desktop,
            codec,
            vol_mb,
            head_encrypt,
            encrypt,
            solid,
            dict_mb,
            threads,
            verify
        );
        for (now, before, target) in [(
            &self.last_options,
            &old.last_options,
            &mut disk.last_options,
        )] {
            for (key, value) in now {
                if before.get(key) != Some(value) {
                    target.insert(key.clone(), value.clone());
                }
            }
        }
        disk
    }

    pub fn save_changes(&self, old: &Self) -> std::io::Result<()> {
        if self == old {
            return Ok(());
        }
        let Some(p) = Self::path() else { return Ok(()) };
        let lock = fs::OpenOptions::new()
            .create(true)
            .truncate(false)
            .write(true)
            .open(p.with_extension("lock"))?;
        lock.lock()?;
        let merged = match fs::read_to_string(&p) {
            Ok(text) => self.merge_into(old, Self::parse_text(&text)),
            Err(e) if e.kind() == std::io::ErrorKind::NotFound => self.clone(),
            Err(e) => return Err(e),
        };
        let tmp = p.with_extension("tmp");
        fs::write(&tmp, merged.encode())?;
        fs::rename(tmp, p)
    }

    fn encode(&self) -> String {
        let text = format!(
            "# MioCompression 界面偏好与工作状态\n\
             # 删掉本文件即恢复默认\n\
             schema_version={}\n\
             dark={}\n\
             animations={}\nrender_mode={}\ngpu_adapter={}\nframe_limit={}\nfollow_dark={}\nwindow_material={}\nfile_icons={}\n\
             nav_collapsed={}\n\
             options_width={}\n\
             open_after={}\n\
             update_check={}\n\
             format={}\n\
             algo={}\n\
             level={}\n\
             block_mb={}\n\
             sfx_icon={}\nsfx_title={}\nsfx_desktop={}\ncodec={}\nvol_mb={}\n\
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
             pv_panel_manual={}\n\
             pv_view={}\n\
             pv_geom={}\n\
             main_geom={}\n",
            SCHEMA_VERSION,
            self.dark as u8,
            self.animations as u8,
            match self.graphics.mode {
                mioui::render::Acceleration::Auto=>"auto",
                mioui::render::Acceleration::Hardware=>"hardware",
                mioui::render::Acceleration::Software=>"warp",
            },
            self.graphics.adapter.map(|id| id.to_string()).unwrap_or_default(),
            self.frame_limit,
            self.follow_dark as u8,
            self.window_material.key(),
            self.file_icons.key(),
            self.nav_collapsed as u8,
            self.options_width,
            self.open_after as u8,
            self.update_check as u8,
            self.format,
            self.algo,
            self.level,
            self.block_mb,
            self.sfx_icon,
            self.sfx_title,
            self.sfx_desktop as u8,
            self.codec,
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
        let mut text = text;
        text.push_str(&format!(
            "windows_accent={}\ncustom_colors={}\n",
            u8::from(self.colors.system_accent),
            u8::from(self.colors.enabled)
        ));
        for (k, colors) in &self.colors.overrides {
            text.push_str(&format!(
                "colors_{k}={}\n",
                colors.map(crate::theme::hex).join(",")
            ));
        }

        let route = match self.route {
            Route::SourceFolders => "source_folders",
            Route::Direct => "direct",
            Route::Smart => "auto",
            Route::SourceSmart => "source_auto",
            Route::Sources => "sources",
            Route::Folders => "folders",
        };
        let conflict = match self.conflict {
            Some(ConflictAct::Skip) => "skip",
            Some(ConflictAct::Overwrite) => "overwrite",
            _ => "ask",
        };
        text.push_str(&format!(
            "route={route}\nconflict={conflict}\nencrypt={}\nadvanced={}\n",
            self.encrypt as u8, self.advanced as u8
        ));
        for (key, value) in &self.last_options {
            text.push_str(&format!("last_{key}={value}\n"));
        }
        text
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn archive_icons_persist_across_theme_changes() {
        let base = Prefs::parse_text("file_icons=unknown\n");
        assert_eq!(base.file_icons, crate::icons::Family::Box);
        for family in crate::icons::Family::ALL {
            let mut changed = base.clone();
            changed.file_icons = family;
            let disk = Prefs::parse_text(&changed.encode());
            let mut other = base.clone();
            other.dark = !base.dark;
            assert_eq!(other.merge_into(&base, disk).file_icons, family);
        }
    }
    #[test]
    fn settings_survive_separate_processes() {
        // 仅对子进程重定向 APPDATA，避免污染用户配置或并行测试。
        match std::env::var("MIO_PREFS_TEST_PHASE").as_deref() {
            Ok("write") => {
                let old = Prefs::load();
                let mut next = old.clone();
                next.route = Route::Folders;
                next.file_icons = crate::icons::Family::Parcel;
                next.save_changes(&old).unwrap();
                next.advanced = true;
                next.save_changes(&Prefs::load()).unwrap();
            }
            Ok("read") => {
                let p = Prefs::load();
                assert_eq!(p.route, Route::Folders);
                assert_eq!(p.file_icons, crate::icons::Family::Parcel);
                assert!(p.advanced);
            }
            _ => {
                let dir = std::env::temp_dir().join(format!("mio-prefs-{}", std::process::id()));
                fs::create_dir(&dir).unwrap();
                for phase in ["write", "read"] {
                    let status = std::process::Command::new(std::env::current_exe().unwrap())
                        .args([
                            "--exact",
                            "prefs::tests::settings_survive_separate_processes",
                        ])
                        .env("APPDATA", &dir)
                        .env("MIO_PREFS_TEST_PHASE", phase)
                        .status()
                        .unwrap();
                    assert!(status.success());
                }
                assert!(dir.join("MioCompression/ui.cfg").is_file());
                fs::remove_dir_all(dir).unwrap();
            }
        }
    }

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
        let p = Prefs::parse_text("accent=00FF00\nfollow_accent=1\npalette=pink\nfollow_dark=1\n");
        assert!(p.follow_dark);
        assert!(!p.colors.system_accent);
        assert_eq!(
            p.colors.resolve(false, "global").mark,
            crate::theme::pal(false).mark
        );
        let prefs = Prefs::parse_text("windows_accent=1\nfollow_dark=0\n");
        let restored = Prefs::parse_text(&prefs.encode());
        assert!(restored.colors.system_accent && !restored.follow_dark);
    }

    #[test]
    fn palette_overrides_follow_page_and_mode() {
        use crate::theme::hex;
        let src="palette=mint\ncustom_colors=1\ncolors_light_global=FAF9F6,F2F1ED,B3E7D9,398C79\ncolors_light_compress=EFEFEE,FFFFFF,123456,654321\ncolors_dark_extract=not-a-color\n";
        let prefs = Prefs::parse_text(src);
        let c = Prefs::parse_text(&prefs.encode()).colors;
        assert!(!prefs.encode().contains("palette="));
        assert_eq!(c.overrides.len(), 2);
        assert_eq!(hex(c.resolve(false, "compress").primary), "123456");
        assert_eq!(hex(c.resolve(false, "archive").primary), "B3E7D9");
        assert_eq!(
            c.resolve(true, "compress").primary,
            crate::theme::pal(true).primary
        );
        assert_eq!(
            c.resolve(false, "compress").err,
            crate::theme::pal(false).err
        );
    }

    #[test]
    fn exe_settings_restore() {
        let p = Prefs::parse_text(
            "format=exe\nlast_exe=4,5,8,4,1,0,1,16,2\nsfx_title=资料\nsfx_desktop=1\ncodec=2\n",
        );
        assert_eq!(p.format, "exe");
        assert_eq!(p.sfx_title, "资料");
        assert!(p.sfx_desktop);
        assert_eq!(p.codec, 2);
        assert_eq!(p.last_options["exe"], "4,5,8,4,1,0,1,16,2");
    }
    #[test]
    fn legacy_profiles_are_ignored() {
        let p = Prefs::parse_text(
            "preset_zip=4,5,8,4,1,0,1,16\npreset_raw=3,3,8,4,1,0,1,16\nsave_pw=0",
        );
        assert_eq!(p.format, "zip");
        assert!(!p.save_pw && !p.dark);
    }

    #[test]
    fn renderer_prefs_compatible_and_merge() {
        use mioui::render::{Acceleration, Options};
        let old = Prefs::parse_text("render_mode=x\ngpu_adapter=oops\nframe_limit=5000");
        assert_eq!(old.graphics, Options::default());
        assert_eq!(old.frame_limit, 0);
        for mode in [
            Acceleration::Hardware,
            Acceleration::Software,
            Acceleration::Auto,
        ] {
            let mut graphics = old.clone();
            graphics.graphics = Options {
                mode,
                adapter: Some(u64::MAX),
            };
            let mut limit = old.clone();
            limit.frame_limit = 120;
            let disk = graphics.merge_into(&old, limit);
            let saved = Prefs::parse_text(&disk.encode());
            assert_eq!(saved.graphics, graphics.graphics);
            assert_eq!(saved.frame_limit, 120);
        }
    }
    #[test]
    fn backdrop_round_trip_and_concurrent_merge() {
        use crate::material::WindowMaterial;
        let old = Prefs::default();
        assert_eq!(
            Prefs::parse_text("window_material=unsupported").window_material,
            WindowMaterial::Solid
        );
        for m in WindowMaterial::ALL {
            let mut current = old.clone();
            current.window_material = m;
            assert_eq!(Prefs::parse_text(&current.encode()).window_material, m);
            let mut other = old.clone();
            other.dark = !old.dark;
            assert_eq!(other.merge_into(&old, current.clone()).window_material, m);
            assert_eq!(current.merge_into(&old, other).window_material, m);
        }
    }

    #[test]
    fn stale_window_preserves_other_windows_settings() {
        let old = Prefs::default();
        let mut disk = old.clone();
        disk.route = Route::Folders;
        disk.conflict = Some(ConflictAct::Skip);
        disk.format = "7z".into();
        disk.vol_mb = 8000;
        let mut window = old.clone();
        window.dark = true;
        let merged = window.merge_into(&old, disk.clone());
        disk.dark = true;
        assert!(merged == disk);
    }

    #[test]
    fn workspace_options_round_trip() {
        for route in [
            Route::Smart,
            Route::SourceSmart,
            Route::SourceFolders,
            Route::Direct,
            Route::Folders,
            Route::Sources,
        ] {
            for conflict in [None, Some(ConflictAct::Skip), Some(ConflictAct::Overwrite)] {
                let mut p = Prefs {
                    route,
                    conflict,
                    options_width: 432,
                    encrypt: true,
                    advanced: true,
                    ..Prefs::default()
                };
                p.last_options
                    .insert("zip".into(), "4,3,4,4,1,200,1,16".into());
                assert!(Prefs::parse_text(&p.encode()) == p);
            }
        }
        assert_eq!(Prefs::parse_text("route=smart").route, Route::Direct);
        let p = Prefs::parse_text("route=unknown\nconflict=invalid");
        assert_eq!((p.route, p.conflict), (Route::Direct, None));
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
