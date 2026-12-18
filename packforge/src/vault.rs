//! 常用密码库。
//!
//! 反复解同一类打包机压出来的归档时，密码往往是同一个。这里把它存在本机，
//! 下次点一下就能填入，不必再翻记事本。
//!
//! 存储位置：`%APPDATA%\MioCompression\vault.dat`（Windows）或当前目录下的
//! `.miocompression-vault.dat`（兜底）。老版本 `PackForge` 目录下的库会在首次
//! 读取时自动迁移，混淆密钥保持不变，所以旧文件可以直接沿用。文件内容做了**字节混淆**（避免用记事本
//! 直接看到明文），但这不是加密——不设防有意的读取者。界面上如实告知用户。

use std::fs;
use std::path::PathBuf;

/// 文件头，用于识别与版本演进
const MAGIC: &str = "PFV1";
/// 混淆密钥（固定值，只做「防误看」用途）
const KEY: &[u8] = b"PackForge.vault.v1";
/// 上限：超过就淘汰最久未用的
const MAX_ENTRIES: usize = 40;

#[derive(Clone, Debug)]
pub struct Entry {
    pub password: String,
    /// 备注：密码库里靠它认出这条密码；保存时不允许为空
    pub note: String,
    /// 使用次数，用于把常用的排前面
    pub uses: u32,
    /// 最近一次使用时间（Unix 秒），0 表示未知
    pub last_used: u64,
}

#[derive(Default)]
pub struct Vault {
    pub entries: Vec<Entry>,
    /// 最近一次读写失败的原因（界面提示用，成功则为 None）
    pub error: Option<String>,
}

impl Vault {
    pub fn path() -> PathBuf {
        if let Ok(appdata) = std::env::var("APPDATA") {
            let dir = PathBuf::from(appdata).join("MioCompression");
            let _ = fs::create_dir_all(&dir);
            return dir.join("vault.dat");
        }
        PathBuf::from(".miocompression-vault.dat")
    }

    pub fn load() -> Self {
        let mut v = Self::default();
        let p = Self::path();
        // 改名前的密码库不能丢：首次启动时整份拷过来（密钥没变，直接可读）
        if !p.exists() {
            if let Ok(old) = std::env::var("APPDATA") {
                let old = PathBuf::from(old).join("PackForge").join("vault.dat");
                if old.exists() {
                    let _ = fs::copy(old, &p);
                }
            }
        }
        let text = match fs::read_to_string(&p) {
            Ok(t) => t,
            Err(e) if e.kind() == std::io::ErrorKind::NotFound => return v,
            Err(e) => {
                v.error = Some(format!("读取密码库失败：{e}"));
                return v;
            }
        };
        let mut lines = text.lines();
        match lines.next() {
            Some(MAGIC) => {}
            _ => {
                v.error = Some("密码库文件格式不识别，已忽略".into());
                return v;
            }
        }
        for line in lines {
            let mut it = line.split('\t');
            let (h, uses, last) = match (it.next(), it.next(), it.next()) {
                (Some(a), Some(b), Some(c)) => (a, b, c),
                _ => continue,
            };
            let pw = match deobf(h) {
                Some(s) if !s.is_empty() => s,
                _ => continue,
            };
            // 旧版本只有三列，没有备注；保持为空，编辑时再补
            let note = it.next().and_then(deobf).unwrap_or_default();
            v.entries.push(Entry {
                password: pw,
                note,
                uses: uses.parse().unwrap_or(1),
                last_used: last.parse().unwrap_or(0),
            });
        }
        v.sort();
        v
    }

    fn sort(&mut self) {
        self.entries
            .sort_by(|a, b| b.last_used.cmp(&a.last_used).then(b.uses.cmp(&a.uses)));
    }

    pub fn save(&mut self) {
        let mut out = String::with_capacity(256);
        out.push_str(MAGIC);
        out.push('\n');
        for e in &self.entries {
            out.push_str(&obf(&e.password));
            out.push('\t');
            out.push_str(&e.uses.to_string());
            out.push('\t');
            out.push_str(&e.last_used.to_string());
            out.push('\t');
            // 备注也走混淆，避免制表符 / 换行破坏行结构
            out.push_str(&obf(&e.note));
            out.push('\n');
        }
        let p = Self::path();
        let tmp = p.with_extension("tmp");
        let r = fs::write(&tmp, out).and_then(|_| fs::rename(&tmp, &p));
        match r {
            Ok(()) => self.error = None,
            Err(e) => {
                let _ = fs::remove_file(&tmp);
                self.error = Some(format!("写入密码库失败：{e}"));
            }
        }
    }

    /// 优先完整文件名，再匹配去掉复合后缀的包名。同名备注有多条时留给用户选。
    pub fn matching_archive(&self, path: &std::path::Path) -> Option<&Entry> {
        let name = path.file_name()?.to_str()?;
        let stem = crate::engine::archive::base_stem(path);
        for candidate in [name, stem.as_str()] {
            let mut matches = self.entries.iter()
                .filter(|entry| entry.note.trim().eq_ignore_ascii_case(candidate));
            if let Some(entry) = matches.next() {
                return matches.next().is_none().then_some(entry);
            }
        }
        None
    }

    pub fn contains(&self, pw: &str) -> bool {
        self.entries.iter().any(|e| e.password == pw)
    }

    /// 记住一个密码。返回 true 表示是**新条目**，false 表示已存在（仅刷新使用记录）。
    ///
    /// 备注是必填项：空备注直接拒绝，避免库里出现认不出的条目。
    pub fn remember(&mut self, pw: &str, note: &str) -> bool {
        let note = note.trim();
        if pw.is_empty() || note.is_empty() {
            return false;
        }
        let now = now_secs();
        if let Some(e) = self.entries.iter_mut().find(|e| e.password == pw) {
            e.uses = e.uses.saturating_add(1);
            e.last_used = now;
            // 已有备注不覆盖：自动收集只补空备注，改名走密码库的「编辑」
            if e.note.trim().is_empty() {
                e.note = note.to_string();
            }
            let empty = self.entries.len() <= 1;
            if !empty {
                self.sort();
            }
            self.save();
            return false;
        }
        self.entries.push(Entry {
            password: pw.to_string(),
            note: note.to_string(),
            uses: 1,
            last_used: now,
        });
        while self.entries.len() > MAX_ENTRIES {
            // 淘汰最久未使用的（排序后位于末尾）
            self.sort();
            self.entries.pop();
        }
        self.sort();
        self.save();
        true
    }

    /// 新增或修改一条，供密码库页面使用。返回 Err 时带着可读的原因。
    ///
    /// 与 `remember` 的区别：这条路是用户主动编辑，不累加使用次数，也不静默去重
    /// ——重复了要明确告诉用户，否则「保存成功但库里还是老条数」很费解。
    pub fn upsert(&mut self, idx: Option<usize>, pw: &str, note: &str) -> Result<(), String> {
        let note = note.trim();
        if pw.is_empty() {
            return Err("密码不能为空".into());
        }
        if note.is_empty() {
            return Err("备注不能为空".into());
        }
        if self
            .entries
            .iter()
            .enumerate()
            .any(|(i, e)| e.password == pw && Some(i) != idx)
        {
            return Err("这个密码已经在库里了".into());
        }
        match idx {
            Some(i) if i < self.entries.len() => {
                self.entries[i].password = pw.to_string();
                self.entries[i].note = note.to_string();
            }
            _ => {
                self.entries.push(Entry {
                    password: pw.to_string(),
                    note: note.to_string(),
                    uses: 0,
                    last_used: now_secs(),
                });
                while self.entries.len() > MAX_ENTRIES {
                    self.sort();
                    self.entries.pop();
                }
            }
        }
        self.sort();
        self.save();
        Ok(())
    }

    /// 点「填入」时刷新使用次数与时间
    pub fn touch(&mut self, pw: &str) {
        let now = now_secs();
        if let Some(e) = self.entries.iter_mut().find(|e| e.password == pw) {
            e.uses = e.uses.saturating_add(1);
            e.last_used = now;
            self.save();
        }
    }

    pub fn remove(&mut self, pw: &str) {
        let before = self.entries.len();
        self.entries.retain(|e| e.password != pw);
        if self.entries.len() != before {
            self.save();
        }
    }

    pub fn clear(&mut self) {
        if self.entries.is_empty() {
            return;
        }
        self.entries.clear();
        self.save();
    }
}

fn now_secs() -> u64 {
    std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map(|d| d.as_secs())
        .unwrap_or(0)
}

fn obf(s: &str) -> String {
    let bytes: Vec<u8> = s
        .as_bytes()
        .iter()
        .enumerate()
        .map(|(i, b)| b ^ KEY[i % KEY.len()])
        .collect();
    hex_encode(&bytes)
}

fn deobf(h: &str) -> Option<String> {
    let raw = hex_decode(h)?;
    let bytes: Vec<u8> = raw
        .iter()
        .enumerate()
        .map(|(i, b)| b ^ KEY[i % KEY.len()])
        .collect();
    String::from_utf8(bytes).ok()
}

fn hex_encode(b: &[u8]) -> String {
    const D: &[u8; 16] = b"0123456789abcdef";
    let mut s = String::with_capacity(b.len() * 2);
    for &x in b {
        s.push(D[(x >> 4) as usize] as char);
        s.push(D[(x & 0xF) as usize] as char);
    }
    s
}

fn hex_decode(s: &str) -> Option<Vec<u8>> {
    let b = s.as_bytes();
    if !b.len().is_multiple_of(2) {
        return None;
    }
    let val = |c: u8| -> Option<u8> {
        match c {
            b'0'..=b'9' => Some(c - b'0'),
            b'a'..=b'f' => Some(c - b'a' + 10),
            b'A'..=b'F' => Some(c - b'A' + 10),
            _ => None,
        }
    };
    let mut out = Vec::with_capacity(b.len() / 2);
    for pair in b.as_chunks::<2>().0 {
        out.push((val(pair[0])? << 4) | val(pair[1])?);
    }
    Some(out)
}
#[test]
fn password_whitespace_roundtrips() {
    const CHILD: &str = "MIO_TEST_VAULT_WHITESPACE";
    // 独立进程避免读写用户的密码库。
    if std::env::var_os(CHILD).is_some() {
        let mut vault = Vault::default();
        assert!(vault.remember(" pw ", "  测试  "));
        vault.upsert(None, "pw", "另一项").unwrap();
        let loaded = Vault::load();
        assert!(loaded.contains(" pw ") && loaded.contains("pw"));
        assert!(loaded.entries.iter().any(|e| e.note == "测试"));
        return;
    }
    let dir = std::env::temp_dir().join(format!("mio-vault-test-{}", std::process::id()));
    fs::create_dir(&dir).unwrap();
    let status = std::process::Command::new(std::env::current_exe().unwrap())
        .args(["--exact", "vault::password_whitespace_roundtrips", "--quiet"])
        .env("APPDATA", &dir)
        .env(CHILD, "1")
        .status().unwrap();
    assert!(status.success() && dir.join("MioCompression/vault.dat").is_file());
    fs::remove_dir_all(dir).unwrap();
}
#[test]
fn matching_archive_prefers_filename_and_avoids_ambiguous_notes() {
    let mut vault = Vault::default();
    let item = |note: &str| Entry {
        password: format!("pw-{note}"), note: note.into(), uses: 1, last_used: 0,
    };
    let path = std::path::Path::new("资料/Backup.tar.gz");
    vault.entries.push(item("backup"));
    assert_eq!(vault.matching_archive(path).unwrap().note, "backup");
    vault.entries.push(item("Backup.tar.gz"));
    assert_eq!(vault.matching_archive(path).unwrap().note, "Backup.tar.gz");
    vault.entries.push(item("BACKUP.TAR.GZ"));
    assert!(vault.matching_archive(path).is_none());
    assert!(vault.matching_archive(std::path::Path::new("back.zip")).is_none());
}
