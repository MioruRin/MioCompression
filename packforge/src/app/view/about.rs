use super::*;
use egui::RichText as T;
pub(super) fn about(app: &mut App, ui: &mut egui::Ui, p: &Pal) {
    ui.horizontal(|ui| {
        let (r, _) = ui.allocate_exact_size(Vec2::splat(56.), Sense::hover());
        paint_logo(ui.painter(), &app.sys.logo, r);
        ui.add_space(8.);
        ui.vertical(|ui| {
            ui.heading("MioCompression");
            ui.add_space(2.);
            ui.label(
                T::new(format!(
                    "v{}     /     Windows 10 · 11   x64",
                    env!("CARGO_PKG_VERSION")
                ))
                .size(13.)
                .color(p.text2),
            );
        });
    });
    ui.add_space(12.);
    widgets::section(ui, p, |ui| {
        for (k, v) in [
        ("压缩输出", "EXE 自解压、ZIP、7z、CSA、TAR 及其压缩变体，另支持 Zstd、Gzip、XZ、Bzip2、LZ4、Brotli 和 Snappy 单文件流。"),
        ("归档管理", "打开归档可浏览目录、搜索和解压所选文件。可写的单卷 ZIP、7z 支持暂存修改，应用后写回。"),
        ("完整性", "CSA 支持分块 CRC32 校验和整文件 BLAKE3 校验。"),
    ] {
        ui.label(T::new(k).font(theme::semibold(16.)).color(p.text));
        ui.add_space(6.);
        ui.add(egui::Label::new(T::new(v).size(13.5).color(p.text2)).wrap());
        if k!="完整性"{ui.separator();}
    }
    });
    ui.add_space(18.);
    ui.label(
        T::new("更新与反馈")
            .font(theme::semibold(16.))
            .color(p.text),
    );
    ui.add_space(10.);
    widgets::section(ui, p, |ui| {
        widgets::check(ui, p, &mut app.ui.prefs.update_check, "启动时自动检查更新");
        ui.add_space(6.);
        let busy = matches!(app.ui.update, crate::update::State::Checking);
        ui.horizontal_wrapped(|ui| {
            ui.spacing_mut().item_spacing.x = 10.;
            if widgets::button_ex(
                ui,
                p,
                "检查更新",
                None,
                widgets::BtnKind::Secondary,
                !busy,
                32.,
            )
            .clicked()
            {
                app.start_update(ui.ctx());
            }
            if widgets::inline_link(ui, p, "GitHub   /   MioruRin").clicked() {
                crate::update::open_url(crate::update::REPO_URL);
            }
            use crate::update::State;
            // 状态与操作同一行右接，不再单独掉到按钮下面一行。
            let status = match &app.ui.update {
                State::Idle => None,
                State::Checking => Some(("正在检查…".to_string(), p.text3)),
                State::Latest => Some(("已是最新版本".to_string(), p.ok)),
                State::Failed(e) => Some((format!("检查失败  {e}"), p.warn)),
                State::Newer { .. } => None,
            };
            if let Some((s, c)) = status {
                ui.add(egui::Label::new(T::new(s).size(12.5).color(c)).truncate());
            }
            if let State::Newer { tag, url, .. } = &app.ui.update {
                let label = format!("下载新版本 {tag}");
                if widgets::inline_link(ui, p, &label).clicked() {
                    crate::update::open_url(url);
                }
            }
        });
    });
    ui.add_space(12.);
    egui::CollapsingHeader::new("构建信息").show(ui, |ui| {
        ui.spacing_mut().item_spacing.y = 6.;
        ui.add_space(4.);
        ui.label(T::new("Rust 2021   /   egui 0.31").size(13.).color(p.text2));
        ui.label(
            T::new("zstd · brotli · xz · bzip2 · lz4 · snappy")
                .size(13.)
                .color(p.text2),
        );
    });
}
