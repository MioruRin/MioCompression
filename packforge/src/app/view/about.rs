use super::*;
use mioui::RichText as T;
pub(super) fn about(app: &mut Screen, ui: &mut mioui::Ui, p: &Pal) {
    let busy = matches!(app.update_state(), crate::update::State::Checking);
    ui.add_space(6.);
    ui.horizontal(|ui| {
        let (r, _) = ui.allocate_exact_size(Vec2::splat(68.), Sense::hover());
        paint_logo(ui.painter(), app.logo(), r);
        ui.add_space(theme::GAP_2);
        ui.vertical(|ui| {
            ui.spacing_mut().item_spacing.y = 3.;
            widgets::heading(ui, "MioCompression");
            widgets::description(
                ui,
                p,
                format!(
                    "v{}    ·    Windows 10 / 11 x64    ·    MIT License",
                    env!("CARGO_PKG_VERSION")
                ),
            );
        });
        ui.with_layout(mioui::Layout::right_to_left(mioui::Align::Center), |ui| {
            if widgets::button_ex(
                ui,
                p,
                "GitHub 项目主页",
                None,
                widgets::BtnKind::Secondary,
                true,
                theme::CONTROL_H,
            )
            .clicked()
            {
                app.file_intent(crate::app::FileIntent::Project);
            }
        });
    });
    ui.add_space(10.);
    widgets::hairline(ui, p);
    ui.add_space(6.);
    widgets::section_title(ui, p, "版本更新");
    widgets::switch_row(
        ui,
        p,
        &mut app.ui_mut().prefs.update_check,
        "启动时自动检查更新",
    );
    ui.horizontal_wrapped(|ui| {
        ui.spacing_mut().item_spacing.x = 12.;
        if widgets::button_ex(
            ui,
            p,
            "检查更新",
            None,
            widgets::BtnKind::Secondary,
            !busy,
            theme::CONTROL_H,
        )
        .clicked()
        {
            app.task_intent(ui.ctx(), crate::app::TaskIntent::CheckUpdate);
        }
        use crate::update::State;
        // 状态与操作同一行右接，不再单独掉到按钮下面一行。
        let status = match app.update_state() {
            State::Idle => None,
            State::Checking => Some(("正在检查…".to_string(), p.text3)),
            State::Latest => Some(("已是最新版本".to_string(), p.ok)),
            State::Failed(e) => Some((format!("检查失败  {e}"), p.warn)),
            State::Newer { .. } => None,
        };
        if let Some((s, c)) = status {
            ui.add(mioui::Label::new(T::new(s).size(12.).color(c)).truncate());
        }
        if let State::Newer { tag, .. } = app.update_state() {
            let label = format!("下载新版本 {tag}");
            if widgets::inline_link(ui, p, &label).clicked() {
                app.file_intent(crate::app::FileIntent::Release);
            }
        }
    });
    ui.add_space(10.);
    widgets::hairline(ui, p);
    ui.add_space(6.);
    widgets::section_title(ui, p, "归档与校验");
    for (ic, label, detail) in [
        (
            Ic::Zip,
            "创建归档",
            "ZIP、7z、CSA、TAR 系列、EXE 自解压程序",
        ),
        (
            Ic::File,
            "单文件流",
            "Zstd、Gzip、XZ、Bzip2、LZ4、Brotli、Snappy",
        ),
        (
            Ic::Folder,
            "归档管理",
            "浏览、搜索和提取文件，可写的单卷 ZIP 与 7z 支持暂存修改并写回",
        ),
        (Ic::Doc, "完整性", "CSA 支持分块 CRC32 与整文件 BLAKE3 校验"),
    ] {
        ui.horizontal(|ui| {
            let (rect, _) = ui.allocate_exact_size(mioui::vec2(116., 32.), Sense::hover());
            widgets::object(
                ui.painter(),
                p,
                rect.left_center() + mioui::vec2(12., 0.),
                22.,
                ic,
            );
            ui.painter().text(
                rect.left_center() + mioui::vec2(34., 0.),
                Align2::LEFT_CENTER,
                label,
                theme::semibold(13.),
                p.text,
            );
            ui.add(mioui::Label::new(T::new(detail).font(theme::ui(13.)).color(p.text2)).wrap());
        });
    }
    ui.add_space(6.);
    widgets::hairline(ui, p);
    widgets::collapsible(ui, p, "构建与许可", |ui| {
        ui.label(
            T::new("MIT License    ·    © 2026 MioruRin")
                .size(13.)
                .color(p.text2),
        );
        ui.spacing_mut().item_spacing.y = 6.;
        ui.add_space(8.);
        ui.label(
            T::new("Rust 2021   /   mioui 0.31")
                .size(13.)
                .color(p.text2),
        );
        ui.label(
            T::new("zstd · brotli · xz · bzip2 · lz4 · snappy")
                .size(13.)
                .color(p.text2),
        );
    });
}
