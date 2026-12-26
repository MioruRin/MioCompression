use std::{fs, path::PathBuf};
fn path() -> Option<PathBuf> {
    let appdata = std::env::var("APPDATA").ok()?;
    let dir = PathBuf::from(appdata).join("MioCompression");
    let _ = fs::create_dir_all(&dir);
    Some(dir.join("ui.cfg"))
}

pub fn load() -> Option<String> {
    let p = path()?;
    if !p.exists() {
        if let Ok(old) = std::env::var("APPDATA") {
            let old = PathBuf::from(old).join("PackForge").join("ui.cfg");
            if old.exists() {
                let _ = fs::copy(old, &p);
            }
        }
    }
    fs::read_to_string(p).ok()
}
pub fn save(merge: impl FnOnce(Option<&str>) -> String) -> std::io::Result<()> {
    let Some(p) = path() else { return Ok(()) };
    let lock = fs::OpenOptions::new()
        .create(true)
        .truncate(false)
        .write(true)
        .open(p.with_extension("lock"))?;
    lock.lock()?;
    let merged = match fs::read_to_string(&p) {
        Ok(text) => merge(Some(&text)),
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => merge(None),
        Err(e) => return Err(e),
    };
    let tmp = p.with_extension("tmp");
    fs::write(&tmp, merged)?;
    fs::rename(tmp, p)
}

pub const SCHEMA_VERSION: u32 = 1;
fn setting<'a>(text: &'a str, key: &str) -> Option<&'a str> {
    text.lines()
        .rev()
        .filter_map(|line| line.split_once('='))
        .find(|(k, _)| k.trim() == key)
        .map(|(_, v)| v.trim())
}
pub fn file_icons() -> crate::icons::Family {
    let text = load().unwrap_or_default();
    if setting(&text, "schema_version")
        .and_then(|v| v.parse::<u32>().ok())
        .is_some_and(|n| n > SCHEMA_VERSION)
    {
        return Default::default();
    }
    crate::icons::Family::parse(setting(&text, "file_icons").unwrap_or(""))
}
fn with_icons(text: &str, family: crate::icons::Family) -> String {
    let mut next = String::new();
    for line in text.lines() {
        if !line
            .split_once('=')
            .is_some_and(|(k, _)| k.trim() == "file_icons")
        {
            next.push_str(line);
            next.push('\n')
        }
    }
    next.push_str("file_icons=");
    next.push_str(family.key());
    next.push('\n');
    next
}
pub fn save_icons(family: crate::icons::Family) -> std::io::Result<()> {
    save(|text| with_icons(text.unwrap_or(""), family))
}
#[test]
fn icon_edit_preserves_unowned_preferences() {
    let s = with_icons(
        "file_icons=zipper\nfuture=a=b\nfile_icons=box\n",
        crate::icons::Family::Parcel,
    );
    assert_eq!(setting(&s, "future"), Some("a=b"));
    assert_eq!(setting(&s, "file_icons"), Some("parcel"));
    assert_eq!(s.matches("file_icons=").count(), 1);
}
