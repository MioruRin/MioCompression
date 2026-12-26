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
/// 满额时先移除原有记录中最久未使用的一条
pub const MAX_ENTRIES: usize = 40;
pub fn storage_info(count: usize) -> (std::path::PathBuf, String, String) {
    let path = Vault::location();
    let display = std::env::var_os("APPDATA")
        .and_then(|base| path.strip_prefix(base).ok())
        .map(|part| std::path::Path::new("%APPDATA%").join(part))
        .unwrap_or_else(|| path.clone());
    (
        path,
        display.display().to_string(),
        format!("已保存 {count} 条，超过 {MAX_ENTRIES} 条时移除最久未使用的记录。"),
    )
}

/// Local to a loaded snapshot. Never derived from a secret or stored on disk.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct EntryId(u64);
impl EntryId {
    pub fn fresh() -> Self {
        use std::sync::atomic::{AtomicU64, Ordering};
        static NEXT: AtomicU64 = AtomicU64::new(1);
        Self(NEXT.fetch_add(1, Ordering::Relaxed))
    }
}

#[derive(Clone, Debug)]
pub struct Entry {
    pub id: EntryId,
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
    pub fn save_entry(&mut self, id: Option<EntryId>, pw: &str, note: &str) -> Result<(), String> {
        let original = id.map(|i| self.resolve(i).cloned()).transpose()?;
        self.upsert(original.as_ref(), pw, note)
    }
    pub fn use_entry(&mut self, id: EntryId) -> Result<Entry, String> {
        let e = self.resolve(id)?.clone();
        self.touch(&e.password)?;
        Ok(e)
    }

    pub fn resolve(&self, id: EntryId) -> Result<&Entry, String> {
        self.entries
            .iter()
            .find(|e| e.id == id)
            .ok_or_else(|| "记录已变更，请重新选择".into())
    }
    pub fn path() -> PathBuf {
        let path = Self::location();
        if let Some(dir) = path.parent().filter(|dir| !dir.as_os_str().is_empty()) {
            let _ = fs::create_dir_all(dir);
        }
        path
    }
    fn location() -> PathBuf {
        if let Ok(appdata) = std::env::var("APPDATA") {
            let dir = PathBuf::from(appdata).join("MioCompression");
            return dir.join("vault.dat");
        }
        PathBuf::from(".miocompression-vault.dat")
    }

    pub fn load() -> Self {
        Self::read_locked(&Self::path()).unwrap_or_else(|error| Self {
            error: Some(error),
            ..Self::default()
        })
    }

    fn lock(path: &std::path::Path) -> Result<fs::File, String> {
        let file = fs::OpenOptions::new()
            .create(true)
            .truncate(false)
            .write(true)
            .open(path.with_extension("lock"))
            .map_err(|e| format!("打开密码库锁失败：{e}"))?;
        file.try_lock()
            .map_err(|_| "密码库正忙，请重试".to_owned())?;
        Ok(file)
    }

    fn read_locked(path: &std::path::Path) -> Result<Self, String> {
        let _guard = Self::lock(path)?;
        Self::read(path)
    }

    fn read(path: &std::path::Path) -> Result<Self, String> {
        let mut v = Self::default();
        if !path.try_exists().map_err(|e| e.to_string())? {
            if let Some(dir) = path.parent().and_then(|p| p.parent()) {
                let old = dir.join("PackForge/vault.dat");
                if old.try_exists().map_err(|e| e.to_string())? {
                    let bytes = fs::read(old).map_err(|e| e.to_string())?;
                    crate::engine::fsutil::write_atomic(path, &bytes)
                        .map_err(|e| format!("迁移密码库失败：{e}"))?;
                }
            }
        }
        let text = match fs::read_to_string(path) {
            Ok(t) => t,
            Err(e) if e.kind() == std::io::ErrorKind::NotFound => return Ok(v),
            Err(e) => return Err(format!("读取密码库失败：{e}")),
        };
        let mut lines = text.lines();
        if lines.next() != Some(MAGIC) {
            return Err("密码库格式不识别，已停止写入".into());
        }
        for line in lines.filter(|l| !l.is_empty()) {
            let invalid = "密码库记录损坏，已停止写入";
            let mut it = line.split('\t');
            let password = it
                .next()
                .and_then(deobf)
                .filter(|s| !s.is_empty())
                .ok_or(invalid)?;
            let uses = it.next().and_then(|s| s.parse().ok()).ok_or(invalid)?;
            let last_used = it.next().and_then(|s| s.parse().ok()).ok_or(invalid)?;
            let note = match it.next() {
                Some(s) => deobf(s).ok_or(invalid)?,
                None => String::new(),
            };
            if it.next().is_some() {
                return Err(invalid.into());
            }
            v.entries.push(Entry {
                id: EntryId::fresh(),
                password,
                note,
                uses,
                last_used,
            });
        }
        v.sort();
        Ok(v)
    }

    // 锁住完整的读、改、写周期。只有文件替换成功，界面才采用新快照。
    fn change<T>(
        &mut self,
        edit: impl FnOnce(&mut Self) -> Result<T, String>,
    ) -> Result<T, String> {
        let path = Self::path();
        let _guard = Self::lock(&path)?;
        let mut latest = Self::read(&path)?;
        let result = match edit(&mut latest) {
            Ok(v) => v,
            Err(e) => {
                *self = Self::read(&path)?;
                return Err(e);
            }
        };
        latest.sort();
        crate::engine::fsutil::write_atomic(&path, latest.encode().as_bytes())
            .map_err(|e| format!("写入密码库失败：{e}"))?;
        *self = latest;
        Ok(result)
    }

    fn sort(&mut self) {
        self.entries
            .sort_by(|a, b| b.last_used.cmp(&a.last_used).then(b.uses.cmp(&a.uses)));
    }

    fn encode(&self) -> String {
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
        out
    }

    /// 优先完整文件名，再匹配去掉复合后缀的包名。同名备注有多条时留给用户选。
    pub fn matching_archive(&self, path: &std::path::Path) -> Option<&Entry> {
        let name = path.file_name()?.to_str()?;
        let stem = crate::engine::archive::base_stem(path);
        for candidate in [name, stem.as_str()] {
            let mut matches = self
                .entries
                .iter()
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

    fn insert(&mut self, password: &str, note: &str, uses: u32) {
        // 在旧记录里淘汰，避免同一秒新增的零次使用条目被立刻移除。
        self.entries.truncate(MAX_ENTRIES - 1);
        self.entries.insert(
            0,
            Entry {
                id: EntryId::fresh(),
                password: password.into(),
                note: note.into(),
                uses,
                last_used: now_secs(),
            },
        );
    }

    pub fn remember(&mut self, pw: &str, note: &str) -> Result<bool, String> {
        let note = note.trim();
        if pw.is_empty() || note.is_empty() {
            return Err("密码和备注不能为空".into());
        }
        self.change(|v| {
            if let Some(e) = v.entries.iter_mut().find(|e| e.password == pw) {
                e.uses = e.uses.saturating_add(1);
                e.last_used = now_secs();
                if e.note.trim().is_empty() {
                    e.note = note.into();
                }
                Ok(false)
            } else {
                v.insert(pw, note, 1);
                Ok(true)
            }
        })
    }

    pub fn upsert(&mut self, original: Option<&Entry>, pw: &str, note: &str) -> Result<(), String> {
        let note = note.trim();
        if pw.is_empty() {
            return Err("密码不能为空".into());
        }
        if note.is_empty() {
            return Err("备注不能为空".into());
        }
        self.change(|v| {
            let target = original
                .map(|old| {
                    v.entries
                        .iter()
                        .position(|e| e.password == old.password && e.note == old.note)
                        .ok_or("记录已变更，请重新打开")
                })
                .transpose()?;
            if v.entries
                .iter()
                .enumerate()
                .any(|(i, e)| e.password == pw && Some(i) != target)
            {
                return Err("这个密码已经在库里了".into());
            }
            if let Some(i) = target {
                v.entries[i].password = pw.into();
                v.entries[i].note = note.into();
            } else {
                v.insert(pw, note, 0);
            }
            Ok(())
        })
    }

    pub fn touch(&mut self, pw: &str) -> Result<(), String> {
        self.change(|v| {
            let e = v
                .entries
                .iter_mut()
                .find(|e| e.password == pw)
                .ok_or("记录已被修改或移除，请重新选择")?;
            e.last_used = now_secs();
            e.uses = e.uses.saturating_add(1);
            Ok(())
        })
    }

    pub fn remove(&mut self, id: EntryId) -> Result<(), String> {
        let original = self.resolve(id)?.clone();
        self.change(|v| {
            let pos = v
                .entries
                .iter()
                .position(|e| e.password == original.password && e.note == original.note)
                .ok_or("记录已变更，请重新选择")?;
            v.entries.remove(pos);
            Ok(())
        })
    }

    pub fn clear(&mut self) -> Result<(), String> {
        let known: Vec<_> = self.entries.iter().map(|e| e.password.clone()).collect();
        self.change(|v| {
            if v.entries.iter().any(|e| !known.contains(&e.password)) {
                return Err("密码库已更新，请核对后再清空".into());
            }
            v.entries.clear();
            Ok(())
        })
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
        assert!(vault.remember(" pw ", "  测试  ").unwrap());
        vault.upsert(None, "pw", "另一项").unwrap();
        let loaded = Vault::load();
        assert!(loaded.contains(" pw ") && loaded.contains("pw"));
        assert!(loaded.entries.iter().any(|e| e.note == "测试"));
        check_vault_transactions();
        return;
    }
    let dir = std::env::temp_dir().join(format!("mio-vault-test-{}", std::process::id()));
    fs::create_dir(&dir).unwrap();
    let status = std::process::Command::new(std::env::current_exe().unwrap())
        .args([
            "--exact",
            "vault::password_whitespace_roundtrips",
            "--quiet",
        ])
        .env("APPDATA", &dir)
        .env(CHILD, "1")
        .status()
        .unwrap();
    assert!(status.success() && dir.join("MioCompression/vault.dat").is_file());
    fs::remove_dir_all(dir).unwrap();
}
#[test]
fn matching_archive_prefers_filename_and_avoids_ambiguous_notes() {
    let mut vault = Vault::default();
    let item = |note: &str| Entry {
        id: EntryId::fresh(),
        password: format!("pw-{note}"),
        note: note.into(),
        uses: 1,
        last_used: 0,
    };
    let path = std::path::Path::new("资料/Backup.tar.gz");
    vault.entries.push(item("backup"));
    assert_eq!(vault.matching_archive(path).unwrap().note, "backup");
    vault.entries.push(item("Backup.tar.gz"));
    assert_eq!(vault.matching_archive(path).unwrap().note, "Backup.tar.gz");
    vault.entries.push(item("BACKUP.TAR.GZ"));
    assert!(vault.matching_archive(path).is_none());
    assert!(vault
        .matching_archive(std::path::Path::new("back.zip"))
        .is_none());
}

#[cfg(test)]
fn check_vault_transactions() {
    let mut first = Vault::load();
    let mut second = Vault::load();
    let old = second.entries[0].clone();
    first.clear().unwrap();
    assert!(second.touch(&old.password).is_err());
    assert!(second.upsert(Some(&old), "changed", "new").is_err());
    assert!(Vault::load().entries.is_empty());
    first.upsert(None, "one", "A").unwrap();
    second.upsert(None, "two", "B").unwrap();
    assert_eq!(Vault::load().entries.len(), 2);
    assert!(first.clear().is_err());
    let lock = Vault::lock(&Vault::path()).unwrap();
    assert!(second.upsert(None, "three", "C").is_err());
    assert!(second.clear().is_err());
    assert_eq!(second.entries.len(), 2);
    drop(lock);
    assert_eq!(Vault::load().entries.len(), 2);
    second.clear().unwrap();
    for i in 0..MAX_ENTRIES {
        second.remember(&format!("sample{i}"), "note").unwrap();
    }
    second.upsert(None, "new", "note").unwrap();
    let saved = Vault::load();
    assert_eq!(saved.entries.len(), MAX_ENTRIES);
    assert!(saved.contains("new"));
    let path = Vault::path();
    #[cfg(windows)]
    {
        // 允许读取但拒绝替换，模拟落盘最后一步失败。
        use std::os::windows::fs::OpenOptionsExt;
        let _reader = fs::OpenOptions::new()
            .read(true)
            .share_mode(1)
            .open(&path)
            .unwrap();
        assert!(second.upsert(None, "blocked", "test").is_err());
        assert!(!second.contains("blocked"));
        assert!(second.clear().is_err());
        assert!(second.contains("new"));
        assert!(Vault::load().contains("new"));
    }
    let backup = path.with_extension("backup");
    fs::rename(&path, &backup).unwrap();
    fs::create_dir(&path).unwrap();
    assert!(second.clear().is_err());
    assert!(second.contains("new"));
    fs::remove_dir(&path).unwrap();
    fs::rename(backup, &path).unwrap();
    assert!(Vault::load().contains("new"));
    fs::write(&path, "PFV1\nbroken").unwrap();
    assert!(second.upsert(None, "another", "test").is_err());
    assert_eq!(fs::read_to_string(path).unwrap(), "PFV1\nbroken");
}
