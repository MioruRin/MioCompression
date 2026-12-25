# MioCompression 界面与操作接口

从 [widgets.rs](../packforge/src/widgets.rs) 查控件，从 [commands.rs](../packforge/src/app/commands.rs) 查主窗口操作。可执行程序之间共用的基础控件在 [shared](../packforge/shared)，不依赖主程序的引擎或用户配置。

## 页面结构

| 区域 | 入口 | 负责的工作 |
| --- | --- | --- |
| 窗口与导航 | `app/paint.rs`、`app/view/desk/navigation.rs` | 窗口操作、导航项、数量提示、设置分页、快捷键说明 |
| 压缩和解压 | `app/view/desk.rs` | 组合工作区和资源管理器快捷窗口，分配清单、表单、底栏空间 |
| 文件清单 | `app/view/desk/files.rs`、`archive.rs` | 添加、选择、移除、内嵌归档浏览和按项解压 |
| 参数与输出 | `app/view/desk/parameters.rs`、`parameters/advanced.rs`、`output.rs` | 组合格式、保存位置、加密、分卷和启动动作 |
| 归档管理 | `app/previewwin.rs` | 目录树、文件表格、搜索、预览、暂存和写回 |
| 任务中心 | `app/view/desk/history.rs`、`app/queue.rs` | 排队、历史、失败筛选、恢复参数 |
| 文件工具 | `app/tools.rs`、`app/tools/panel.rs` | 后台任务、选择文件、哈希、清单、转换和分卷合并 |
| 密码库 | `app/view/vault.rs` | 备注搜索、单项显示、填入、编辑和确认删除 |
| 独立自解压 | `sfx/src/view.rs`、`fields.rs`、`job.rs`、`unpack.rs` | 显示与绑定、状态与取消、解压与冲突处理 |

主程序路径相对 `packforge/src`，独立自解压路径相对 `packforge`。

## 从操作到任务

1. 鼠标、快捷键和清单工具栏调用 `App::dispatch`。快捷键列表由 `Command::shortcuts` 生成。输入框、弹层和对话框优先处理按键。长按按键不会重复提交任务。
2. `app/picker.rs` 集中管理 `PendingPick`、窗口归属、异步对话框及返回值。选择器只发出请求，结果在 `apply_pick` 分发。
3. `app/inputs.rs` 维护输入、体积和分卷缓存。`inputs/selection.rs` 维护选择锚点、范围选择和最近十次移除。压缩与解压独立保存清单及撤销记录，撤销只改内存清单。
4. `App::start_blocker` 决定启动按钮和快捷键能否执行。输出预览使用 `view/extract.rs::destination` 和任务实际使用的输出目录。多选只影响清单编辑，开始任务会处理本页全部输入。
5. 归档窗口使用 `previewwin/actions.rs::Action` 分发工具栏、右键菜单和键盘操作。`selection.rs` 统一普通列表与搜索结果的多选。写回前可以撤销暂存，关闭窗口时会确认未应用的改动。
6. 自解压器的 `Job` 接收进度和明确的结果类型。校验与解压阶段支持取消，开始最终保存后不再发出取消请求。只有解压成功才显示打开输出文件夹的入口。

## 共享控件

主程序通过 `crate::widgets` 使用下列接口。模块文件位于 `packforge/src/widgets`。

| 模块 | 主要接口 |
| --- | --- |
| `buttons` | `primary_action`、`button`、`toolbar_action`、`quiet_action`、`inline_link`、`focus_ring` |
| `fields`、`slider` | `line_edit`、`password_field`、`search_field`、`integer_field`、`numeric_slider`、`switch_row`、`check` |
| `navigation` | `nav_item`、`segmented_ex`、`tool_tab`、`archive_tab` |
| `hierarchy`、`menus` | `tree_item`、`breadcrumbs`、`choice`、`show_dropdown`、`menu_item`、`popup_menu` |
| `files`、`drop_zone` | `file_head`、`file_cells`、`file_action`、`drop_zone` |
| `dialogs`、`layout` | `dialog`、`confirm_danger`、`section`、`disclosure`、`collapsible`、`keycap` |
| `format`、`progress`、`motion`、`icons` | 省略文字、进度、悬停与选中动画、图标映射 |

- [shared/palette.rs](../packforge/shared/palette.rs) 提供基础明暗色板。`src/theme.rs` 负责主程序的主题预设、自定义范围、字体与间距。
- [shared/controls.rs](../packforge/shared/controls.rs) 管理圆角、焦点轮廓、箭头、菜单选中底色、菜单键盘导航、进度条、任务标题栏、底栏和开始按钮。独立解压器跟随系统明暗，使用系统中文字体。
- [shared/address.rs](../packforge/shared/address.rs) 负责完整路径的编辑、粘贴去引号、失焦整理、Esc 还原和浏览动作。缩略路径仅用于绘制，尽量保留盘符、完整末级目录和文件扩展名。
- `src/layout.rs` 负责绝对定位、裁剪和滚动。`app/previewwin/tree.rs` 决定目录展开状态及键盘移动，绘制由 `TreeNode` 与 `tree_item` 完成。

## 尺寸与交互

尺寸按逻辑点计算。标准控件圆角 4，外层分组圆角 8，常规输入与下拉框高 32，目录和菜单行高 34。窗口宽度不足 1000 时导航收为图标栏。压缩和解压保留左右两栏，两栏分别滚动，输出结果和开始动作固定在下方。

目录树的根节点固定在顶部。点击箭头只改变展开状态，点击名称进入目录。收起某个分支后保留子目录的展开状态。路径栏在一行内显示根与末级，省略号可展开隐藏的上级目录。方向键移动选项，回车确认，Esc 关闭弹层。

## 验证

在仓库根目录执行下列命令。截图使用独立配置目录，自解压截图使用单独的构建目录，避免把截图版嵌入发布程序。

```powershell
cargo test --locked --manifest-path packforge/Cargo.toml --bins
cargo test --locked --release --manifest-path packforge/sfx/Cargo.toml
python docs/shots/matrix.py review
python docs/shots/sfx.py
```

重点检查窄窗口、列表多选和撤销、长路径、密码与冲突、展开后滚动、写回确认，以及深浅主题下被禁用和获得焦点的控件。目录层级用例为 `pv-tree`、`pv-deep`、`pv-ancestors`。自解压截图使用回环测试生成的普通包和加密包，进度、冲突、完成和失败画面由测试状态驱动。
