//! Product-level compression policy, independent of the window or tool kit.
use crate::engine::{self, algo::Algo, Format, JobOptions, Mode};
use std::path::PathBuf;
/// 压缩 / 解压参数（会随偏好落盘）
pub struct Opt {
    pub format: Format,
    pub algo: Algo,
    pub level: i32,
    pub block_mb: u32,
    /// 自解压程序图标路径，空值使用默认图标
    pub sfx_icon: String,
    pub sfx_title: String,
    pub sfx_desktop: bool,
    pub codec: u32,
    pub vol_mb: u32,
    /// 7z 头加密（-hp）：文件名也加密，需配合密码
    pub head_encrypt: bool,
    /// 7z 固实（-ms）：多文件共享字典
    pub solid: bool,
    /// 7z 字典大小（MB，-md）
    pub dict_mb: u32,
    pub threads: usize,
    pub verify: bool,
    pub same_dir: bool,
    pub out_dir: String,
    /// 自定义输出文件名（不含目录）。留空 = 按输入推导（文件夹名 / 文件名），
    /// 这只属于本次会话，不进偏好：名字跟着输入走，留存下来只会坑下一个文件
    pub out_name: String,
    /// 任务完成后自动打开输出目录
    pub open_after: bool,
}

pub type Methods = &'static [(u32, &'static str)];
const STORE: u32 = 4;
pub fn methods(f: Format) -> Option<Methods> {
    match f {
        Format::Sfx => Some(&[
            (0, "Deflate"),
            (1, "Zstandard"),
            (2, "LZMA2"),
            (STORE, "仅存储"),
        ]),
        Format::Zip => Some(&[
            (0, "Deflate"),
            (1, "Zstandard"),
            (2, "BZip2"),
            (3, "LZMA"),
            (STORE, "仅存储"),
        ]),
        Format::SevenZ => Some(&[
            (0, "LZMA2"),
            (1, "LZMA"),
            (2, "BZip2"),
            (3, "PPMd"),
            (STORE, "仅存储"),
        ]),
        _ => None,
    }
}
pub struct Limits {
    pub lo: i32,
    pub hi: i32,
    pub level: bool,
    pub workers: bool,
    pub recommended: i32,
    pub threads: usize,
    pub suggested: usize,
}
impl Opt {
    pub fn method_choices(&self) -> Option<Methods> {
        methods(self.format)
    }
    pub fn current_method(&self) -> u32 {
        if self.level == 0 {
            STORE
        } else {
            self.codec
        }
    }
    pub fn choose_method(&mut self, selected: u32) {
        if !self
            .method_choices()
            .is_some_and(|items| items.iter().any(|v| v.0 == selected))
        {
            return;
        }
        if selected == STORE {
            self.level = 0;
        } else {
            self.codec = selected;
            if self.level == 0 {
                self.level = 5;
            }
        }
    }
    pub fn algorithms(&self) -> &'static [Algo] {
        if self.format == Format::Raw {
            &Algo::STREAM
        } else {
            &Algo::ALL
        }
    }
    pub fn solid_and_names(&self) -> bool {
        self.format == Format::SevenZ
            || (self.format == Format::Sfx && self.codec == 2 && self.level > 0)
    }
    pub fn dictionary(&self) -> bool {
        self.level > 0
            && ((self.format == Format::SevenZ && self.codec != 2)
                || (self.format == Format::Sfx && self.codec == 2))
    }
    pub fn edit_sfx_title(&mut self) {
        self.sfx_title.retain(|c| !c.is_control());
    }
}
#[test]
fn codecs_are_format_specific_and_storage_is_unambiguous() {
    for (format, expected) in [(Format::Sfx, 4), (Format::Zip, 5), (Format::SevenZ, 5)] {
        let choices = methods(format).unwrap();
        assert_eq!(choices.len(), expected);
        assert_eq!(choices.iter().filter(|c| c.0 == STORE).count(), 1);
    }
    for f in [Format::Raw, Format::Csa, Format::Tar] {
        assert!(methods(f).is_none());
    }
}
pub fn profile(f: Format, n: usize) -> (Algo, i32) {
    let n = n.min(2);
    match f {
        Format::Sfx | Format::Zip => (Algo::Deflate, [1, 5, 9][n]),
        Format::SevenZ => (Algo::Xz, [1, 5, 9][n]),
        _ => [(Algo::Lz4, 0), (Algo::Zstd, 3), (Algo::Xz, 9)][n],
    }
}
pub fn parameters(o: &Opt) -> String {
    format!(
        "{},{},{},{},{},{},{},{},{}",
        o.algo.id(),
        o.level,
        o.threads,
        o.block_mb,
        o.verify as u8,
        o.vol_mb,
        o.solid as u8,
        o.dict_mb,
        o.codec
    )
}

pub fn apply_parameters(o: &mut Opt, logical: usize, data: &str) -> bool {
    let Ok(values) = data
        .split(',')
        .map(str::parse::<u32>)
        .collect::<Result<Vec<_>, _>>()
    else {
        return false;
    };
    let [id, l, t, b, v, vol, s, d, ..] = values[..] else {
        return false;
    };
    let Some(a) = u8::try_from(id).ok().and_then(Algo::from_id) else {
        return false;
    };
    let f = o.format;
    o.codec = values.get(8).copied().unwrap_or(0);
    o.algo = a;
    o.level = l.min(i32::MAX as u32) as i32;
    o.threads = (t as usize).clamp(1, logical.max(1));
    o.block_mb = b.clamp(1, 16);
    o.verify = v == 1;
    o.vol_mb = vol.min(f.vol_max_mb());
    o.solid = s == 1;
    o.dict_mb = d.clamp(1, 1536);
    o.set_format(f);
    true
}

pub fn parse_volume(text: &str, format: Format) -> Option<u32> {
    let text = text.trim();
    if text.is_empty() {
        return Some(0);
    }
    if !text.bytes().all(|b| b.is_ascii_digit()) {
        return None;
    }
    text.parse::<u32>()
        .ok()
        .filter(|&n| n <= format.vol_max_mb())
}

pub fn compress_stem(inputs: &[PathBuf], single_file: bool) -> String {
    match (inputs.len(), inputs.first()) {
        (0, _) => "归档".to_string(),
        (1, Some(p0)) if single_file => engine::archive::base_stem(p0),
        (_, Some(p0)) => p0
            .file_name()
            .map(|s| s.to_string_lossy().to_string())
            .unwrap_or_else(|| "archive".into()),
        _ => "archive".into(),
    }
}

pub fn fixed_single_thread(f: Format, codec: u32, level: i32) -> bool {
    matches!(f, Format::Sfx | Format::Zip | Format::SevenZ)
        && (level == 0
            || (f == Format::Sfx && codec == 1)
            || (f == Format::Zip && codec != 0)
            || (f == Format::SevenZ && codec == 3))
}

#[test]
fn volume_policy_rejects_negative_overflow_and_unsupported_values() {
    assert_eq!(parse_volume("", Format::Zip), Some(0));
    assert_eq!(parse_volume("17", Format::Zip), Some(17));
    assert_eq!(parse_volume("1.5", Format::Zip), None);
    assert_eq!(parse_volume("4294967296", Format::Zip), None);
    assert_eq!(parse_volume("-1", Format::Zip), None);
}

/// 文件名规整：只取最后一段（有人会把整条路径粘进来）、Windows 非法字符换成 `_`、
/// 去掉首尾的空格与点（资源管理器不允许名字以这些结尾）。
fn clean_file_name(s: &str) -> String {
    let last = s.rsplit(['\\', '/']).next().unwrap_or("");
    let mut out = String::with_capacity(last.len());
    for c in last.chars() {
        out.push(match c {
            '<' | '>' | ':' | '"' | '|' | '?' | '*' => '_',
            c if (c as u32) < 0x20 => '_',
            c => c,
        });
    }
    out.trim_matches(|c: char| c == ' ' || c == '.').to_string()
}

/// 留空时按输入推导的输出名：`{stem}.{ext}`。
///
/// 特例：只选中**一个**文件、且拼出来的名字正好等于它自己的文件名时，退回完整文件名
/// 再拼扩展名——`a.zip` 压成 zip 得到 `a.zip.zip`，否则就是自己覆盖自己。
/// 「压缩包再套一层」全靠这一条（右键「压缩」对归档也开放）。
fn auto_out_name(inputs: &[std::path::PathBuf], stem: &str, ext: &str) -> String {
    let name = format!("{stem}.{ext}");
    if let [p0] = inputs {
        if let Some(in_name) = p0.file_name() {
            let in_name = in_name.to_string_lossy();
            if name.eq_ignore_ascii_case(in_name.as_ref()) {
                return format!("{in_name}.{ext}");
            }
        }
    }
    name
}

pub struct Validation<'a> {
    pub mode: Mode,
    pub empty: bool,
    pub absolute: bool,
    pub invalid_volume: bool,
    pub needs_container: bool,
    pub encrypt: bool,
    pub password: &'a str,
    pub confirm: &'a str,
    pub save: bool,
    pub note: &'a str,
}
impl Opt {
    pub fn validate(&self, input: Validation<'_>) -> Option<&'static str> {
        if input.empty {
            return Some(if input.mode == Mode::Extract {
                "等待添加归档"
            } else {
                "等待添加文件"
            });
        }
        if !input.absolute {
            return Some("请输入完整的输出路径，或浏览选择文件夹");
        }
        if input.mode == Mode::Compress && input.invalid_volume {
            return Some(match self.format {
                Format::Zip => "分卷大小需为 0–4095 MB 的整数",
                _ => "分卷大小需为 0–65536 MB 的整数",
            });
        }
        if input.mode == Mode::Compress && self.format == Format::Raw {
            if input.needs_container {
                return Some("单文件流只支持单个文件；文件夹请选 TAR 归档或 .csa");
            }
            if self.algo == Algo::Store {
                return Some("「仅存储」没有压缩流；请换一种算法");
            }
        }
        if input.mode == Mode::Extract
            && input.save
            && !input.password.is_empty()
            && input.note.trim().is_empty()
        {
            return Some("勾选了「记住密码」，请填写备注：写清这条密码的用途");
        }
        if input.mode == Mode::Compress {
            let pw = input.password;
            let pw2 = input.confirm;
            // 压缩侧只有 ZIP / 7z 带标准加密：别的格式收了密码却做不出加密包，等于骗人
            if (!pw.is_empty() || !pw2.is_empty())
                && !matches!(self.format, Format::Sfx | Format::Zip | Format::SevenZ)
            {
                return Some("密码只对 ZIP / 7z 生效：把输出格式换回 ZIP 或 7z，或清空密码");
            }
            // 头加密必须有密码，否则 7-Zip 会写出一个没加密的头
            if self.format == Format::SevenZ && self.head_encrypt && pw.is_empty() {
                return Some(
                    "头加密需要先设置密码：在「压缩密码」里输入密码，或关闭「加密文件名」",
                );
            }
            if (input.encrypt || !pw2.is_empty()) && pw.is_empty() {
                return Some("请输入加密密码，或关闭文件加密");
            }
            if input.password != input.confirm {
                return Some("两次输入的密码不一致");
            }
        }
        None
    }

    pub fn set_format(&mut self, f: Format) {
        self.format = f;
        if f == Format::Sfx {
            self.vol_mb = 0;
        }
        // 单文件流没有「仅存储」这条流：换回默认算法，而不是让开始按钮报错
        if f == Format::Raw && self.algo == Algo::Store {
            self.algo = Algo::Zstd;
        }
        let (lo, hi) = f.level_range(self.algo);
        self.level = self.level.clamp(lo, hi);
        // ZIP 的自定义分卷上限是 4095 MB，从 7z 的大分卷切过来要收回来
        self.vol_mb = self.vol_mb.min(f.vol_max_mb());
    }

    pub fn set_algo(&mut self, a: Algo) {
        self.algo = a;
        self.level = a.default_level();
        let (lo, hi) = self.format.level_range(a);
        self.level = self.level.clamp(lo, hi);
    }

    pub fn limits(&self, logical: usize, physical: usize) -> Limits {
        let o = self;
        let f = o.format;
        let (lo, hi) = f.level_range(o.algo);
        let threads = logical.max(1);
        Limits {
            lo,
            hi,
            threads,
            suggested: physical.clamp(1, threads),
            workers: f.uses_threads(o.algo) && !fixed_single_thread(f, o.codec, o.level),
            level: f.has_level(o.algo),
            recommended: if methods(f).is_some() {
                profile(f, 1).1
            } else {
                o.algo.default_level()
            },
        }
    }
    pub fn profile_hint(&self, inputs: &[PathBuf]) -> (Option<usize>, bool) {
        let f = self.format;
        let fixed = methods(f).is_some();
        let active = (0..3).find(|&i| {
            let (algo, level) = profile(f, i);
            level == self.level && (fixed || algo == self.algo)
        });
        let suggest_fast = !inputs.is_empty()
            && inputs.iter().take(40).all(|v| {
                v.extension().is_some_and(|e| {
                    matches!(
                        e.to_string_lossy().to_ascii_lowercase().as_str(),
                        "mp4" | "jpeg" | "jpg" | "7z" | "zip" | "png" | "webp" | "mkv" | "mp3"
                    )
                })
            })
            && !(f == Format::Tar && self.algo == Algo::Store);

        (active, suggest_fast)
    }

    pub fn out_file_name(&self, inputs: &[PathBuf], single_file: bool) -> String {
        let ext = self.format.ext(self.algo);
        let auto = || auto_out_name(inputs, &compress_stem(inputs, single_file), &ext);
        let base = clean_file_name(self.out_name.trim());
        if base.is_empty() {
            return auto();
        }
        let tail = format!(".{}", ext.to_ascii_lowercase());
        if base.to_ascii_lowercase().ends_with(&tail) {
            base
        } else {
            format!("{base}.{ext}")
        }
    }

    pub fn output(
        &self,
        inputs: &[PathBuf],
        per_source: bool,
        quick: Option<&str>,
        root: impl FnOnce() -> PathBuf,
    ) -> PathBuf {
        let first = inputs.first().and_then(|p| p.parent());
        if let Some(p) = first.filter(|_| per_source) {
            return p.to_owned();
        }
        if let Some(q) = quick.map(str::trim).filter(|s| !s.is_empty()) {
            return q.into();
        }
        first
            .filter(|_| self.same_dir)
            .map(|p| p.to_owned())
            .unwrap_or_else(root)
    }
    pub fn selected(
        &self,
        path: PathBuf,
        names: Vec<String>,
        dest: PathBuf,
        pw: &str,
    ) -> JobOptions {
        let mut o = self.job(Mode::Extract, vec![path], dest, None, pw);
        o.head_encrypt = false;
        o.solid = true;
        o.dict_mb = 16;
        o.entries = Some(names);
        o
    }
    pub fn job(
        &self,
        mode: Mode,
        inputs: Vec<PathBuf>,
        out_dir: PathBuf,
        out_name: Option<String>,
        password: &str,
    ) -> JobOptions {
        JobOptions {
            mode,
            format: self.format,
            algo: self.algo,
            level: self.level,
            block_mb: self.block_mb,
            sfx_icon: self.sfx_icon.clone(),
            sfx_title: self.sfx_title.clone(),
            sfx_desktop: self.sfx_desktop,
            codec: self.codec,
            volume_mb: self.vol_mb,
            head_encrypt: self.head_encrypt,
            solid: self.solid,
            dict_mb: self.dict_mb,
            threads: self.threads.max(1),
            verify: mode != Mode::Verify && self.verify,
            inputs,
            out_dir,
            out_name,
            password: (!password.is_empty()).then(|| password.to_owned()),
            entries: None,
        }
    }
}

#[cfg(test)]
mod out_name_tests {
    use super::auto_out_name;
    use std::path::PathBuf;

    /// 压缩包再压一层：名字必须加一节，否则落盘就是自己覆盖自己。
    #[test]
    fn archive_gets_one_more_extension() {
        let one = [PathBuf::from(r"C:\x\a.zip")];
        assert_eq!(auto_out_name(&one, "a", "zip"), "a.zip.zip");
        let two = [PathBuf::from(r"C:\x\a.zip.zip")];
        assert_eq!(auto_out_name(&two, "a.zip", "zip"), "a.zip.zip.zip");
        // 复合扩展名同理：`a.tar.gz` 按 tar.gz 再压一次
        let tgz = [PathBuf::from(r"C:\x\a.tar.gz")];
        assert_eq!(auto_out_name(&tgz, "a", "tar.gz"), "a.tar.gz.tar.gz");
    }

    /// 普通文件不受影响：`a.txt` → `a.zip`，不会变成 `a.txt.zip`。
    #[test]
    fn plain_file_keeps_derived_name() {
        let one = [PathBuf::from(r"C:\x\a.txt")];
        assert_eq!(auto_out_name(&one, "a", "zip"), "a.zip");
    }

    /// 换格式压缩归档：名字本来就不同，不该叠扩展名。
    #[test]
    fn other_format_does_not_stack() {
        let one = [PathBuf::from(r"C:\x\a.zip")];
        assert_eq!(auto_out_name(&one, "a", "tar.gz"), "a.tar.gz");
    }
}
