# MioCompression 界面与操作接口

本页是工程索引。所有新增功能与页面以 [R12 长期设计基准](UI-SPEC.md) 为准。尺寸、色值、时序和验收条件集中维护在规范及对应共享实现中。页面只提交目标状态和用户意图，跨窗口的反馈、时序、重排和中断策略由统一接口提供。

从 [widgets.rs](../packforge/src/widgets.rs) 查控件，从 [commands.rs](../packforge/src/app/commands.rs) 查主窗口操作。可执行程序之间共用的基础控件在 [MioUI 设计组件](../packforge/vendor/mioui/src/design)，不依赖主程序的引擎或用户配置。

## MioUI 接口与来源

- [Windows 交付与实测](WINDOWS-R3.md)记录文件拖放、任务收尾、Shell 选择、文件关联及自解压构建的回归范围。

- 产品只引入[选定的桌面文件](../packaging/mioui-desktop.inputs)。主程序选择插图、列表重排、滑块以及文件拖放和窗口材质。自解压只启用基础桌面与原生绘制，保留窗口、字体、外观、输入法、剪贴板等基础服务。两者分别构建，避免功能合并。


- [当前边界和验证记录](ARCHITECTURE-V3.md)按入口列出调用关系。主窗与任务共用 [Screen](../packforge/src/app/boundary.rs)，归档使用 [ArchiveScreen](../packforge/src/app/previewwin/access.rs)，文件工具使用 [ToolScreen](../packforge/src/app/tools.rs)，自解压使用 [Panel](../packforge/sfx/src/workflow.rs)。[队列](../packforge/src/services/queue.rs)只按稳定标识处理 `QueueIntent`。密码库行只提供备注、使用次数、临时标识与显式查看的内容。
- [桌面宿主](../packforge/vendor/mioui/src/desktop.rs)接收系统事件。窗口操作、输入法和拖入由 Windows 扩展转换，归档拖出通过单项 `FileDrag` 服务发送。扩展只接触已准备好的文件，取消、重试和文件寿命由业务层处理。

- [职责边界与接入约定](MioUI%20职责边界与接入约定.md)规定 UI、操作控制器、业务后端和独立扩展的依赖方向。[架构对照](ARCHITECTURE.md)列出迁移清单与验证办法。主程序通过 `Command`、`TaskIntent`、`FileIntent`、归档 `Action`、`ToolIntent` 和系统集成 `Changes` 提交意图。自解压通过 `workflow::Intent` 提交，业务状态以回执为准。
- [通用扩展契约](../packforge/vendor/mioui/src/extensions.rs)支持按类型注册、查找、替换、移除。复制使用 `request_copy` 与 `take_copy_result` 配对，行内按钮用 `copy_acknowledged`。产品专用服务见 [mio-platform](../packforge/platform/src/lib.rs) 和[主程序端口](../packforge/src/platform.rs)。

- [迁移计划与验收记录](MIOUI-MIGRATION.md)跟踪跨窗口回归。独立库位于同级 `../MioUI`。在产品根目录运行 `./packaging/sync-mioui.ps1` 同步构建所需源码，加 `-Check` 只校验。产品和自解压锁定同一份 [0.1.0 快照](../packforge/vendor/mioui/Cargo.toml)，快照不单独编辑。
- [Context](../packforge/vendor/mioui/src/context.rs) 管理输入、焦点和按需唤醒，`set_frame_rate` 设置刷新上限。[绘制接口](../packforge/vendor/mioui/src/render.rs) 提供硬件加速、设备、回退策略与帧统计。[共享入口](../packforge/platform/src/lib.rs)为主程序和自解压统一向[桌面宿主](../packforge/vendor/mioui/src/desktop.rs)注入[可选的 Windows 适配](../packforge/vendor/mioui/src/raster.rs)。截图文件由 [capture.rs](../packforge/shared/capture.rs) 写入。
- 仅测宽调用 [Painter::text_width](../packforge/vendor/mioui/src/paint.rs)。需要绘字或逐字定位时保留实际排版。窗口图标通过 [app_icon](../packforge/src/app/taskwin.rs) 共享。
- [归档管理](../packforge/src/app/previewwin.rs) 和[已成功结束的任务](../packforge/src/app/taskwin.rs)在内容稳定后调用 `Context::retain_viewport`。主题、动画偏好、任务身份和行版本由应用判断。输入、系统通知、定时器和设备恢复由 MioUI 判断。异步回执、冲突、关窗确认和未完成的任务继续执行回调。
- [性能与引擎](../packforge/src/app/view/engine_page.rs) 使用 `preference_menu`。加速与显卡下次启动生效，帧率变更即时生效。外观通知经系统事件失效。
- [Feedback](../packforge/vendor/mioui/src/design/feedback.rs) 接收控件响应或稳定区域键，`SurfaceRole` 选取预览、列表项、命令、页签与模式。主窗和[归档文件](../packforge/src/app/previewwin/selection.rs)使用同一套选中和悬停绘制。行内按钮、菜单选项、导航指示分别复用共享反馈函数。
- [材质策略](../packforge/src/material.rs) 结合 `window_material`、系统效果和自定义侧栏色决定实际背景。[Windows 适配](../packforge/vendor/mioui/extensions/windows/src/material.rs) 仅接收有效的本窗口句柄与材质意图。在 [window_host.rs](../packforge/src/app/window_host.rs) 应用和缓存系统结果。

- [表面高度和间距](../packforge/vendor/mioui/src/design/elevation.rs) 统一决定面色、边缘、光照和底栏空隙。窗口先划出共同内容区再分栏，页面只选择角色和密度。
- [分层指令](../packforge/vendor/mioui/src/render.rs) 由宿主声明能力，页面、菜单、弹窗与提示使用同一时长和减少动画规则。Windows 适配进行独立合成。布局、滚动、输入和任务进度按需更新。
- [静态绘制](../packforge/vendor/mioui/src/paint.rs) 用于页面外壳、分区装饰、非敏感插图、指标卡及固定表格行。只把公开、可完整枚举依赖的内容放进共享指令缓存。设备缓存位于 [Resources](../packforge/vendor/mioui/src/raster/resources.rs)。
- [控件失效与局部复用](../packforge/vendor/mioui/src/retain.rs) 分开布局、外观和合成更新。导航、工作区清单、设置、归档与任务行按视图使用 `DisplayCache`。文件名只在对应显示作用域短期保留。离开页面、清单移除、任务窗口关闭或归档替换时释放相关缓存。输入、密码、预览正文和日志不接入。列表重排复用 [design::flow](../packforge/vendor/mioui/src/design/flow.rs)，产品只提交可见身份、索引和总数。
- [阶段统计](../packforge/vendor/mioui/src/profile.rs) 在 `packforge` 通过 `--features profiling,console` 启用。用 [render_probe.py](shots/render_probe.py) 的 `--suite` 分析调用次数。计时对照使用 `--features shot,console` 重新构建，带 `--compare`、`--exe` 和 `--repeat 3` 交替测量两个可执行文件。正式安装包关闭这两种探针。

## 页面结构

| 区域 | 入口 | 负责的工作 |
| --- | --- | --- |
| 窗口与导航 | `app/paint.rs`、`app/view/desk/navigation.rs` | 窗口操作、导航项、数量提示、设置分页、快捷键说明 |
| 压缩和解压 | `app/view/desk.rs` | 组合工作区和资源管理器快捷窗口，分配清单、表单、底栏空间 |
| 文件清单 | `app/view/desk/files.rs`、`archive.rs` | 添加、选择、移除、内嵌归档浏览和按项解压 |
| 参数与输出 | `app/view/desk/parameters.rs`、`parameters/advanced.rs`、`output.rs` | 组合格式、保存位置、加密、分卷和启动动作 |
| 归档管理 | `app/previewwin.rs` | 目录树、文件表格、搜索、预览、暂存和写回 |
| 任务队列 | `services/queue.rs`、`services/tasks.rs`、`app/job.rs` | 查看进度、调整等待顺序、暂缓与继续、重试失败项 |
| 文件工具 | `services/tools.rs`、`app/tools.rs`、`app/tools/panel.rs` | 后台任务、选择文件、哈希、清单、转换和分卷合并 |
| 密码库 | `app/view/vault.rs` | 备注搜索、单项显示、填入、编辑和确认删除 |
| 设置 | `app/view/desk/navigation.rs`、`app/view/engine_page.rs`、`app/view/about.rs` | 五个横向页签、常规偏好、快捷键、性能与引擎、关于 |
| 外观 | `app/view/appearance.rs`、`appearance/picker.rs` | 模式和文件图标预览、系统强调色、动效偏好、自定义配色 |
| 系统集成 | `app/view/integrate.rs`、`app/integrate.rs`、`services/integration.rs`、`assoc.rs`、`icons.rs` | 分组网格、注册与默认打开方式、关联任务队列、图标切换与失败处理 |
| 独立自解压 | `sfx/src/view.rs`、`fields.rs`、`job.rs`、`unpack.rs` | 显示与绑定、状态与取消、解压与冲突处理 |

主程序路径相对 `packforge/src`，独立自解压路径相对 `packforge`。

## 从操作到任务

1. 鼠标、快捷键和清单工具栏调用 `App::dispatch`。快捷键列表由 `Command::shortcuts` 生成。输入框、弹层和对话框优先处理按键。长按按键不会重复提交任务。
2. `app/picker.rs` 集中管理 `PendingPick`、窗口归属、异步对话框及返回值。选择器只发出请求，结果在 `apply_pick` 分发。
3. `app/inputs.rs` 维护输入、体积和分卷缓存。`inputs/selection.rs` 维护选择锚点、范围选择和最近十次移除。压缩与解压独立保存清单及撤销记录，撤销只改内存清单。
4. `App::start_blocker` 决定启动按钮和快捷键能否执行。输出预览使用 `app/destination.rs::destination` 和任务实际使用的输出目录。多选只影响清单编辑，开始任务会处理本页全部输入。
5. 归档窗口使用 `previewwin/actions.rs::Action` 分发工具栏、右键菜单和键盘操作。`selection.rs` 统一普通列表与搜索结果的多选。写回前可以撤销暂存，关闭窗口时会确认未应用的改动。
6. 自解压器的 `Job` 接收进度和明确的结果类型。校验与解压阶段支持取消，开始最终保存后不再发出取消请求。只有解压成功才显示打开输出文件夹的入口。
7. 外观页的 `preview_card` 复用实际图标帧。选择归档图标由 `queue_assoc` 提交 `Op::FileIcons`，登记、修改、失败恢复与通知由关联层负责。资源见[四套图标](../packforge/res/file-icons/)，偏好见[配置文件](CONFIG.md)。预览绘制不得写入系统关联。

任务控制器通过 `Tasks::phase()` 读取提交、等待授权、运行和等待密码状态。`busy()` 保护同一快捷入口和关窗，`running()` 只驱动已启动任务的呈现。运行编号用于任务操作，请求编号只用于确认提交，两者不可混用。密码弹窗在所属窗口消费 Esc，通过 `dismiss_task_prompt` 通知服务。

## 共享控件

主程序通过 `crate::widgets` 使用下列接口。模块文件位于 `packforge/src/widgets`。

| 模块 | 主要接口 |
| --- | --- |
| `buttons` | `primary_action`、`button`、`toolbar_action`、`quiet_action`、`inline_link`、`focus_ring` |
| `fields`、`slider` | `line_edit`、`password_field`、`search_field`、`integer_field`、`numeric_slider`、`switch_row`、`check` |
| `surface` | `sheet`、`pane`、`DeskLayout`、`paint_sheet`、`rail_margin` |
| `navigation` | `NavRail`、`RailRole`、`segmented_choice`、`page_tabs`、`archive_tab` |
| `hierarchy`、`menus` | `tree_item`、`breadcrumbs`、`choice`、`grouped_choice`、`show_dropdown`、`menu_item`、`popup_menu` |
| `files`、`drop_zone` | `file_head`、`file_cells`、`file_action`、`source_label`、`empty_input`、`empty_action`、`drop_target` |
| `rows` | `Row`、`form_gutters`、`preference`、`preference_divider`、`row_divider` |
| `layout` 的页面与表单 | `page_column`、`RightSplitter`、`form_field`、`field_pair`、`field_note`、`action_summary`、`section`、`keycap` |
| `layout` 的显隐 | `disclosure`、`disclosure_with_note`、`collapsible`、`reveal_area`、`follow_reveal` |
| `motion`、`flow` | `PageTransition`、`ThemeTransition`、`stage`、`scroll_stage`、`motion`、`flow`、`refresh_content`、`panel_motion`、`slide_rect`、`transition_height` |
| `toast`、`dialogs` | `Toast::post`、`Toast::show`、`modal_layer`、`dialog`、`confirm_danger` |
| `format`、`progress` | `ellipsize`、`compact_filename`、`human_bytes`、`human_time`、`progress_bar_ex` |
| `design/icons.rs` | `icon`、`animated_icon`，共用 24 格母版 |
| `design/objects.rs`、`design/paper.rs`、`design/recovery.rs` | `object`、`object_row`、`Paper`、`Recovery`。产品用 `widgets::archive_failure` 提供失败文案，归档页处理打开和重读 |

主程序和自解压共用 [motion.rs](../packforge/vendor/mioui/src/design/motion.rs) 与 [mod.rs](../packforge/vendor/mioui/src/design/mod.rs)。控件从交互状态取得进度，动态表单调用 `reveal_area`，列表只传可见区稳定键与下标。两套入口由 [build_icons.rs](../packforge/vendor/mioui/build_icons.rs) 编译同一份 [矢量母版](../packforge/vendor/mioui/res/ui.paths)，运行时不依赖图标字体。

- [design/palette.rs](../packforge/vendor/mioui/src/design/palette.rs) 提供基础明暗色板。`src/theme.rs` 负责主程序的主题预设、自定义范围、字体与间距。
- [design/mod.rs](../packforge/vendor/mioui/src/design/mod.rs) 管理圆角、焦点轮廓、箭头、菜单选中底色、菜单键盘导航、进度条、任务标题栏、底栏和开始按钮。主程序与自解压器的常规正文优先使用 Segoe UI 与微软雅黑。独立解压器跟随系统明暗。
- [design/address.rs](../packforge/vendor/mioui/src/design/address.rs) 负责完整路径的编辑、粘贴去引号、失焦整理、Esc 还原和浏览动作。缩略路径仅用于绘制，尽量保留盘符、完整末级目录和文件扩展名。
- `src/layout.rs` 负责绝对定位、裁剪和滚动。`app/previewwin/tree.rs` 决定目录展开状态及键盘移动，绘制由 `TreeNode` 与 `tree_item` 完成。

## 尺寸与交互

新增控件先查[布局规格](UI-SPEC.md#3-排版与布局)、[交互状态](UI-SPEC.md#6-控件与提示)和[运动规则](UI-SPEC.md#8-运动规则)。窗口和内容边界由 `surface.rs` 决定，辅助页统一使用 `CONTENT_WIDTH` 与 `page_column`。行内反馈由 `rows.rs` 计算。列表末尾分隔线与中间分隔线放在同一个间距作用域。

窗口宽度不足 `theme::WIDE_WINDOW` 时导航收为图标栏。压缩和解压保留左右两栏，两栏分别滚动，输出结果和开始动作固定在下方。只允许拖动右侧设置栏分隔线，双击恢复自动宽度。缩小窗口只限制实际显示宽度。

### 新增页签时的接入顺序

1. 在 [view/mod.rs](../packforge/src/app/view/mod.rs) 确认 `begin_page` 的一级导航归属。设置子页共用一个纵向序号。工具模式通过 [tools/panel.rs](../packforge/src/app/tools/panel.rs) 的 `tab_index` 映射到可见索引。
2. 在固定页头通过 `page_tabs` 返回索引。沿用 [desk.rs](../packforge/src/app/view/desk.rs) 的 `settings_content`，先建立共享的 `scroll_stage`，再以页面和页签区分纵向滚动状态。
3. 页内模式用 `segmented_choice`，只有内容区域替换时增加局部 `scroll_stage`。开关和命令不触发页签切换。新增界面状态要有可重现的截图用例与中间帧验证。

### 输入和目录

压缩和解压的空清单把添加按钮放在拖放提示下方，悬停显示快捷键。添加后将操作移到清单上方。文件清单与归档管理按字形宽度缩略长文件名，保留两端以区分扩展名和分卷。

目录树的根节点固定在顶部。点击箭头只改变展开状态，点击名称进入目录。收起某个分支后保留子目录的展开状态。路径栏在一行内显示根与末级，省略号可展开隐藏的上级目录。方向键移动选项，回车确认，Esc 关闭弹层。

## 验证

在仓库根目录执行下列命令。截图使用独立配置目录，自解压截图使用单独的构建目录，避免把截图版嵌入发布程序。

```powershell
cargo test --locked --manifest-path packforge/Cargo.toml --bins
cargo test --locked --manifest-path packforge/Cargo.toml --bins --features shot
cargo test --locked --release --manifest-path packforge/sfx/Cargo.toml
cargo test --locked --manifest-path menu/Cargo.toml
python docs/shots/matrix.py _scratch/review light dark
python docs/shots/sfx.py
```

重点检查窄窗口、列表多选和撤销、长路径、密码与冲突、展开后滚动、写回确认，以及深浅主题下被禁用和获得焦点的控件。目录层级用例为 `pv-tree`、`pv-deep`、`pv-ancestors`。自解压截图使用回环测试生成的普通包和加密包，进度、冲突、完成和失败画面由测试状态驱动。

| 改动位置 | 可直接复用的场景或测试 |
| --- | --- |
| 工作区与导航 | `compress-empty`、`compress-list`、`compress-narrow`、`rail-settings-hover`、`rail-theme-hover`、`open-archive-hover` |
| 页签与菜单 | `settings`、`tools-empty`、`tools-convert`、`menu-format`、`extract-menu`。横向位移与点击区域见 [motion.rs](../packforge/src/widgets/motion.rs) 的 `horizontal_tabs_share_direction_duration_and_hit_bounds` |
| 密码库 | `vault-hover`、`vault-storage`、`vault-storage-empty`、`vault-storage-narrow`、`vault-actions`、`vault-edit` |
| 外观与系统集成 | `appearance`、`appearance-zipper`、`appearance-book`、`appearance-parcel`、`appearance-picker`、`integrate`、`integrate-defaults`、`integrate-narrow` |
| 任务与提示 | `queue-active`、`queue-paused`、`t-run`、`t-password`、`t-conflict`、`t-done`、`t-fail`、`toast-ok`、`toast-error` |

主矩阵在 `docs/shots/` 下解析输出目录，`ONLY` 为场景名子串过滤器。全量检查前确保未设置过滤器。自解压脚本默认写入 `docs/shots/_scratch/sfx/`。以上静态场景不能代替动效检查。在独立进程分别验证正常动画与 `MIO_NOANIM=1`。复核步骤见[验收清单](UI-SPEC.md#104-新增功能与页面的完成条件)。保留[定稿实图](UI-SPEC.md#22-定稿实图)，禁止用待验收输出直接覆盖。
