# MioCompression 界面设计约定

本约定长期适用于主窗口、快捷窗口、任务中心、归档管理、设置页和弹窗。新增或修改控件时优先复用 [theme.rs](../packforge/src/theme.rs)、[widgets.rs](../packforge/src/widgets.rs) 与 [layout.rs](../packforge/src/layout.rs)。如需变更通用规格，同步修改共享实现、本文件与回归测试。

## 视觉识别与操作层级

保留编号、等宽英文标识、短下划线、点阵拖放区、四角定位线、方形滑块与统一直角（`theme::RADIUS = 0`）。暖灰和樱粉共用布局，颜色从 Pal 获取。明暗切换不改变控件尺寸。

| 层级 | 表现 | 典型用途 |
| --- | --- | --- |
| 主操作 | 一个操作区只突出一个当前目标，强调色实底、对比文字 | 开始压缩、开始解压、执行工具 |
| 次操作 | 文字或图标加文字，平时无底无框，悬停轻反馈 | 浏览、添加、校验、重试、取消、复制 |
| 辅助操作 | 紧邻对象的图标或菜单，纯图标提供悬停说明 | 打开目录、显示密码、侧栏开关、预设 |
| 危险操作 | 明确写出动作和范围，确认时突出风险 | 清空记录、覆盖、移除关联 |
| 状态和说明 | 当前值靠近控件，错误同时给出文字，详细解释放在悬停提示中 | 大小范围、失败原因、内存估算 |

文件工具用一排图标和名称，只展开选中的表单。任务中心先展示当前任务和队列，再展示工具与历史。列表中文件名靠左，状态和操作靠右，长内容截断并提供完整提示。

## 控件规格

尺寸均为逻辑点，按系统 DPI 缩放。实际值以共享常量为准。

| 项目 | 规格 |
| --- | --- |
| 文字 | 页面标题 21，分组 16，正文 14，辅助信息 12–13，编号 11 等宽 |
| 间距 | 4 点阶梯 `GAP_1..GAP_6` = 4 / 8 / 12 / 16 / 24：控件内 4、同组 8、组内段 12、组间 16、大段 24。表单横向 FIELD_GAP 12、纵向统一 `GAP_2` 8，字段组之间 `group_gap()` 补到 `GAP_4` 16，独立分组 GROUP_GAP 16。主窗口与归档管理左右内边距统一 `PAGE_INSET = 18`。标签、单位与输入框一起换行 |
| 形状 | `RADIUS` 0，即按钮、输入框、下拉、菜单、页签、卡片、弹窗、开关一律直角，细边框 1。禁止另写 3 / 5 / 6 / 7 / 8 / 12 等圆角字面量，统一引用 `theme::RADIUS`；仅头像、Logo 等图形元素可保留圆形。用留白和分隔线区分区域，避免每个命令都有外框 |
| 标准行 | CONTROL_H 32，普通输入内边距 FIELD_PAD 横向 10、纵向 7。内嵌数字框横向 6，分卷框宽 86，滑杆右侧保留宽 32 的只读数字，右对齐。归档管理三栏栏头共用 `CRUMB_H = 48` |
| 按钮 | 四态 `BtnKind::Primary`（实心强调色，semibold 13.5）/ `Secondary`（浅底加描边）/ `Ghost`（无底，悬停轻反馈）/ `Danger`（错误色实底，仅用于确认不可逆操作）。普通操作约 32，主操作 34–44，列表内小操作 30，图标点击区至少 26。按下只改变绘制，不挤动周围布局 |
| 文字层级 | 页面标题 21 semibold、分组 16 semibold、正文 14、表单标签 `field_label` 13 text2、辅助说明 12.5 text3、表格/行内说明 12.5。同一卡片内不混用两套标签字号 |
| 文件表 | 与归档管理列表（`previewwin::table`）同一款式：表头 32 高、`mix(surface, bg, 0.3)` 底，列名 11.5 text3（名称 / 类型 / 大小）；行高 `FILE_ROW_H = 39`，图标 15 text3 → 名称 13 text → 类型 11.5 text2（列宽 54）→ 大小等宽 11.5 text2 右对齐（列宽 76）→ 行尾动作区（主窗口 102）。悬停 `alpha(text, 14)` 浅底，行间发丝线 `mix(bg, divider, 0.56)` 内缩 16 |
| 选中态 | 侧栏、下拉菜单用左侧强调竖条。横向页签、工具入口、压缩档位和视图切换用短底线，配合字重或图标色。悬停不改变命中区。 |
| 下拉选择 | 普通选项使用 widgets::choice，可搜索选项共用 widgets::dropdown，右侧下箭头，菜单行高 36，当前项按上条"选中态"绘制；触发标签可用 `widgets::menu_trigger`。命令菜单与取值选择分开，命令菜单项之间用 `widgets::menu_separator` 分组 |
| 复选框 | widgets::check / check_cell，15 × 15 小方框，主题色填底和对勾，整行点击高度 26。标签 13 text2，键盘焦点可见，禁用时不响应 |
| 开关 | paint_switch，28 × 14 轨道、10 × 10 方形滑块，标签左对齐、开关右对齐。整行开关 `widgets::switch_row` 的标签统一 13 text2，与表单标签同级 |
| 颜色与反馈 | 选中、悬停、按下、焦点和禁用需可区分。成功、警告、失败同时显示语义文字 |

## 控件库

所有可复用控件的外观与交互内核只在 `packforge/src/widgets.rs` 定义一次。界面层（`app/view/*`、`app/previewwin/*`、`app/taskwin.rs`、`app/tools.rs`、弹层）只负责布局和状态，不再各自写绘制代码，也不在页面文件里新建按钮、页签、开关的本地副本。

| 控件 | 入口 | 规则 |
| --- | --- | --- |
| 按钮绘制内核 | `widgets::paint_button(painter, rect, p, label, ic, kind, ButtonState)` | 唯一绘制函数；其余按钮入口都调用它。`BtnKind::{Primary, Secondary, Ghost, Danger}` 对应主/次/幽灵/危险四态 |
| 常规按钮 | `widgets::button(ui, p, label, ic, primary, enabled, height)`、`widgets::button_ex(ui, p, label, ic, kind, enabled, height)` | 自动计算宽度与图标间距；表单单操作用 `button`，需要次/幽灵/危险态用 `button_ex`；弹窗底栏、卡片底栏与工具面板一律走这两个入口 |
| 表单字段标签 | `widgets::field_label(ui, p, label)` | 13 号 text2，左对齐；所有表单标签、行内标签共用 |
| 工具栏动作 | `widgets::toolbar_action(ui, p, ic, label, compact)` | 常规宽显示图标加文字，`compact` 时退化为 32×32 图标按钮 |
| 自绘区幽灵按钮 | `widgets::ghost_action_at(ui, rect, p, ic, label, danger, enabled)` | 用于 `Sk` 自绘坐标区（归档工具栏、页签栏）；`danger` 时文字用错误色 |
| 文字级动作 | `widgets::quiet_action(ui, p, label, danger)` | 段落右上角的弱动作（清空记录、收起）；危险动作必须显式 `danger = true` |
| 行尾链接动作 | `widgets::link_action(ui, p, label, enabled)` | 列表行尾的"重新载入 / 载入重试"等；无底，悬停变色加下划线 |
| 行内文字链接 | `widgets::inline_link(ui, p, label)` | 表单标签旁的"从密码库选择 / 填入匹配密码"；与 `field_label` 同为 13 号，只用强调色区分可点，悬停加深并浮现下划线 |
| 文字切换钮 | `widgets::text_toggle(ui, p, label, on)` | 筛选栏的开关型文字按钮，选中时 2px 下划线，高 32 |
| 下划线页签 | `widgets::tab_bar(ui, p, label, on, w)` | 设置页与集成页共用；标记线高 2.5，宽度随文字收缩 |
| 侧栏导航项 | `widgets::nav_item(ui, p, label, ic, on, opacity)` | 左侧导航唯一实现，圆角 `RADIUS` |
| 开关行 | `widgets::switch_row(ui, p, value, label)` | 整行可点，标签左对齐，轨道贴右缘（右边距 14） |
| 图标开关 / 分段格 | `widgets::icon_button(sk, rect, ic, on, tip)`、`widgets::seg_cell(sk, rect, ic, on, tip)` | 归档管理栏头与视图切换专用，纯图标必须给悬停说明 |
| 复选框 | `widgets::check`、`widgets::check_cell` | 15×15，主题色填底打勾，整行可点 |
| 输入与选择 | `widgets::integer_field`、`widgets::choice`、`widgets::dropdown`、`widgets::segmented(ui, p, key, options, selected)` | 数值框保留草稿与越界描边；下拉菜单行高 36；`segmented` 为等宽分段选择（高 34，所有选项平分可用宽度，当前项加短底线），用于格式切换（工具面板、外观主题） |
| 菜单辅助 | `widgets::menu_item`、`widgets::menu_separator`、`widgets::menu_trigger(ui, p, label, enabled)`、`widgets::popup_menu` | 菜单项选中/悬停由 `paint_menu_row` 统一绘制；分隔线内缩 10、上下留 5；`menu_trigger` 为带下箭头的轻量触发标签（高 26），配合 `popup_above_or_below_widget` 自动上下翻转 |
| 列表与菜单 | `widgets::file_action`、`widgets::file_head`、`widgets::file_row_bg`、`widgets::file_cols`、`widgets::file_cells`、`widgets::menu_item`、`widgets::popup_menu` | 文件表统一入口：`file_head` 画表头，`file_cols(right, actions_w)` 给出类型/大小列的 x 坐标（表头与行共用，列线才能对齐），`file_row_bg` 画悬停底与发丝线并返回悬停进度，`file_cells` 画图标与三列文字。主窗口文件清单、包内目录、快捷任务、失败重试、工具输入和归档搜索共用表格样式。目录大小未知显示“—”，宽屏归档列表和搜索结果增加修改时间；`file_action` 为行尾 30×30 图标动作 |
| 弹窗 | `widgets::dialog`、`widgets::dialog_option`、`widgets::dialog_frame` | 卡片圆角 `theme::RADIUS`，危险确认文案写明范围 |

新增控件时先检索本表；能复用就不新建。确需新增时：在 `widgets.rs` 的"统一控件内核"区块实现，圆角只取 `theme::RADIUS`，间距只取 `theme::GAP_*` / `PAGE_INSET`，颜色只取 `Pal`，明暗与暖灰/樱粉双主题都不写死色值，并同步补充本表。

表单节奏（压缩/解压设置、快捷任务、工具面板一致）：标签 → 控件 → 说明之间统一 `GAP_2 = 8`；不同字段组之间用 `group_gap()` 补到 `GAP_4 = 16`；分隔线两侧不再另加空行。标签统一 `field_label`（13、text2），说明统一 `caption`（12.5、text2）；开关、复选框标签与标签同级，不再比标签更大或更深。文件工具使用一排图标配文字，展开后替换历史记录区域，退出工具后恢复记录。最近任务按行留白。搜索、路径、密码和数值使用浅底，聚焦时显示强调底线。下拉选择使用当前值和箭头。实心矩形留给开始、解压所选、应用改动等主操作及危险确认。

信息去重：同一事实在任一屏幕只出现一次，且放在离操作最近的位置。典型规则：已选目录/输出路径只在字段行或底栏出现一处；项数/大小/格式只在列表头或底栏出现一处；工具详情不再重复工具名；任务窗口底栏准备页只显示阻止启动的原因、运行中只显示"已用 …"、完成页留空（操作按钮优先）。错误提示就近显示在触发控件下方，不用 `add_visible` 预留空白行。

## 编辑和面板行为

- 文字及数值框使用文本光标，禁止用 DragValue 代替输入框。只允许在滑杆轨道上拖动。编辑时保留草稿、光标、选区与固定宽度。提示、推荐档位和内存警告不得挤动当前操作。
- 普通整数框复用 widgets::integer_field。超限时描边提示，失焦恢复最近有效值。分卷留空或 0 表示不分卷，非法输入保留并阻止开始和保存预设。
- 文件预览栏默认为关闭。仅右上角预览开关和栏内关闭按钮改变显隐。记住最后一次手动选择。打开指定条目、切换标签、选择文件、清空、多选、导航、搜索及改变窗口宽度都不得切换预览栏。空选或多选时在原区域显示提示。
- 归档标签与标题栏共用一行。筛选默认收起，展开后宽度达到 1080 点时排一行，窄窗口分两行。搜索结果支持点击表头排序，排序方向用箭头配文字，快捷排序保留筛选条件。扩展名按当前包递归统计，忽略大小写，支持无后缀文件。在下拉内搜索，列表最多同时展示 8 行，其余滚动查看。
- 窄窗口先压缩辅助信息和侧栏宽度，再按组换行或滚动。预留滚动条空间。密码显示按钮、路径操作与输入区分别命中。

## 提交前检查

1. 检查暖灰与樱粉、深浅主题、760 宽窄窗口和常规窗口，覆盖 100%、125%、150%、200% 缩放。
2. 验证文字选择、粘贴、清空、越界、回车和失焦。拖过预设值时滑杆应保持原位。用键盘验证焦点与禁用行为。
3. 核对任务中心空态、长文件名、排队、失败和工具展开。归档预览测试手动打开、关闭、切换标签和多选。
4. 运行默认及 shot 测试。截图可用 MIO_HISTORY_DEMO、MIO_PENDING_DEMO、MIO_TOOLS_OPEN、MIO_MANUAL_PREVIEW 模拟状态，详见[开发指南](../DEVELOPMENT.md)。
5. 改动通用控件或间距后，用 `python docs/shots/matrix.py <输出目录> [主题]` 重跑全页面截图（48 个场景 × 浅色/深色），对比改动前后；重点核查状态栏、栏头、窄窗口与弹窗没有重影、截断或重叠。下拉菜单截图使用 MIO_POPUP_SHOT 等待布局稳定。压缩偏好每档最多 68 点，整组与输出格式右对齐，宽度不足 276 点时换行。
