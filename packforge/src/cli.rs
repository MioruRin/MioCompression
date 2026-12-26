//! 命令行入口：所有「带参数启动、干完就退出」的路径都在这里。
//!
//! `main` 只问一句 [`handle`]：返回 `true` 表示这是命令行任务、已经处理完，不要再开窗口。
//! 解析用游标逐个取值，而不是一串 `args().any(..)`——那样每个开关都得把参数表再扫一遍，
//! 加新参数时还要在好几处同步。

use std::path::{Path, PathBuf};

/// 把一组 `(路径, 是否目录)` 打印出来（诊断用）
fn usage_extract() {
    eprintln!("用法: MioCompression.exe --extract <归档路径> [-o 目标目录] [-p 密码] [--skip]");
    eprintln!("      --skip  同名文件跳过（默认覆盖）");
}

fn help_text() -> String {
    format!(
        "MioCompression {}\n\
         \n\
         用法:\n\
         \x20 MioCompression.exe                          打开图形界面\n\
         \x20 MioCompression.exe <归档|文件...>           打开并预览 / 解压\n\
         \n\
         压缩与解压:\n\
         \x20 --extract <归档> [-o 目录] [-p 密码] [--skip]  解压，可重复多组\n\
         \x20 --list <归档> [-p 密码]                       列出归档内容\n\
         \x20 --selftest                                    算法与引擎自检\n\
         \x20 --jobtest                                     任务编排自检\n\
         \x20 --algorithms                                  校验自定义算法配置\n\
         \n\
         系统集成:\n\
         \x20 --register [--no-icons]                       注册文件关联与右键菜单\n\
         \x20 --unregister                                 移除全部关联与菜单\n\
         \x20 --menu-install / --menu-uninstall            只安装 / 卸载右键菜单\n\
         \n\
         维护:\n\
         \x20 --make-icons <目录>                           生成归档格式图标\n\
         \x20 --extract-job <作业> --report <状态>          内部提权任务，不面向用户\n\
         \x20 -h, --help                                     显示本帮助\n\
         \x20 -V, --version                                  显示版本号\n\
         \n\
         退出码: 0 成功；1 运行失败或被取消；2 参数缺失\n",
        env!("CARGO_PKG_VERSION")
    )
}

fn worker_paths(items: &[(String, Option<String>)]) -> Option<(&Path, &Path)> {
    let [(command, Some(job)), (flag, Some(report))] = items else {
        return None;
    };
    let (job, report) = (Path::new(job), Path::new(report));
    (command == "--extract-job"
        && flag == "--report"
        && !job.as_os_str().is_empty()
        && !report.as_os_str().is_empty()
        && job != report)
        .then_some((job, report))
}

pub fn handle() -> bool {
    let argv: Vec<String> = std::env::args().collect();
    if argv.iter().any(|a| a == "--help" || a == "-h") {
        print!("{}", help_text());
        return true;
    }
    if argv.iter().any(|a| a == "--version" || a == "-V") {
        println!("MioCompression {}", env!("CARGO_PKG_VERSION"));
        return true;
    }
    if argv.iter().any(|a| a == "--algorithms") {
        let set = crate::engine::custom::load();
        if let Some(p) = crate::engine::custom::config_path() {
            println!("配置文件：{}", p.display());
        }
        for a in &set.algos {
            println!(
                "  {:<14} {:<20} .{:<10} 等级 {}-{}  {}",
                a.id,
                a.label,
                a.ext,
                a.level_min,
                a.level_max,
                if a.enabled { "启用" } else { "停用" }
            );
        }
        if set.algos.is_empty() && set.errors.is_empty() {
            println!("没有自定义算法（可选创建 algorithms.cfg，格式见 docs/CONFIG.md）");
        }
        for e in &set.errors {
            eprintln!("✖ {e}");
        }
        if !set.errors.is_empty() {
            std::process::exit(1);
        }
        return true;
    }
    // 开关 → 是否带一个值
    let valued: &[&str] = &[
        "--make-icons",
        "--list",
        "--extract",
        "--extract-job",
        "--report",
        "-o",
        "-p",
    ];
    // 切成 (开关或位置参数, 后面紧跟的值) 序列
    let mut items: Vec<(String, Option<String>)> = Vec::new();
    let mut i = 1;
    while i < argv.len() {
        let a = argv[i].clone();
        if valued.contains(&a.as_str()) {
            let v = argv.get(i + 1).cloned();
            let step = if v.is_some() { 2 } else { 1 };
            items.push((a, v));
            i += step;
        } else {
            items.push((a, None));
            i += 1;
        }
    }

    // A worker invocation is exclusive. Never interpret the value of -o,
    // -p or another option as a report path, or process unrelated commands.
    if items
        .iter()
        .any(|(k, _)| matches!(k.as_str(), "--extract-job" | "--report"))
    {
        let Some((job, report)) = worker_paths(&items) else {
            eprintln!("用法: MioCompression.exe --extract-job <作业文件> --report <状态文件>");
            std::process::exit(2);
        };
        if !crate::engine::elevate::run_job_file(job, report) {
            std::process::exit(1);
        }
        return true;
    }

    // 生成归档格式图标：--make-icons <输出目录>
    if let Some((_, out)) = items.iter().find(|(k, _)| k == "--make-icons") {
        let out = out.clone().unwrap_or_else(|| ".".into());
        if let Err(e) = crate::icons::run(Path::new(&out)) {
            eprintln!("生成图标失败：{e}");
            std::process::exit(1);
        }
        return true;
    }

    // 文件关联：--register [--no-icons] / --unregister
    if items.iter().any(|(k, _)| k == "--register") {
        let paint = !items.iter().any(|(k, _)| k == "--no-icons");
        match crate::assoc::register(paint) {
            Ok(n) => {
                println!("已注册 {n} 种格式的文件关联");
                println!("  图标目录：{}", crate::assoc::icon_dir().display());
                println!("  提示：Windows 不允许程序静默修改默认打开方式；");
                println!("        如需把某类文件真正交给我们，请在「设置 → 默认应用」里指定。");
            }
            Err(e) => {
                eprintln!("注册失败：{e:#}");
                std::process::exit(1);
            }
        }
        return true;
    }
    if items.iter().any(|(k, _)| k == "--unregister") {
        match crate::assoc::unregister() {
            Ok(()) => println!("已移除全部 MioCompression 关联与右键菜单项"),
            Err(e) => {
                eprintln!("移除失败：{e:#}");
                std::process::exit(1);
            }
        }
        return true;
    }

    // 右键菜单稀疏包的安装/卸载（界面里也有同样的按钮，这里是给脚本和排查用的）
    for (flag, install) in [("--menu-install", true), ("--menu-uninstall", false)] {
        if items.iter().any(|(k, _)| k == flag) {
            let r = if install {
                crate::menu::install()
            } else {
                // 脚本 / 卸载器要等到包真的退掉才算完成，这里同步等结果
                crate::menu::uninstall_blocking()
            };
            match r {
                Ok(m) => println!("{m}"),
                Err(e) => {
                    eprintln!("{}失败：{e:#}", if install { "安装" } else { "卸载" });
                    std::process::exit(1);
                }
            }
            return true;
        }
    }

    if items.iter().any(|(k, _)| k == "--selftest") {
        if !crate::engine::selftest::run() {
            std::process::exit(1);
        }
        return true;
    }
    if items.iter().any(|(k, _)| k == "--jobtest") {
        if !crate::engine::selftest::run_job_test() {
            std::process::exit(1);
        }
        return true;
    }

    // 列出归档内容：--list <归档> [-p 密码]。所有格式走同一条预览读取路径。
    if let Some(i) = items.iter().position(|(k, _)| k == "--list") {
        if let Some(src) = items[i].1.clone() {
            let pw = items
                .iter()
                .find(|(k, _)| k == "-p")
                .and_then(|(_, v)| v.clone());
            // The GUI summary is capped. Stream ZIP records directly for CLI consumers.
            if crate::preview::visit_zip_if_supported(Path::new(&src), None, |it| {
                println!(
                    "{} {:>12}  {}",
                    if it.is_dir { "d" } else { "-" },
                    it.size,
                    it.name
                );
                true
            }) {
                return true;
            }
            match crate::preview::load_pw(Path::new(&src), pw.as_deref()) {
                crate::preview::Preview::List { items, .. } => {
                    for it in &items {
                        println!(
                            "{} {:>12}  {}",
                            if it.is_dir { "d" } else { "-" },
                            it.size,
                            it.name
                        );
                    }
                }
                crate::preview::Preview::Info { lines, note } => {
                    for (k, v) in lines {
                        println!("{k}: {v}");
                    }
                    if !note.is_empty() {
                        println!("{note}");
                    }
                }
                crate::preview::Preview::Locked { wrong } => {
                    if wrong {
                        eprintln!("✖ 密码不对，无法读取目录");
                    } else {
                        eprintln!("✖ 目录已加密，请用 -p <密码> 提供密码");
                    }
                    std::process::exit(1);
                }
                crate::preview::Preview::Failed(e) => {
                    eprintln!("✖ {e}");
                    std::process::exit(1);
                }
            }
            return true;
        }
    }

    // 命令行解压：--extract <归档> [-o 目录] [-p 密码] [--skip]，可重复多组
    let groups: Vec<usize> = items
        .iter()
        .enumerate()
        .filter(|(_, (k, _))| k == "--extract")
        .map(|(i, _)| i)
        .collect();
    if !groups.is_empty() {
        for (n, &start) in groups.iter().enumerate() {
            let end = groups.get(n + 1).copied().unwrap_or(items.len());
            let Some(src) = items[start].1.clone() else {
                usage_extract();
                std::process::exit(2);
            };
            let get = |flag: &str| {
                items[start + 1..end]
                    .iter()
                    .find(|(k, _)| k == flag)
                    .and_then(|(_, v)| v.clone())
            };
            let skip = items[start + 1..end].iter().any(|(k, _)| k == "--skip");
            if !cli_extract(
                Path::new(&src),
                get("-o").as_deref(),
                get("-p").as_deref(),
                skip,
            ) {
                std::process::exit(1);
            }
        }
        return true;
    }
    false
}

/// 命令行解压：走与界面相同的引擎路径。同名冲突按预设策略处理（默认覆盖），
/// 没有界面可以问，不预设就会永远卡在「等待确认」上。
fn cli_extract(src: &Path, out: Option<&str>, pw: Option<&str>, skip: bool) -> bool {
    use crate::engine::job::{start_with, Format, JobOptions, Mode};
    use crate::engine::{algo::Algo, ConflictAct, Conflicts, Event};
    use std::time::{Duration, Instant};

    if !src.exists() {
        eprintln!("找不到文件：{}", src.display());
        return false;
    }
    let out_dir: PathBuf = match out {
        Some(o) => PathBuf::from(o),
        None => src
            .parent()
            .map(|p| p.to_path_buf())
            .unwrap_or_else(|| PathBuf::from(".")),
    };
    let _ = std::fs::create_dir_all(&out_dir);
    let threads = crate::engine::sys::recommended_threads().max(1);

    let size = std::fs::metadata(src).map(|m| m.len()).unwrap_or(0);
    println!("解压 {}", src.display());
    println!(
        "  → {}   归档 {}   线程 {threads}",
        out_dir.display(),
        human(size)
    );

    let opts = JobOptions {
        mode: Mode::Extract,
        format: Format::Csa,
        algo: Algo::Zstd,
        level: 0,
        block_mb: 4,
        sfx_icon: String::new(),
        sfx_title: String::new(),
        sfx_desktop: false,
        codec: 0,
        volume_mb: 0,
        head_encrypt: false,
        solid: true,
        dict_mb: 16,
        threads,
        verify: true,
        inputs: vec![src.to_path_buf()],
        out_dir,
        out_name: None,
        password: pw.map(|s| s.to_string()),
        entries: None,
    };
    let policy = if skip {
        ConflictAct::Skip
    } else {
        ConflictAct::Overwrite
    };
    let job = start_with(opts, Conflicts::with_policy(policy));
    let prog = job.prog.clone();
    let t0 = Instant::now();
    let mut last = Instant::now();
    let res = loop {
        match job.rx.recv_timeout(Duration::from_millis(400)) {
            Ok(Event::Log(m)) => println!("{m}"),
            Ok(Event::Finished(r)) => break Some(r),
            Err(std::sync::mpsc::RecvTimeoutError::Timeout) => {
                if last.elapsed().as_millis() >= 900 && prog.total() > 0 {
                    last = Instant::now();
                    println!(
                        "  {:>3.0}%  {}  {}/s  {}",
                        prog.ratio() * 100.0,
                        prog.phase(),
                        human(prog.speed() as u64),
                        human(prog.done())
                    );
                }
            }
            Err(std::sync::mpsc::RecvTimeoutError::Disconnected) => break None,
        }
    };
    match res {
        Some(Ok(s)) => {
            println!(
                "✔ 完成：{} 个文件，{}，耗时 {:.2}s",
                s.files,
                human(s.out_bytes),
                t0.elapsed().as_secs_f64()
            );
            true
        }
        Some(Err(e)) => {
            eprintln!("✖ 失败：{e}");
            false
        }
        None => {
            eprintln!("✖ 任务通道意外断开");
            false
        }
    }
}

fn human(n: u64) -> String {
    const U: [&str; 5] = ["B", "KiB", "MiB", "GiB", "TiB"];
    let mut v = n as f64;
    let mut i = 0;
    while v >= 1024.0 && i < U.len() - 1 {
        v /= 1024.0;
        i += 1;
    }
    if i == 0 {
        format!("{n} B")
    } else {
        format!("{v:.2} {}", U[i])
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn worker_rejects_non_report_destinations_and_mixed_commands() {
        let job = ("--extract-job".to_owned(), Some("a.job".to_owned()));
        let report = ("--report".to_owned(), Some("r.state".to_owned()));
        assert!(worker_paths(&[job.clone(), report.clone()]).is_some());
        for bad in [
            ("-o", "target"),
            ("-p", "secret"),
            ("--report", "a.job"),
            ("--report", ""),
        ] {
            assert!(worker_paths(&[job.clone(), (bad.0.into(), Some(bad.1.into()))]).is_none());
        }
        assert!(worker_paths(&[job, report, ("--register".into(), None)]).is_none());
    }

    /// 帮助里必须能找到每个对外开关，避免加了参数忘了写文档。
    #[test]
    fn help_covers_all_switches() {
        let h = help_text();
        for f in [
            "--extract",
            "--list",
            "--selftest",
            "--jobtest",
            "--algorithms",
            "--register",
            "--unregister",
            "--menu-install",
            "--menu-uninstall",
            "--make-icons",
            "--extract-job",
            "--help",
            "--version",
        ] {
            assert!(h.contains(f), "帮助缺少 {f}");
        }
        assert!(h.contains(env!("CARGO_PKG_VERSION")));
    }
}
