use super::*;
#[derive(Default)]
pub(in crate::app::previewwin) struct Extensions {
    pub(super) values: Vec<String>,
    pub(super) search: String,
    pub(super) ready: bool,
    pub(super) partial: bool,
    token: std::sync::Arc<()>,
    rx: Option<Receiver<(Vec<String>, bool)>>,
}

impl Extensions {
    pub(in crate::app::previewwin) fn update(
        &mut self,
        path: PathBuf,
        pw: Option<String>,
        ctx: &mioui::Context,
    ) {
        if self.ready {
            return;
        }
        if let Some(rx) = &self.rx {
            match rx.try_recv() {
                Ok((values, complete)) => {
                    self.values = values;
                    self.partial = !complete;
                }
                Err(std::sync::mpsc::TryRecvError::Empty) => return,
                Err(_) => self.partial = true,
            }
            self.ready = true;
            self.rx = None;
            return;
        }
        self.rx = Some(mio_services::archives::extensions(
            path,
            pw,
            std::sync::Arc::downgrade(&self.token),
            crate::app::wake(ctx),
        ));
    }

    pub(super) fn matches(&self) -> Vec<&String> {
        let q = self.search.trim().trim_start_matches('.').to_lowercase();
        self.values
            .iter()
            .filter(|s| s.contains(&q) || (s.is_empty() && "无扩展名".contains(&q)))
            .collect()
    }
}

#[test]
fn archive_extensions_include_nested_files_and_ignore_case() {
    use std::io::Write;
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("files.zip");
    let mut zip = zip::ZipWriter::new(std::fs::File::create(&path).unwrap());
    for ext in [
        "txt", "TXT", "zip", "doc", "csv", "wav", "mp3", "png", "pdf", "7z", "rs", "gz",
    ] {
        zip.start_file(
            format!("nested/{ext}/file.{ext}"),
            zip::write::SimpleFileOptions::default(),
        )
        .unwrap();
        zip.write_all(b"x").unwrap();
    }
    zip.start_file("README", zip::write::SimpleFileOptions::default())
        .unwrap();
    zip.finish().unwrap();
    let mut catalog = Extensions::default();
    catalog.update(path.clone(), None, &mioui::Context::default());
    let (values, complete) = catalog
        .rx
        .take()
        .unwrap()
        .recv_timeout(std::time::Duration::from_secs(5))
        .unwrap();
    assert!(complete);
    assert_eq!(values.len(), 12);
    assert_eq!(values[0], "");
    catalog.values = values;
    catalog.search = ".TX".into();
    assert_eq!(catalog.matches().len(), 1);
    for (key, n) in [(".txt", 2), (".", 1), ("", 13)] {
        let f = mio_services::archives::Filters {
            ext: key.to_owned(),
            ..Default::default()
        };
        let mut hits = Vec::new();
        assert!(mio_services::archives::scan(
            path.clone(),
            None,
            "",
            std::sync::Arc::downgrade(&catalog.token),
            |it| f.push(&mut hits, it)
        ));
        assert_eq!(hits.len(), n);
    }
}
