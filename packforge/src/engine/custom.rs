//! 外部算法配置：第一版只做解析、校验与去重，不执行外部命令。
//!
//! 文件位置 `%APPDATA%\MioCompression\algorithms.cfg`，极简 INI：
//!
//! ```ini
//! [algo.zpaq]
//! label=ZPAQ
//! ext=zpaq
//! compress=zpaq a {out} {in} -m{level}
//! decompress=zpaq x {in} -o {dir}
//! levels=1-5
//! enabled=1
//! ```
//!
//! 命令模板只做占位符校验：`{in}` 必填，压缩还要 `{out}`，解压还要 `{dir}` 或
//! `{out}`；不允许 shell 管道与重定向。真正执行留给下一轮。

use std::collections::HashMap;
use std::fs;
use std::path::PathBuf;

#[derive(Clone, Debug, PartialEq)]
pub struct CustomAlgo {
    pub id: String,
    pub label: String,
    pub ext: String,
    pub compress: String,
    pub decompress: String,
    pub level_min: i32,
    pub level_max: i32,
    pub enabled: bool,
}

#[derive(Debug)]
pub struct CustomSet {
    pub schema_version: u32,
    pub algos: Vec<CustomAlgo>,
    pub errors: Vec<String>,
}

impl Default for CustomSet {
    fn default() -> Self {
        Self {
            schema_version: SCHEMA_VERSION,
            algos: Vec::new(),
            errors: Vec::new(),
        }
    }
}

/// 当前程序能理解的配置版本。缺省视为 1；更高版本不猜测语义。
pub const SCHEMA_VERSION: u32 = 1;

pub fn config_path() -> Option<PathBuf> {
    let appdata = std::env::var("APPDATA").ok()?;
    Some(
        PathBuf::from(appdata)
            .join("MioCompression")
            .join("algorithms.cfg"),
    )
}

pub fn load() -> CustomSet {
    let Some(p) = config_path() else {
        return CustomSet::default();
    };
    if !p.exists() {
        return CustomSet::default();
    }
    match fs::read_to_string(&p) {
        Ok(text) => parse(&text),
        Err(e) => CustomSet {
            schema_version: SCHEMA_VERSION,
            algos: Vec::new(),
            errors: vec![format!("读取 {} 失败：{e}", p.display())],
        },
    }
}

struct RawSection {
    name: String,
    line: usize,
    kv: Vec<(String, String, usize)>,
}

/// 解析配置文本。坏段只记错误，不影响其它合法段。
pub fn parse(text: &str) -> CustomSet {
    let mut out = CustomSet::default();
    let mut sections: Vec<RawSection> = Vec::new();
    let mut cur: Option<RawSection> = None;

    for (idx, raw) in text.lines().enumerate() {
        let ln = idx + 1;
        let line = raw.trim();
        if line.is_empty() || line.starts_with('#') || line.starts_with(';') {
            continue;
        }
        if line.starts_with('[') {
            let Some(name) = line.strip_prefix('[').and_then(|s| s.strip_suffix(']')) else {
                out.errors.push(format!("第 {ln} 行：段名缺少结尾的 ]"));
                continue;
            };
            if let Some(prev) = cur.take() {
                sections.push(prev);
            }
            cur = Some(RawSection {
                name: name.trim().to_string(),
                line: ln,
                kv: Vec::new(),
            });
            continue;
        }
        let Some((k, v)) = line.split_once('=') else {
            out.errors.push(format!("第 {ln} 行：不是 key=value"));
            continue;
        };
        let key = k.trim().to_ascii_lowercase();
        // 段外只接受 schema_version，避免把拼错的段当成全局配置
        if cur.is_none() {
            if key == "schema_version" {
                match v.trim().parse::<u32>() {
                    Ok(n) if n <= SCHEMA_VERSION => out.schema_version = n,
                    Ok(n) => out.errors.push(format!(
                        "第 {ln} 行：配置版本 {n} 高于程序支持的 {SCHEMA_VERSION}，请升级 MioCompression"
                    )),
                    Err(_) => out
                        .errors
                        .push(format!("第 {ln} 行：schema_version 不是数字")),
                }
            } else {
                out.errors
                    .push(format!("第 {ln} 行：键值不在任何 [algo.*] 段里"));
            }
            continue;
        }
        let sec = cur.as_mut().unwrap();
        if sec.kv.iter().any(|(k, _, _)| *k == key) {
            out.errors
                .push(format!("第 {ln} 行：段 [{}] 里 {key} 重复", sec.name));
            continue;
        }
        sec.kv.push((key, v.trim().to_string(), ln));
    }
    if let Some(prev) = cur.take() {
        sections.push(prev);
    }

    let mut ids: HashMap<String, usize> = HashMap::new();
    let mut exts: HashMap<String, usize> = HashMap::new();

    for sec in sections {
        let Some(id_raw) = sec.name.strip_prefix("algo.") else {
            out.errors.push(format!(
                "第 {} 行：未知段 [{}]，只支持 [algo.<id>]",
                sec.line, sec.name
            ));
            continue;
        };
        let id = id_raw.trim().to_ascii_lowercase();
        let mut errs: Vec<String> = Vec::new();
        let mut e = |msg: String| errs.push(format!("[{}] {msg}", sec.name));

        if !valid_id(&id) {
            e(format!(
                "id 不合法：{id_raw}（小写字母 / 数字 / _ / -，1-24 位）"
            ));
        } else if ids.contains_key(&id) {
            e("id 与前面的段重复".into());
        }

        let get = |k: &str| {
            sec.kv
                .iter()
                .find(|(kk, _, _)| kk == k)
                .map(|(_, v, _)| v.as_str())
        };
        for (k, _, ln) in &sec.kv {
            if !matches!(
                k.as_str(),
                "label" | "ext" | "compress" | "decompress" | "levels" | "enabled"
            ) {
                e(format!("第 {ln} 行：未知键 {k}"));
            }
        }

        let label = get("label").unwrap_or("").trim().to_string();
        if label.is_empty() || label.chars().count() > 40 {
            e("label 必填，且不超过 40 个字符".into());
        }

        let ext = get("ext").unwrap_or("").trim().to_ascii_lowercase();
        if !valid_ext(&ext) {
            e("ext 必填，只能是 1-10 位小写字母或数字".into());
        } else if let Some(ln) = exts.get(&ext) {
            e(format!("扩展名 .{ext} 已被第 {ln} 行的段占用"));
        }

        let compress = get("compress").unwrap_or("");
        if let Err(msg) = check_command("compress", compress) {
            e(msg);
        }
        let decompress = get("decompress").unwrap_or("");
        if let Err(msg) = check_command("decompress", decompress) {
            e(msg);
        }

        let (level_min, level_max) = match get("levels") {
            Some(v) => match parse_levels(v) {
                Ok(r) => r,
                Err(msg) => {
                    e(msg);
                    (0, 0)
                }
            },
            None => (0, 0),
        };

        let enabled = match get("enabled").map(|s| s.to_ascii_lowercase()) {
            None => true,
            Some(v) if matches!(v.as_str(), "1" | "true" | "on") => true,
            Some(v) if matches!(v.as_str(), "0" | "false" | "off") => false,
            Some(v) => {
                e(format!("enabled 只能是 1/0，实际是 {v}"));
                true
            }
        };

        if !errs.is_empty() {
            out.errors.extend(errs);
            continue;
        }
        ids.insert(id.clone(), sec.line);
        exts.insert(ext.clone(), sec.line);
        out.algos.push(CustomAlgo {
            id,
            label,
            ext,
            compress: compress.to_string(),
            decompress: decompress.to_string(),
            level_min,
            level_max,
            enabled,
        });
    }

    out
}

fn valid_id(id: &str) -> bool {
    (1..=24).contains(&id.len())
        && id
            .bytes()
            .all(|b| b.is_ascii_lowercase() || b.is_ascii_digit() || b == b'_' || b == b'-')
}

fn valid_ext(ext: &str) -> bool {
    (1..=10).contains(&ext.len())
        && ext
            .bytes()
            .all(|b| b.is_ascii_lowercase() || b.is_ascii_digit())
}

fn parse_levels(v: &str) -> Result<(i32, i32), String> {
    let v = v.trim();
    if v.is_empty() {
        return Ok((0, 0));
    }
    let range = |a: &str, b: &str| -> Result<(i32, i32), String> {
        let a: i32 = a
            .trim()
            .parse()
            .map_err(|_| format!("levels 无法解析：{v}"))?;
        let b: i32 = b
            .trim()
            .parse()
            .map_err(|_| format!("levels 无法解析：{v}"))?;
        if a < 0 || b < 0 || a > b || b > 30 {
            return Err(format!("levels 范围不合法：{v}（0-30，且左边不大于右边）"));
        }
        Ok((a, b))
    };
    match v.split_once('-') {
        Some((a, b)) => range(a, b),
        None => range(v, v),
    }
}

fn check_command(kind: &str, cmd: &str) -> Result<(), String> {
    if cmd.trim().is_empty() {
        return Err(format!("{kind} 必填"));
    }
    if cmd.contains(['|', '&', '>', '<']) {
        return Err(format!("{kind} 不支持 shell 管道或重定向"));
    }
    if !cmd.contains("{in}") {
        return Err(format!("{kind} 缺少占位符 {{in}}"));
    }
    if kind == "compress" && !cmd.contains("{out}") {
        return Err("compress 缺少占位符 {out}".into());
    }
    if kind == "decompress" && !cmd.contains("{dir}") && !cmd.contains("{out}") {
        return Err("decompress 需要 {dir} 或 {out}".into());
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parses_valid_sections() {
        let text = "\
# 示例
[algo.zpaq]
label=ZPAQ
ext=zpaq
compress=zpaq a {out} {in} -m{level}
decompress=zpaq x {in} -o {dir}
levels=1-5

[algo.brotli-cli]
label=Brotli CLI
ext=brc
compress=brotli -q {level} -o {out} {in}
decompress=brotli -d -o {out} {in}
";
        let set = parse(text);
        assert!(set.errors.is_empty(), "{:?}", set.errors);
        assert_eq!(set.algos.len(), 2);
        assert_eq!(set.algos[0].id, "zpaq");
        assert_eq!(set.algos[0].level_min, 1);
        assert_eq!(set.algos[0].level_max, 5);
        assert!(set.algos[0].enabled);
        assert_eq!(set.algos[1].ext, "brc");
    }

    #[test]
    fn bad_sections_do_not_block_good_ones() {
        let text = "\
[algo.good]
label=Good
ext=good
compress=tool c {in} {out}
decompress=tool d {in} {dir}

[algo.bad]
ext=bad
compress=tool c {in} {out}
decompress=tool d {in} {dir}
levels=9-1
";
        let set = parse(text);
        assert_eq!(set.algos.len(), 1);
        assert_eq!(set.algos[0].id, "good");
        assert!(set.errors.iter().any(|e| e.contains("label")));
        assert!(set.errors.iter().any(|e| e.contains("levels")));
    }

    #[test]
    fn rejects_shell_and_duplicates() {
        let shell = parse(
            "[algo.a]\nlabel=A\next=a\ncompress=tool c {in} {out} | more\ndecompress=tool d {in} {dir}\n",
        );
        assert!(shell.algos.is_empty());
        assert!(shell.errors.iter().any(|e| e.contains("shell")));

        let dup = parse(
            "[algo.a]\nlabel=A\next=dup\ncompress=t {in} {out}\ndecompress=t {in} {dir}\n\
             [algo.b]\nlabel=B\next=DUP\ncompress=t {in} {out}\ndecompress=t {in} {dir}\n",
        );
        assert_eq!(dup.algos.len(), 1, "{:?}", dup.errors);
        assert!(dup.errors.iter().any(|e| e.contains("已被")));
    }

    #[test]
    fn schema_version_guards_future_files() {
        let body = "[algo.a]\nlabel=A\next=a\ncompress=t {in} {out}\ndecompress=t {in} {dir}\n";
        let old = parse(body);
        assert_eq!(old.schema_version, SCHEMA_VERSION);
        assert!(old.errors.is_empty());

        let ok = parse(&format!("schema_version=1\n{body}"));
        assert_eq!(ok.schema_version, 1);
        assert!(ok.errors.is_empty());

        let future = parse(&format!("schema_version=2\n{body}"));
        assert!(future.errors.iter().any(|e| e.contains("高于")));
    }

    #[test]
    fn unknown_key_is_reported() {
        let set = parse(
            "[algo.x]\nlabel=X\next=x\ncompress=t {in} {out}\ndecompress=t {in} {dir}\nfoo=1\n",
        );
        assert!(set.algos.is_empty());
        assert!(set.errors.iter().any(|e| e.contains("未知键 foo")));
    }
}
