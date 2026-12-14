use super::*;
pub(super) fn about(app: &mut App, ui: &mut egui::Ui, p: &Pal) {
    ui.horizontal(|ui| {
        let (r, _) = ui.allocate_exact_size(Vec2::splat(56.), Sense::hover());
        paint_logo(ui.painter(), &app.sys.logo, r);
        ui.add_space(8.);
        ui.vertical(|ui| {
            ui.heading("MioCompression");
            ui.colored_label(
                p.text2,
                format!(
                    "v{}     /     Windows 10 · 11   x64",
                    env!("CARGO_PKG_VERSION")
                ),
            );
        });
    });
    ui.add_space(12.);
    ui.separator();
    for (k,v) in [
        ("压缩输出","ZIP、7z、CSA、TAR 及其压缩变体，另支持 Zstd、Gzip、XZ、Bzip2、LZ4、Brotli 和 Snappy 单文件流。"),
        ("归档管理","打开归档可浏览目录、搜索和解压所选文件。可写的单卷 ZIP、7z 支持暂存修改，应用后写回。"),
        ("完整性","CSA 支持分块 CRC32 校验和整文件 BLAKE3 校验。"),
    ]{
        ui.label(egui::RichText::new(k).size(16.));
        ui.add(egui::Label::new(egui::RichText::new(v).color(p.text2)).wrap());
        ui.add_space(5.);
    }
    ui.separator();
    ui.label(egui::RichText::new("更新与反馈").size(16.));
    widgets::check(ui, p, &mut app.ui.prefs.update_check, "启动时自动检查更新");
    let busy = matches!(app.ui.update, crate::update::State::Checking);
    ui.horizontal_wrapped(|ui| {
        if ui
            .add_enabled(!busy, egui::Button::new("检查更新"))
            .clicked()
        {
            app.start_update(ui.ctx());
        }
        if ui.link("GitHub   /   MioruRin").clicked() {
            crate::update::open_url(crate::update::REPO_URL);
        }
    });
    use crate::update::State;
    match &app.ui.update {
        State::Idle => {}
        State::Checking => {
            ui.colored_label(p.text2, "正在检查…");
        }
        State::Latest => {
            ui.colored_label(p.ok, "已是最新版本");
        }
        State::Newer { tag, url, .. } => {
            if ui.link(format!("下载新版本 {tag}")).clicked() {
                crate::update::open_url(url);
            }
        }
        State::Failed(e) => {
            ui.colored_label(p.warn, format!("检查失败  {e}"));
        }
    }
    ui.collapsing("构建信息", |ui| {
        ui.label("Rust 2021   /   egui 0.31");
        ui.label("zstd · brotli · xz · bzip2 · lz4 · snappy");
    });
}
