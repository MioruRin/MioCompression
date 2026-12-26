use super::*;
use crate::{
    engine::{algo::Algo, conflicts::Route, JobOptions},
    queue,
};
use std::{fs, io::Write, time::Duration};

fn run(record: &PendingJob) -> Result<Summary, engine::Fail> {
    let gate = Conflicts::routed(record.route);
    gate.set_policy(record.policy);
    let job = engine::start_with(record.opts.clone(), gate);
    loop {
        if let Event::Finished(result) = job.rx.recv_timeout(Duration::from_secs(30)).unwrap() {
            return result;
        }
    }
}

fn archive(path: &std::path::Path, pw: &str) {
    let mut zip = zip::ZipWriter::new(fs::File::create(path).unwrap());
    for name in ["selected.txt", "other.txt"] {
        let options =
            zip::write::SimpleFileOptions::default().with_aes_encryption(zip::AesMode::Aes256, pw);
        zip.start_file(name, options).unwrap();
        zip.write_all(name.as_bytes()).unwrap();
    }
    zip.finish().unwrap();
}

pub(crate) fn extraction(inputs: Vec<PathBuf>, out_dir: PathBuf) -> PendingJob {
    let opts = JobOptions {
        mode: Mode::Extract,
        format: Format::Zip,
        algo: Algo::Deflate,
        level: 5,
        block_mb: 4,
        sfx_icon: String::new(),
        sfx_title: String::new(),
        sfx_desktop: false,
        codec: 0,
        volume_mb: 0,
        head_encrypt: false,
        solid: true,
        dict_mb: 16,
        threads: 1,
        verify: false,
        inputs,
        out_dir,
        out_name: None,
        password: None,
        entries: None,
    };
    PendingJob::new(opts, Route::Direct, Some(ConflictAct::Skip))
}

#[test]
fn batch_passwords_are_applied_to_individual_archives() {
    let root = std::env::temp_dir().join(format!("mio-passwords-{}", std::process::id()));
    fs::create_dir(&root).unwrap();
    let inputs: Vec<_> = ["one.zip", "two.zip", "three.zip"]
        .map(|n| root.join(n))
        .into();
    for (src, pw) in inputs.iter().zip(["one", "two", "three"]) {
        archive(src, pw);
    }
    let mut record = extraction(inputs, root.clone()).with_password("one".into());
    record.route = Route::SourceSmart;
    let Err(engine::Fail::Batch(items)) = run(&record) else {
        panic!("expected partial failure")
    };
    assert_eq!(items.len(), 2);
    assert!(items
        .iter()
        .all(|(_, e)| matches!(e, engine::Fail::WrongPassword)));
    let mut batch = queue::FailedBatch { record, items };
    for (index, pw) in [(2, "three"), (1, "two")] {
        let retry = batch.retry(Some(index)).unwrap().with_password(pw.into());
        assert_eq!(retry.name, format!("{pw}.zip"));
        run(&retry).unwrap();
        batch.resolve(&retry.opts.inputs);
    }
    assert!(batch.items.is_empty());
    for name in ["one", "two", "three"] {
        assert!(root.join(name).join("selected.txt").is_file());
        assert!(!root.join(format!("{name} (1)")).exists());
        assert!(!root.join(format!("{name} (2)")).exists());
    }
    fs::remove_dir_all(root).unwrap();
}

#[test]
fn cancelled_batch_stops_before_next_archive() {
    let root = std::env::temp_dir().join(format!("mio-stop-{}", std::process::id()));
    fs::create_dir(&root).unwrap();
    let src = root.join("a.zip");
    let next = root.join("b.zip");
    archive(&src, "pw");
    archive(&next, "pw");
    let out = root.join("out");
    fs::create_dir(&out).unwrap();
    fs::write(out.join("selected.txt"), b"original").unwrap();
    let mut record = extraction(vec![src, next], out.clone()).with_password("pw".into());
    record.policy = Some(ConflictAct::Cancel);
    assert!(matches!(run(&record), Err(engine::Fail::Cancelled)));
    assert_eq!(fs::read(out.join("selected.txt")).unwrap(), b"original");
    assert!(!out.join("other.txt").exists());
    fs::remove_dir_all(root).unwrap();
}

#[test]
fn batch_retries_only_the_broken_archive() {
    let root = std::env::temp_dir().join(format!("mio-batch-{}", std::process::id()));
    fs::create_dir(&root).unwrap();
    let bad = root.join("broken.zip");
    let good = root.join("good.zip");
    let out = root.join("out");
    fs::write(&bad, b"PK malformed").unwrap();
    archive(&good, "pw");
    let mut record = extraction(vec![bad.clone(), good], out.clone()).with_password("pw".into());
    record.route = Route::Folders;
    let Err(engine::Fail::Batch(items)) = run(&record) else {
        panic!("expected partial failure")
    };
    assert_eq!(items.len(), 1);
    assert_eq!(items[0].0, 0);
    assert!(out.join("good/selected.txt").is_file());
    let batch = queue::FailedBatch { record, items };
    archive(&bad, "pw");
    let retry = batch.retry(None).unwrap();
    assert_eq!(retry.opts.inputs, [bad]);
    run(&retry).unwrap();
    assert!(out.join("broken/selected.txt").is_file());
    assert!(!out.join("good (2)").exists());
    fs::remove_dir_all(root).unwrap();
}

#[test]
fn password_retry_keeps_selection_and_destination() {
    let root = std::env::temp_dir().join(format!("mio-selection-{}", std::process::id()));
    fs::create_dir(&root).unwrap();
    let src = root.join("secret.zip");
    let out = root.join("custom");
    archive(&src, " my password ");
    let mut record = extraction(vec![src], out.clone());
    record.opts.entries = Some(vec!["selected.txt".into()]);
    assert!(matches!(run(&record), Err(engine::Fail::NeedPassword)));
    let retry = record.with_password(" my password ".into());
    assert_eq!(retry.route, Route::Direct);
    assert_eq!(retry.policy, Some(ConflictAct::Skip));
    assert_eq!(run(&retry).unwrap().files, 1);
    assert_eq!(fs::read(out.join("selected.txt")).unwrap(), b"selected.txt");
    assert!(!out.join("other.txt").exists());
    fs::remove_dir_all(root).unwrap();
}

#[derive(Default)]
struct TestHost {
    request: std::sync::Mutex<Option<PathBuf>>,
    outcome: Option<Result<isize, u32>>,
    closed: std::sync::atomic::AtomicBool,
}
impl Host for TestHost {
    fn is_admin(&self) -> bool {
        true
    }
    fn elevate_process(&self, args: &[String]) -> Result<isize, u32> {
        assert_eq!(args.len(), 4);
        assert_eq!(args[0], "--extract-job");
        assert_eq!(args[2], "--report");
        let path = PathBuf::from(&args[1]);
        assert!(path.exists());
        *self.request.lock().unwrap() = Some(path);
        self.outcome.unwrap()
    }
    fn process_exited(&self, _: isize) -> bool {
        true
    }
    fn close_process(&self, _: isize) {
        self.closed
            .store(true, std::sync::atomic::Ordering::Relaxed)
    }
    fn reveal(&self, _: &Path) {
        panic!("unexpected reveal")
    }
}
fn service() -> Tasks {
    Tasks::new(Arc::new(TestHost::default()), Arc::new(|| {}))
}
fn next(t: &Tasks) -> Notice {
    t.deliver(t.events.recv_timeout(Duration::from_secs(8)).unwrap())
}
fn until(t: &Tasks, f: impl Fn(&Snapshot) -> bool) -> Snapshot {
    loop {
        if let Notice::State(s) = next(t) {
            if f(&s) {
                return s;
            }
        }
    }
}
#[test]
fn unattended_queue_completes_without_consuming_notices() {
    let d = tempfile::tempdir().unwrap();
    let p = d.path();
    let src = p.join("two.zip");
    archive(&src, "private");
    let jobs = service();
    let a = jobs.observe();
    let b = jobs.observe();
    jobs.block_queue(true);
    for name in ["a", "b"] {
        jobs.submit(extraction(vec![src.clone()], p.join(name)).with_password("private".into()));
    }
    let deadline = std::time::Instant::now() + Duration::from_secs(10);
    while a.read().queue.waiting.len() != 2 {
        assert!(std::time::Instant::now() < deadline);
        std::thread::sleep(Duration::from_millis(5));
    }
    assert_eq!(b.read().queue.waiting.len(), 2);
    jobs.block_queue(false);
    loop {
        let s = a.read();
        if s.current.is_none() && s.run == 2 {
            assert_eq!(b.read().revision, s.revision);
            assert_eq!(s.outcome, Some(Outcome::Completed));
            break;
        }
        assert!(std::time::Instant::now() < deadline);
        std::thread::sleep(Duration::from_millis(5));
    }
    for name in ["a", "b"] {
        assert_eq!(
            fs::read(p.join(name).join("other.txt")).unwrap(),
            b"other.txt"
        );
    }
    jobs.shutdown()
}
#[test]
fn retry_releases_only_after_correct_password_and_explicit_resume() {
    let d = tempfile::tempdir().unwrap();
    let p = d.path();
    let src = p.join("secret.zip");
    archive(&src, "private");
    let jobs = service();
    jobs.block_queue(true);
    jobs.submit(extraction(vec![src.clone()], p.join("a")));
    jobs.submit(extraction(vec![src], p.join("b")).with_password("private".into()));
    jobs.block_queue(false);
    let s = until(&jobs, |s| s.needs_password);
    assert!(s.queue.hold);
    jobs.password(s.run, Some(("wrong".into(), None)));
    let s = until(&jobs, |s| s.needs_password && s.run == 2);
    jobs.password(s.run, Some(("private".into(), None)));
    let s = until(&jobs, |s| s.current.is_none() && s.run == 3);
    assert!(s.queue.hold);
    assert!(p.join("a/other.txt").exists());
    assert!(!p.join("b/other.txt").exists());
    jobs.queue(QueueIntent::Hold(false));
    until(&jobs, |s| s.run == 4 && s.current.is_none());
    assert!(p.join("b/other.txt").exists());
}
#[test]
fn stale_decisions_cannot_answer_next_conflict() {
    let d = tempfile::tempdir().unwrap();
    let p = d.path();
    let src = p.join("files.zip");
    archive(&src, "pw");
    for n in ["selected.txt", "other.txt"] {
        fs::write(p.join(n), b"old").unwrap()
    }
    let mut record = extraction(vec![src], p.to_path_buf()).with_password("pw".into());
    record.policy = None;
    let jobs = service();
    jobs.submit(record);
    let question = || loop {
        if let Notice::Conflict(id, _) = next(&jobs) {
            break id;
        }
    };
    let one = question();
    jobs.answer(one, ConflictAct::Skip, false);
    let two = question();
    assert_ne!(one, two);
    jobs.answer(one, ConflictAct::Overwrite, true);
    jobs.cancel(999);
    jobs.answer(two, ConflictAct::Cancel, false);
    loop {
        if let Notice::Finished { result, .. } = next(&jobs) {
            assert!(matches!(result, Err((_, false))));
            break;
        }
    }
    for n in ["selected.txt", "other.txt"] {
        assert_eq!(fs::read(p.join(n)).unwrap(), b"old");
    }
}
#[test]
fn elevation_launch_owns_request_until_success_or_cleanup() {
    for outcome in [Err(1223), Err(5), Ok(0), Ok(42)] {
        let host = Arc::new(TestHost {
            outcome: Some(outcome),
            ..Default::default()
        });
        let mut r =
            extraction(vec!["sample.zip".into()], "out".into()).with_password("private".into());
        r.elevated = true;
        let mut child = elevation::Remote::request(host.clone(), &r).unwrap();
        let p = Progress::new();
        let limit = std::time::Instant::now() + Duration::from_secs(5);
        let result = loop {
            if let Some(result) = child.tick(&p) {
                break result;
            }
            assert!(std::time::Instant::now() < limit);
            std::thread::yield_now();
        };
        assert!(result.is_err());
        assert_eq!(child.started(), outcome == Ok(42));
        let path = host.request.lock().unwrap().clone().unwrap();
        assert!(path.exists());
        drop(child);
        assert!(!path.exists());
        assert_eq!(
            host.closed.load(std::sync::atomic::Ordering::Relaxed),
            outcome == Ok(42)
        );
    }
}

#[test]
fn shutdown_cancels_pending_conflict_without_advancing() {
    let d = tempfile::tempdir().unwrap();
    let p = d.path();
    let src = p.join("files.zip");
    archive(&src, "pw");
    fs::write(p.join("selected.txt"), b"old").unwrap();
    let mut r = extraction(vec![src.clone()], p.to_owned()).with_password("pw".into());
    r.policy = None;
    let jobs = service();
    let observer = jobs.observe();
    jobs.submit(r);
    jobs.submit(extraction(vec![src], p.join("later")).with_password("pw".into()));
    let state = until(&jobs, |s| s.conflict && s.queue.waiting.len() == 1);
    assert!(state.progress.is_some());
    jobs.shutdown();
    let last = observer.read();
    assert!(last.current.is_none() && last.queue.waiting.is_empty());
    assert_eq!(last.outcome, Some(Outcome::Cancelled));
    assert!(!p.join("later").exists());
    assert_eq!(fs::read(p.join("selected.txt")).unwrap(), b"old");
}
#[test]
fn service_retries_only_failed_entries_with_stable_indexes() {
    let d = tempfile::tempdir().unwrap();
    let p = d.path();
    let a = p.join("a.zip");
    let b = p.join("b.zip");
    archive(&a, "1");
    archive(&b, "2");
    let mut r = extraction(vec![a, b], p.join("out")).with_password("1".into());
    r.route = Route::Folders;
    let jobs = service();
    jobs.submit(r);
    let first = until(&jobs, |s| s.failed.is_some());
    assert_eq!(first.failed.unwrap().items[0].0, 1);
    let sentinel = p.join("out/a/selected.txt");
    fs::write(&sentinel, b"keep").unwrap();
    jobs.retry(first.run, Some(1));
    let req = until(&jobs, |s| s.needs_password);
    jobs.password(req.run, Some(("2".into(), None)));
    let done = until(&jobs, |s| s.run == 2 && s.current.is_none());
    assert_eq!(done.outcome, Some(Outcome::Completed));
    assert!(done.failed.is_none());
    assert_eq!(fs::read(sentinel).unwrap(), b"keep");
    assert_eq!(
        fs::read(p.join("out/b/selected.txt")).unwrap(),
        b"selected.txt"
    );
}
#[test]
fn privileged_protocol_delivers_conflicts_and_cleans_up_without_a_desktop() {
    struct LocalRelay {
        done: Arc<std::sync::atomic::AtomicBool>,
        request: Mutex<Option<PathBuf>>,
    }
    impl Host for LocalRelay {
        fn is_admin(&self) -> bool {
            false
        }
        fn elevate_process(&self, args: &[String]) -> Result<isize, u32> {
            let job = PathBuf::from(&args[1]);
            let report = PathBuf::from(&args[3]);
            *self.request.lock().unwrap() = Some(job.clone());
            let done = self.done.clone();
            std::thread::spawn(move || {
                engine::elevate::run_job_file(&job, &report);
                done.store(true, std::sync::atomic::Ordering::Release)
            });
            Ok(42)
        }
        fn close_process(&self, _: isize) {}
        fn process_exited(&self, _: isize) -> bool {
            self.done.load(std::sync::atomic::Ordering::Acquire)
        }
        fn reveal(&self, _: &Path) {
            panic!("unexpected reveal")
        }
    }
    let d = tempfile::tempdir().unwrap();
    let p = d.path();
    let src = p.join("files.zip");
    archive(&src, "private");
    fs::write(p.join("selected.txt"), b"old").unwrap();
    let mut r = extraction(vec![src], p.to_owned()).with_password("private".into());
    r.policy = None;
    r.elevated = true;
    let host = Arc::new(LocalRelay {
        done: Default::default(),
        request: Default::default(),
    });
    let jobs = Tasks::new(host.clone(), Arc::new(|| {}));
    jobs.start_now(r);
    let mut asks = 0;
    loop {
        match next(&jobs) {
            Notice::Conflict(id, _) => {
                asks += 1;
                jobs.answer(id, ConflictAct::Skip, true)
            }
            Notice::Finished { result, .. } => {
                assert!(result.is_ok());
                break;
            }
            _ => {}
        }
    }
    assert_eq!(asks, 1);
    let state = until(&jobs, |s| s.current.is_none());
    assert_eq!(state.outcome, Some(Outcome::Completed));
    assert_eq!(fs::read(p.join("selected.txt")).unwrap(), b"old");
    assert!(p.join("other.txt").is_file());
    assert!(!host
        .request
        .lock()
        .unwrap()
        .as_ref()
        .unwrap()
        .parent()
        .unwrap()
        .exists());
}

#[test]
fn submissions_wait_for_their_own_ack_even_if_refused_or_stale() {
    let jobs = service();
    jobs.block_queue(true);
    let r = extraction(vec!["blocked.zip".into()], "unused".into());
    jobs.start_now(r.clone());
    jobs.submit(r);
    jobs.retry(99, None);
    jobs.password(99, None);
    for ack in 0..=4 {
        assert_eq!(jobs.phase(), Phase::Submitted);
        let s = until(&jobs, |_| true);
        assert_eq!(s.acknowledged, ack);
        assert_eq!(s.phase(), Phase::Idle);
        assert_eq!(s.queue.waiting.len(), usize::from(ack >= 2));
        assert_eq!(s.run, 0);
    }
    assert_eq!(jobs.phase(), Phase::Idle);
    jobs.shutdown();
    jobs.retry(0, None);
    assert_eq!(jobs.phase(), Phase::Idle);
}

#[test]
fn rejected_input_never_enters_running() {
    let d = tempfile::tempdir().unwrap();
    let path = d.path().join("plain.txt");
    fs::write(&path, b"not an archive").unwrap();
    let jobs = service();
    jobs.submit(extraction(vec![path], d.path().to_owned()));
    assert_eq!(jobs.phase(), Phase::Submitted);
    assert!(matches!(next(&jobs), Notice::Rejected(_)));
    let final_state = until(&jobs, |_| true);
    assert_eq!(final_state.run, 0);
    assert_eq!(final_state.outcome, Some(Outcome::Rejected));
    assert_eq!(jobs.phase(), Phase::Idle);
}

#[test]
fn authorization_is_not_running_and_exposes_no_progress_on_denial() {
    let host = Arc::new(TestHost {
        outcome: Some(Err(1223)),
        ..Default::default()
    });
    let jobs = Tasks::new(host, Arc::new(|| {}));
    let mut r = extraction(vec!["private.zip".into()], "unused".into());
    r.elevated = true;
    jobs.start_now(r);
    assert_eq!(jobs.phase(), Phase::Submitted);
    let state = until(&jobs, |_| true);
    assert!(state.current.is_some() && state.progress.is_none());
    assert_eq!(state.phase(), Phase::Authorizing);
    assert_eq!(jobs.phase(), Phase::Authorizing);
    assert!(matches!(next(&jobs), Notice::Rejected(_)));
    let state = until(&jobs, |_| true);
    assert_eq!(state.outcome, Some(Outcome::Rejected));
    assert_eq!(jobs.phase(), Phase::Idle);
}

#[test]
fn cancelling_password_prompt_unblocks_future_requests() {
    let d = tempfile::tempdir().unwrap();
    let p = d.path();
    let src = p.join("private.zip");
    archive(&src, "pw");
    let jobs = service();
    let r = extraction(vec![src], p.join("output"));
    jobs.submit(r.clone());
    let s = until(&jobs, |s| s.needs_password);
    assert_eq!(jobs.phase(), Phase::AwaitingPassword);
    jobs.password(s.run, None);
    until(&jobs, |s| !s.needs_password);
    assert_eq!(jobs.phase(), Phase::Idle);
    jobs.start_now(r.with_password("pw".into()));
    assert_eq!(jobs.phase(), Phase::Submitted);
    assert!(matches!(next(&jobs), Notice::Started(_)));
    assert_eq!(jobs.phase(), Phase::Running);
    let end = until(&jobs, |s| s.current.is_none());
    assert_eq!(end.outcome, Some(Outcome::Completed));
    assert_eq!(jobs.phase(), Phase::Idle);
    assert_eq!(
        fs::read(p.join("output/selected.txt")).unwrap(),
        b"selected.txt"
    );
}

#[test]
fn compression_and_verify_publish_real_progress_only_after_start() {
    let d = tempfile::tempdir().unwrap();
    let p = d.path();
    let src = p.join("quick.txt");
    fs::write(&src, b"quick compression and verify").unwrap();
    let mut r = extraction(vec![src], p.to_owned());
    r.opts.mode = Mode::Compress;
    r.opts.out_name = Some("quick.zip".into());
    let jobs = service();
    jobs.submit(r);
    for mode in [Mode::Compress, Mode::Verify] {
        assert_eq!(jobs.phase(), Phase::Submitted);
        let Notice::Started(start) = next(&jobs) else {
            panic!("expected task start")
        };
        assert_eq!(start.current.mode, mode);
        assert_eq!(jobs.phase(), Phase::Running);
        let running = until(&jobs, |_| true);
        assert_eq!(running.phase(), Phase::Running);
        assert!(running
            .progress
            .unwrap()
            .key()
            .ptr_eq(&start.progress.key()));
        let end = until(&jobs, |s| s.current.is_none());
        assert_eq!(end.outcome, Some(Outcome::Completed));
        assert_eq!(jobs.phase(), Phase::Idle);
        if mode == Mode::Compress {
            let path = p.join("quick.zip");
            let mut zip = zip::ZipArchive::new(fs::File::open(&path).unwrap()).unwrap();
            assert_eq!(
                std::io::read_to_string(zip.by_index(0).unwrap()).unwrap(),
                "quick compression and verify"
            );
            let mut check = extraction(vec![path], p.to_owned());
            check.opts.mode = Mode::Verify;
            jobs.start_now(check);
        }
    }
}
