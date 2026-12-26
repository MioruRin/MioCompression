use super::*;
pub(super) fn drop_overlay(app: &mut Screen, ctx: &mioui::Context, p: &Pal) {
    let hovering = ctx.input(|i| !i.raw.hovered_files.is_empty()) || app.ui().demo_drop;
    let archives = app.hover_archive_actions(ctx);
    let (action, hint) = if app.ui().page == Page::Tools {
        ("松开选择工具输入文件", "将在当前工具中替换已选文件")
    } else if app.ui().page == Page::Extract {
        ("松开添加到解压列表", "添加后可以浏览归档或选择解压位置")
    } else if archives {
        ("松开选择归档操作", "可以选择解压或再次压缩")
    } else {
        ("松开添加到压缩列表", "确认输出设置后再开始压缩")
    };
    widgets::drop_target(
        ctx,
        p,
        hovering,
        action,
        hint,
        TITLE_H,
        app.ui().page == Page::Extract,
    );
}
