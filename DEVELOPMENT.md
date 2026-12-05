# MioCompression 开发指南

> 面向**要改这套代码的人**：架构、模块边界、线程模型、构建打包、以及这一路踩过的坑。
> 用户视角的说明在 [README.md](README.md)；两边内容冲突时以本文为准（README 的结构图停留在拆分之前）。

---

## 1. 项目定位

MioCompression 是一个 Windows 上的压缩 / 解压工具，用 Rust + egui 自绘界面，单 exe 分发。

三条设计主线，所有取舍都从它们推出来：

1. **吃满现代硬件**。现实中只有 Zstd 提供原生多线程编码，XZ / BZip2 / Brotli 都是单线程实现。
   自研 `.csa` 容器把输入切成固定大小的独立块并行编码，让**任何算法**都能线性扩展到多核。
   校验用 CRC32（硬件加速）+ 整文件 BLAKE3，两者都可以在界面上关闭。
2. **一个窗口、自己画**。界面不用系统控件、不做第三窗口：无系统标题栏、圆角与边框由 DWM 补，
   所有间距按 1000 宽的设计稿坐标绝对定位，缩放只压横轴。
3. **系统集成只碰 HKCU**。文件关联、图标接管、Win11 右键菜单全部写在当前用户下，
   全程不需要管理员；提权只在「目标目录真的写不进去」时按需发起。

明确的**非目标**：

- 不做跨平台（大量 `windows-sys` 直接调用、DWM / COM / 稀疏包都是 Windows 专属）。
- 不做 RAR / 7z 压缩（RAR 无合法开源实现；7z 只做解压）。
- 不做云同步、遥测、自动更新下载。**唯一的联网行为**是用户在关于页手动点「检查更新」。
- 不自带 HTTP/TLS 依赖栈：联网走系统 WinHTTP（见 §9）。

目标环境：Windows 10/11 x64，x86-64-v3（AVX2 / BMI2 / FMA），CRT 静态链接，免装 VC++ 运行库。

---

## 2. 一分钟上手

```powershell
$env:PATH = "$env:USERPROFILE\.cargo\bin;$env:PATH"

# 编译检查 / 单元测试 / 出可执行文件（本机依赖已缓存，全部走离线）
cd packforge
cargo check --offline
cargo test  --offline --bins
cargo build --offline

# 自检：全算法往返 + 吞吐 + 密码库；任务编排路径
target\debug\MioCompression.exe --selftest
target\debug\MioCompression.exe --jobtest

# 打包（安装包 + 便携包，需要 Inno Setup 7）
$env:CARGO_NET_OFFLINE = "true"
powershell -ExecutionPolicy Bypass -File packaging\build.ps1
```

产物：

| 产物 | 说明 |
| --- | --- |
| `dist\MioCompression-Setup.exe` | Inno Setup 7 安装包，按用户装到 `%LOCALAPPDATA%\Programs\MioCompression` |
| `dist\MioCompression-Portable.zip` | 便携包：exe + `menu\MioCompressionMenu.dll` + `res\` 图标 |

> 只改代码、想快速重打包：`build.ps1 -SkipBuild`。安装包脚本里 `AppId` **绝对不能改**，
> 改了会让覆盖安装变成「装了两个程序」。

---

## 3. 仓库结构

```
.
├── packforge/          主程序（bin，包名 miocompression，产物 MioCompression.exe）
│   ├── src/            见 §3.1
│   ├── res/            编译期嵌入：logo.rgba、miocompression.ico、MiSans 字体、图标字形表
│   ├── design/         设计稿坐标换算脚本（只在改版式时用）
│   ├── .cargo/config.toml  分发用的编译目标（x86-64-v3 + crt-static）
│   └── build.rs        用 rc.exe 往 exe 里嵌图标与版本资源
├── menu/               右键菜单 COM 组件（cdylib，产物 MioCompressionMenu.dll）
├── packaging/          MioCompression.iss + build.ps1
├── assets/             logo 源文件与各格式 ico 源件
├── docs/               备份源码（backup/）、截图与视觉回归脚本（不入库，见 .gitignore）
├── .github/workflows/  CI：push / PR 时跑 cargo check + cargo test
├── CHANGELOG.md        变更记录（Keep a Changelog 格式）
├── LICENSE             MIT
└── DEVELOPMENT.md      本文件
```

两个 crate **不是 workspace**，各自有 `Cargo.toml` / `Cargo.lock` / `target`，要分别 `cargo build`。
`packaging\build.ps1` 就是按这个顺序编两遍。

### 3.1 packforge/src 模块地图

| 文件 | 职责 |
| --- | --- |
| `main.rs` | 入口。先问 `cli::handle()`（命令行任务干完即退），再决定建主窗口还是快捷模式根窗口；提供 logo 数据 |
| `cli.rs` | 所有「带参数启动、干完就退出」的路径：`--make-icons` / `--register` / `--unregister` / `--menu-install` / `--menu-uninstall` / `--selftest` / `--jobtest` / `--list` / `--extract` / `--extract-job` |
| `app/mod.rs` | 应用状态（`App` / `Ui` / `Files` / `Pw` / `Task` / `TaskWin` / `Sys`）、页面枚举、启动参数解析、偏好落盘、快捷键、关窗拦截 |
| `app/view/` | 界面层，见 §3.2 |
| `app/job.rs` | 任务生命周期：开始、轮询进度 / 事件、收尾、取消、同名冲突应答 |
| `app/taskwin.rs` | 独立任务窗口（第二个 viewport）：准备页 → 运行页 → 结果页 |
| `app/previewwin.rs` | 归档内容预览窗口（第三个 viewport）：列表 / 网格、右侧内容预览、选中解压 |
| `app/inputs.rs` | 输入队列增删、后台体积统计、系统对话框结果分发、拖放 |
| `app/elevate.rs` | 提权的父进程侧：起子进程、轮询状态文件、把冲突决策回写 |
| `app/integrate.rs` | 右键菜单 / 文件关联的**后台任务**起停与轮询 |
| `app/update.rs` | 检查更新的后台任务起停与轮询 |
| `app/paint.rs` | 色板过渡、窗口边框 / 圆角下发、页面淡入、logo 与窗口按钮自绘 |
| `app/hooks.rs` | 仅 `shot` 特性：`MIO_*` 环境变量把界面摆成指定状态，供视觉回归 |
| `layout.rs` | 绝对定位绘制层：`Sk` 画笔（坐标映射、裁剪）、卡片度量常量、按钮 / 开关 / 滑杆 / 下拉 / 地址框 |
| `engine/` | 引擎层，见 §4 |
| `preview/` | 归档内容预览：`list.rs` 各格式只读列目录、`peek.rs` 单条目内容解码（图片 / 文本 / 元信息） |
| `assoc.rs` | 文件关联与图标接管（HKCU 三层 + RegisteredApplications） |
| `menu.rs` | Win11 稀疏包 + `IExplorerCommand` 菜单的安装 / 卸载 / 状态查询 |
| `icons.rs` | 程序化生成 12 种格式的 ICO 与包清单所需 PNG |
| `shellicon.rs` | 走 `SHGetFileInfoW` 取系统文件类型图标（不做内容预览的类型用它） |
| `shellthumb.rs` | 走 `IShellItemImageFactory` 取系统缩略图（视频取首帧） |
| `sysdlg.rs` | 系统原生文件 / 文件夹对话框（rfd → `IFileOpenDialog`），带 owner、跑在工作线程 |
| `syscolor.rs` | 读系统深浅模式与强调色（只读 HKCU，1s 节流） |
| `theme.rs` | 全部配色、字体注册、egui 样式注入。**改颜色只改这里** |
| `prefs.rs` | 界面偏好与工作状态持久化（`%APPDATA%\MioCompression\ui.cfg`） |
| `vault.rs` | 常用密码库（`vault.dat`，字节混淆，上限 40 条） |
| `widgets.rs` | 矢量图标（Lucide 子集字形映射 `Ic::ch`）、动画小工具、省略号 |
| `winfx.rs` | 无边框窗口的边框补正、系统信息（内存 / 版本）、命令行场景的父控制台附加 |

### 3.2 app/view 模块地图

| 文件 | 职责 |
| --- | --- |
| `mod.rs` | 外壳：标题栏 44 + 标签栏 48 + 页面（1000 宽）+ 状态行 30；滚动与淡入；主窗口的覆盖层调度 |
| `chrome.rs` | 标题栏、标签导航、「更多」菜单、底部状态行 |
| `compress.rs` / `extract.rs` | 压缩页 / 解压页（卡片 + 队列 + 参数） |
| `vault.rs` | 密码库页 |
| `engine_page.rs` | 引擎与硬件页（含 `chip_pill` 这个共享件） |
| `appearance.rs` | 外观页：深浅、主题色 |
| `integrate.rs` | 系统集成页（关联 / 右键菜单 / 命令行说明） |
| `about.rs` | 关于页：版本、格式、作者与仓库、启动检查开关、手动检查更新、构建信息 |
| `list.rs` | 列表卡的统一度量与行件：行高、卡高、滚动、输入行、归档内容行 |
| `picker.rs` | 应用内文件 / 文件夹选择器 + 主题色取色盘 |
| `modals.rs` | 弹窗：密码补输、密码库选择、同名冲突、关闭确认、删除确认 |
| `overlay.rs` | 轻提示、拖拽落点遮罩 |

菜单 crate（`menu/src/lib.rs`）只做一件事：实现 `IExplorerCommand` 与 `IClassFactory`，
从 `HKCU\Software\MioCompressionMenu` 读 `ExePath` / `IconPath`，`EnumSubCommands` 返回
「压缩」与「打开（解压）」两个子项，`Invoke` 用 `ShellExecuteW` 拉起主程序的 `--compress` / `--open`。

---

## 4. 引擎层

```
engine/
  job.rs        任务编排：JobOptions → 工作线程 → Summary / Event
  csa.rs        .csa 分块容器（读写）
  archive.rs    标准归档识别 / 创建 / 解压（魔数优先、扩展名兜底）
  zipwrite.rs   多线程 ZIP 写入
  rar.rs        RAR4 / RAR5 解压（unrar）
  sevenz.rs     7z 解压（含 AES-256）
  algo.rs       算法注册表与编解码实现（zstd / brotli / xz / bzip2 / deflate / lz4 / snappy / store）
  progress.rs   进度上报（原子计数 + 短锁 + 有版本号的行快照）
  conflicts.rs  同名冲突闸门（工作线程排队，界面每帧取一次请求）
  error.rs      类型化失败（取消 / 需要密码 / 权限 / 其它），界面据此决定弹什么
  fsutil.rs     不跟随符号链接的遍历、临时文件守卫、路径安全
  elevate.rs    提权协议（作业文件 + 状态文件）
  sys.rs        硬件探测（核心拓扑、SIMD、CPU 型号）
  selftest.rs   --selftest / --jobtest
```

### 4.1 `.csa` 布局（小端）

```
0    magic "PFARC\0\0\1"  (8)
8    algo u8 | flags u8 | level i8 | pad u8
12   block_size u32
16   orig_size  u64
24   block_count u32 | pad u32
32   block index: [comp_len u32, raw_len u32, crc32 u32] * block_count
..   block payloads（按索引顺序连续存放）
end  [可选] 32 字节 BLAKE3（整文件校验）
```

`flags`：bit0 = 载荷是 tar 流（多文件归档），bit1 = 末尾带 BLAKE3。
分块默认 4 MiB（界面可选 1/2/4/8/16），每块独立编码 + 独立 CRC32，因此
**解压也能按块并行**，坏块不影响其它块。改格式必须同步 `csa.rs` 里的读写两侧与自检。

### 4.2 任务流

```
App::start_job → engine::job::start_with(opts, conflicts)
    └─ 工作线程 "miocompression-worker"
         ├─ 写 Progress（原子：总字节 / 已完成 / 当前文件 / 行快照版本）
         ├─ 需要用户拍板时进 Conflicts 闸门排队等答案
         └─ 发 Event::Finished(Result<Summary, Fail>) 给界面
App::poll_job 每帧 try_recv，完成后切任务窗口到结果页
```

- **取消**：`Progress::cancel()` 置原子标志，工作线程在块边界检查，半截文件由 `TempFile` 守卫删除。
- **同名冲突**：`Conflicts` 是「工作线程 ↔ 界面」的闸门。工作线程发请求后阻塞等通道；
  界面弹窗把答案（覆盖 / 跳过 / 取消，可「剩余同样处理」）发回去。
  **别在 UI 线程上等这个通道**，也别在弹窗没画出来时清空请求，否则工作线程永远等不到答案。
- **进度行**：只保留最近 `ROW_CAP = 600` 行，带版本号；版本没变时界面不重拷。

### 4.3 提权

目标目录不可写（Program Files、公共桌面等）时：

1. 父进程写作业文件（`JobOptions` + 输出路径），用 `ShellExecuteEx(runas)` 起**同一个 exe**
   的子进程：`--extract-job <作业文件> --report <状态文件>`。
2. 子进程跑同一个引擎，把进度 / 冲突 / 结果写进状态文件（节流）。
3. 父进程只轮询状态文件并显示进度；用户在父窗口做的冲突决策写回同一文件。

工作线程里等 UAC，不能阻塞 UI；`Task::elev_rx` 就是给这条回传用的。
作业文件里 `mode` 决定压缩还是解压——`--extract-job` 这个名字是历史包袱，别被它误导。

---

## 5. 界面层

### 5.1 坐标系

- 页面设计宽 `DW = 1000`，所有 x/y 都是设计稿单位。
- `Sk::x/w` 乘横向缩放 `k`，`Sk::y` 保持 1:1；卡片高度靠末行中心 + `TAIL_DY` 推出来。
- 卡片度量只有五个常量（`PAD_X / TITLE_DY / BODY_DY / TAIL_DY / LINE / LINE_S / GAP`），
  新卡片一律用 `sk.card_auto(0, top, DW, 末行中心)`，不要手写高度。
- 各页把自己的内容高度返回给外壳，`scroll_begin/scroll_end` 据此决定能不能滚、滚多远。

### 5.2 硬规则

1. **不要用 `ui.horizontal()` / `ui.vertical()` 拼版**。egui 没有盒模型，嵌套几层之后
   `item_spacing` 与像素取整会把对齐全部推歪。页面内绝对定位，滚动只发生在定长列表区。
2. **覆盖层不要用 `egui::Area`**。Area 在首帧 sizing pass 里会把画笔标记为「渐变到透明」，
   之后 `set_opacity()` 救不回来，自实现的淡入会让整层消失。统一走 `layout::overlay_ui()`。
3. **弹窗要画在所属窗口的 ctx 上**。主窗口的弹窗画在主窗口，任务进行中的决策画在任务窗口
   （`view::task_modals`），两者混了就盖到另一个窗口背后去了。
4. **动画必须自己催帧**。鼠标不动时没有输入事件，靠时间算的淡入会停在半透明那一格。
5. **颜色只从 `Pal` 取**，写死颜色只允许集中在 `theme::kind`（文件类型语义色）一类的地方。
6. **图标只认 `widgets::Ic`**，码位映射在 `Ic::ch()`；加图标改 `res/subset_icons.py` 的 `WANT`。

### 5.3 控件与版式规范

页面只由「段标题 + 卡片 + 卡片里的行」组成，所有尺寸都从下面这几组常量推出来，**不要在页面里写零散的数字**。

**间距（只有这五档：4 / 8 / 12 / 16 / 24）**

| 常量 | 值 | 用在哪 |
| --- | --- | --- |
| `PAD_X` | 18 | 卡片左右内边距；卡片内标签的起始 x |
| `TITLE_DY` | 20 | 卡顶 → 卡内首行标题中心（旧版卡内标题用；新卡不再需要） |
| `BODY_DY` | 44 | 卡顶 → 正文首行中心 |
| `TAIL_DY` | 26 | 末行中心 → 卡底（`card_auto` 自动算） |
| `LINE` / `LINE_S` | 22 / 20 | 12.5 号 / 11.5 号正文的行距 |
| `GAP` | 16 | 正文块 → 按钮行 / 开关行 |

- 卡片之间：上一张卡底 + 24 → 下一个段标题中心 → +12 → 下一张卡顶。
- 页面头部 `Sk::head`：24 号标题在 y=13，12.5 号副标题在 y=45，后续内容从 y=62 起。

**卡片**

- 圆角 12、填充 `pal.card`、1px `pal.border` 描边，无阴影。
- 高度一律 `sk.card_auto(0, top, DW, 末行中心)`，**不要手写高度**：上下留白才会相等（曾经规则卡下方空出 48px）。
- **标题写在卡外**：用 `Sk::sec(y, "标题", Some(("备注", 颜色)))` —— 左侧 12 号 `text3` 标题、
  1px 分割线（标题右侧 12 起、备注前 12 结束）、右侧 11.5 号备注；卡片里只放内容行。
  参考「压缩算法 · Zstd · 等级 6 …」那一行。旧页面里的卡内 13 号标题不再新增。

**文字层级**

| 用途 | 字号 / 字体 |
| --- | --- |
| 页面标题 | 24 semibold |
| 品牌名 | 18 semibold |
| 正文 / 说明 | 12.5 ui |
| 行标签、小字 | 12 ui |
| 备注、列表主文字、状态 | 11.5 ui |
| 尺寸、次级说明 | 11 ui |
| 路径与命令 | 11.5 mono |

颜色只取 `Pal`：正文 `text`、次正文 `text2`、说明 `text3`、强调 `accent`、成功 `ok`、警告 `warn`。
状态用 `chip_pill`（文字用状态色，底用同色 alpha 30）。

**按钮**

| 类型 | 高 | 圆角 | 字重 / 字号 | 内边距 | 用途 |
| --- | --- | --- | --- | --- | --- |
| `Btn::Primary` | 32 | 9 | 13 semibold | 左右各 16（`btn_w` 另加图标 19） | 页面唯一主操作 |
| `Btn::Ghost` | 32 | 9 | 12.5 ui | 同上 | 次级操作（检查更新、打开仓库、移除…） |
| `Btn::Card` | 32 | 9 | 12.5 ui | 同上 | 卡片内的小操作 |
| 弹窗按钮 `mbtn` | 32 | 10 | 14（主按钮加 semibold） | 最小宽 76 | 弹窗底部 |

悬停：主按钮向白混 10%、按下向黑混 8%；Ghost / Card 底色向 `hover_strong`、描边向 `accent` 混 35%。
按钮宽度用 `sk.btn_w(label, 有无图标, kind)` 算，不要目测。

**开关 / 勾选 / 滑杆 / 分段**

- 开关 `sk.switch`：轨道 34×20、圆点 14、四周内距 3；开 `accent`、关 `card_alt` + 描边。
- 勾选框 `sk.check`：18×18、圆角 4，选中 `accent` + 1.7 号白色对勾。
- 滑杆 `sk.slider`：轨道 4px 圆角 2、圆点半径 7.5（2px 强调色描边），命中区上下各扩 8。
- 分段 `sk.seg`：高 28、底槽圆角 8、选中格 `accent_dim` 圆角 6、字号 11。

**输入框 / 下拉**

- 输入框与地址框同一套壳：圆角 9、底色 `card_alt`、描边 1px `border`；
  聚焦时描边 `accent` / 1.4px，地址不合法时 `warn` / 1px。
- 右侧动作按钮高 24、圆角 6、字号 11，从右往左排，彼此间隔 6。
- 下拉触发器同输入框；展开时描边亮起。菜单圆角 12、内边距 6、行高 32、最多露 7 行，
  超出卡内滚动，下方放不下就向上翻。

**列表**

- 行高 `ROW_H = 44`（两行文字 24 + 上下各 10），列表卡上下内边距 `LIST_PAD = 8`。
- 默认最多露 6 行（`LIST_MAX`），再多在卡内滚动；带表头的队列卡表头 40。
- 行内左侧 22×22 圆角 6 的图标块，文字起点距行左 48；右端动作（删除等）必须有自己的命中区（26×26）。

**交互反馈**

- 任何可点元素悬停都要 `set_cursor_icon(PointingHand)`。
- 可点文字（链接）常驻下划线；悬停时换成 `accent`。
- 悬停动画用 `widgets::anim_bool(ctx, id, hovered, 0.10~0.12)`，配合 `request_repaint`。
- 命中区可以比视觉大（滚动条 ±7px、行内删除钮 26×26），但**不要**让整行都成为危险操作的命中区。

### 5.4 页面清单

| 页面 | 入口 |
| --- | --- |
| 压缩 / 解压 | 标签栏；右键菜单 `--compress` / `--open`；拖文件到 exe |
| 密码库 | 标签栏（「更多」里展开） |
| 引擎与硬件 | 「更多」 |
| 外观（主题 / 主题色） | 「更多」 |
| 系统集成 | 「更多」 |
| 关于 | 「更多」 |

新增一页的步骤：`app::Page` 加变体 → `page_key()` 给稳定数字 → `view/mod.rs` 的 `page()`
分支 → `view/` 新文件并 `use xxx::*` → `chrome.rs` 的导航项。别忘了 `hooks::page()` 的 `MIO_PAGE` 映射。

---

## 6. 系统集成

### 6.1 文件关联（`assoc.rs`）

只写 HKCU，分三层，**不能混为一谈**：

1. **ProgID**（`HKCU\Software\Classes\MioCompression.zip`）：显示名、图标、命令行。
2. **OpenWithProgids**（`...\Classes\.zip\OpenWithProgids`）：进「打开方式」候选，不动用户默认。
3. **DefaultIcon**：纯装饰地换掉资源管理器里显示的图标，随时可撤。

再加 **RegisteredApplications + Capabilities**，让程序出现在「设置 → 默认应用」列表里——
这是唯一不违反 `UserChoice` 保护的「设默认」途径。程序**无权**静默改默认打开方式。

### 6.2 Win11 右键菜单（`menu.rs` + `menu/` crate）

- 用**稀疏包 + IExplorerCommand**，而不是 `HKCR\*\shell` 动词：后者只能进「显示更多选项」，
  也不会出现在「应用扩展」设置里。
- 包 Identity 名固定 `MioCompressionMenu`，版本 `1.0.<天>.<秒%86400>` **按安装时间递增**——
  同名同版本重装会被系统当成冲突而不是升级。
- DLL 用版本化文件名 `MioCompressionMenu-v<unix秒>.dll`，从不覆盖已加载文件
  （旧版把 COM 常驻 explorer.exe，覆盖后留下悬空映射，右键就崩桌面）。
- 顶层只注册一个 `CLSID_ROOT`，靠 `EnumSubCommands` 给出「压缩 / 打开（解压）」两个子项；
  子项图标走 `GetIcon`，**不要**指望包级 App 图标（稀疏包上解析不出来，那一行会是空白）。
- `ensure_logos` 会补齐 UWP 需要的 `scale-*` / `targetsize-*` PNG 变体，缺了就空白。
- 清单里 `desktop5:ItemType/@Type` **只接受** `*`、`.ext`、`Directory`、`Directory\Background`；
  写 `AllFilesystemObjects` 会得到 `0xC00CE169` / `0x80080204`。
- 注册失败（无开发者模式 / 无签名 / 策略拦截）时自动退回 HKCU 经典动词，并把原因显示在界面上。
- **卸载**：`uninstall()` 先把 `Installed` 标记落成 `0`，再在后台退包；
  命令行与卸载器走 `uninstall_blocking()`，要等包真的退掉才算完成。

### 6.3 图标与缩略图

- `icons.rs` 程序化画 12 种格式的 ICO（品牌色 + 格式字形），`--make-icons <目录>` 可单独导出。
- `shellicon.rs`：`SHGetFileInfoW` + `SHGFI_USEFILEATTRIBUTES` 按扩展名问系统要图标。
- `shellthumb.rs`：`IShellItemImageFactory::GetImage` 取系统缩略图；视频这一类我们不解码，
  先解到临时目录取首帧（单文件上限 512 MB），取完立即删。
- 预览窗口按目录分页（`PAGE = 1000`），文本预览带缓存，避免每帧读盘。

---

## 7. 数据与持久化

| 数据 | 位置 | 说明 |
| --- | --- | --- |
| 界面偏好 / 工作状态 | `%APPDATA%\MioCompression\ui.cfg` | 纯文本 `key=value`，21 项；0.6s 节流落盘 + 退出强写；写盘用临时文件 + rename |
| 常用密码库 | `%APPDATA%\MioCompression\vault.dat` | `PFV1` 头 + 字节混淆（不是加密，界面如实说明）；最多 40 条，按使用次数/时间排序 |
| 右键菜单 | `HKCU\Software\MioCompressionMenu` + 稀疏包 | `ExePath` / `IconPath` / `Installed` |
| 文件关联 | `HKCU\Software\Classes\...` | 见 §6.1 |
| 提权任务 | 临时目录 | 作业文件 + 状态文件，任务结束即删 |

约定：

- 老目录 `PackForge` 会在首次读取时自动迁移，迁移代码别删。
- 偏好里的数字解析失败要**保持默认**，不能因为一行坏数据把整套设置丢掉。
- 删掉 `ui.cfg` 就等于恢复默认，这是文档化过的用户操作，不要加隐藏状态。

---

## 8. 检查更新（`update.rs`）

- **什么时候联网**：启动时查一次（`App::new` 里发起，快捷模式不查），之后只有用户点
  「检查更新」才会再查。没有后台轮询、没有遥测。
- **开关与离线**：偏好 `update_check`（默认开）。关掉后**除手动点击外没有任何网络行为**，
  段标题右侧的备注会同步改成「已关闭自动检查 · 仅手动点击时联网」，用户能一眼确认状态。
- 走系统 **WinHTTP**（`Win32_Networking_WinHttp`），不用 HTTP crate：离线依赖里没有 TLS 栈，
  而 WinHTTP 自带 https、系统代理与证书链。请求必须带 `User-Agent`，否则 GitHub 会拒绝。
- **接口用网页端点，不用 API**：`GET https://github.com/MioruRin/MioCompression/releases/latest`，
  关掉自动重定向（`WINHTTP_OPTION_REDIRECT_POLICY_NEVER`），从 302 的 `Location`
  （`.../releases/tag/v0.2.0`）里取 tag；没有 `/tag/` 说明仓库还没发过版。
  `Location` 是相对路径时补 `https://github.com` 前缀。
- 为什么不用 `api.github.com`：未认证请求按**出口 IP** 限流（每小时 60 次），
  家里 / 公司共用出口很容易被别人用光，用户看到的就是 403「限流」——明明有网却查不了。
  网页端点只回一个 302，不消耗 API 配额，也省掉了 JSON 解析。API 版是历史实现，
  出问题时的排查方式见 §11「网络」。
- 版本比较只看前三段数字（`v0.2.0-beta` 也算有新东西），解析不出数字就当「已最新」，
  免得界面永远提示升级。
- 状态机：`Idle → Checking → Latest / Newer{tag,url} / Failed(msg)`，`Checking` 期间按钮禁用。
- 线程模型同 `app/integrate.rs`：起工作线程 + 结果通道，`App::poll_update` 每帧收；
  通道断开（线程 panic）要落到 `Failed`，不能让按钮永远停在「检查中」。
- `cargo test --bins live_api -- --ignored` 会真的连一次接口：拿到 tag 或「仓库还没有发布版本」
  都算通，用来区分「网络问题」和「解析问题」；正常情况约 1 秒内返回。

---

## 9. 构建、打包与发布

### 9.1 编译配置（`packforge/.cargo/config.toml`）

- `target-cpu=x86-64-v3`：**不要**用 `native`。native 会按构建机启用 AVX-512，
  换到默认关闭 AVX-512 的 12/13/14 代 CPU 上直接非法指令崩溃。
  blake3 / zstd 自带运行时分发，遇到新 CPU 仍会走快路径。
- `target-feature=+crt-static`：VC++ 运行库静态链接，目标机免装 Redistributable。
- `[profile.release]`：`lto = "thin"`（fat 在 250+ 依赖上编译时间差一个数量级，性能差 <5%）、
  `codegen-units = 16`、`panic = "abort"`、`strip = true`。

### 9.2 打包

1. `packaging\build.ps1`：先编 `packforge`（release），再编 `menu`（release），
   然后用 ISCC 出安装包，最后阶段一个临时目录压成便携包。
2. `packaging\MioCompression.iss`：
   - 按用户安装（`PrivilegesRequired=lowest`），默认 `%LOCALAPPDATA%\Programs\MioCompression`；
   - 可选任务 `associate`：安装完跑 `MioCompression.exe --register`；
   - 卸载钩子先 `--menu-uninstall` 再 `--unregister`，最后才删文件；
   - `AppId` 固定，别改。
3. 便携包不含安装器：右键菜单要在应用内「系统集成」页手动装（它只写 HKCU）。

### 9.3 版本号要同步三处

| 位置 | 字段 |
| --- | --- |
| `packforge/Cargo.toml` | `[package] version`（关于页与检查更新都读 `CARGO_PKG_VERSION`） |
| `packforge/build.rs` | `FILEVERSION` / `PRODUCTVERSION` / `"FileVersion"` 字符串（资源管理器「属性」里看到的） |
| `packaging/MioCompression.iss` | `#define AppVersion`（安装包与「应用」列表里看到的） |

发版建议：改完三处 → `build.ps1` → 自检 `--selftest` → 打 tag（`v0.2.0`）→ 把
`dist\MioCompression-Setup.exe` 传到 GitHub Release。关于页的「检查更新」读的就是这个 tag。

### 9.4 版本控制约定

- 提交信息用中文 conventional：`feat: 关于页检查更新`、`fix: 卸载后仍显示已安装`、`docs: 开发指南`。
- 发版时除了三处版本号，还要在 `CHANGELOG.md` 顶部补一节（格式固定：新增 / 修复 / 变更）。
- 许可证是 MIT（根目录 `LICENSE`），贡献代码即视为同意以同一许可证分发。
- 不提交：`target/`、`target-shot/`、`dist/`、`docs/shots/`、`docs/screenshots/`、`*.pdb`（见 `.gitignore`）。
- `docs/backup/` 是拆分前的源码快照，只作对照，不要在那边改代码。

---

## 10. 测试与验证

| 手段 | 覆盖什么 |
| --- | --- |
| GitHub Actions（`.github/workflows/ci.yml`） | push / PR 时在 windows-latest 上跑 `cargo check --locked` 与 `cargo test --locked --bins`；clippy 只作提示不阻塞 |
| `cargo test --offline --bins` | 输出名推导、CSA 往返、elevate 作业文件、Zip 分块、冲突闸门、预览分页、版本比较、URL 取 tag 等 |
| `--selftest` | 全算法往返一致性 + 真实吞吐 + 密码库 |
| `--jobtest` | 任务编排路径（CSA / ZIP / TAR / 单流） |
| `shot` 特性 + `MIO_*` | 视觉回归：把界面摆成指定状态后截图比对 |

视觉回归示例：

```powershell
cd packforge
$env:EFRAME_SCREENSHOT_TO = "C:\temp\about.png"
$env:MIO_PAGE = "about"; $env:MIO_THEME = "dark"; $env:MIO_NOANIM = "1"
cargo run --offline --features shot
```

其余钩子（`MIO_MODAL` / `MIO_PICKER` / `MIO_CONFLICT` / `MIO_TOAST` / `MIO_DROP` / `MIO_BUSY` /
`MIO_TASK` / `MIO_QUICK` / `MIO_TASKSHOT` / `MIO_ACCENT` / `MIO_FOLLOW`）见 `app/hooks.rs`。
它们在正式版里不参与编译（`shot` 特性），不要为了「留个后门」把它们搬进主流程。

**改完必做的三件事**：`cargo check --offline`、`cargo test --offline --bins`、
有界面改动就截一张关于页/改动页的图看一眼。

---

## 11. 踩过的坑（按现象查）

### 窗口与 DWM

- **四周 8px 白边、失焦才出现**：不要开 `with_transparent(true)`。per-pixel alpha 之后
  GL 没覆盖到的边缘会露出窗口类默认背景刷，DWM 重画就白一圈。圆角交给
  `DWMWA_WINDOW_CORNER_PREFERENCE`。
- **凭空长出系统标题栏、四周白边，对话框关掉又消失**：`IFileDialog::Show` 在 UI 线程上阻塞，
  系统判窗口「未响应」并画幽灵框。对话框必须在工作线程里 `Show()`（见 `sysdlg.rs`），
  并且必须 `set_parent(owner)`，否则不居中、任务栏多一项、点主窗口就把它压下去。
- **标题栏「返祖」**：winit 偶尔把 `WS_CAPTION` 写回来，每帧 `winfx::ensure_no_caption()` 兜一次。
- **窗口句柄过期**：安全桌面回来之后系统可能重建窗口，`sys.hwnd` 每帧从 `frame.window_handle()`
  重新认领；换了句柄要把 `chrome_applied` 置空重新下发样式。
- **白闪**：不要在句柄没变的帧重复下发 `ViewportCommand::Decorations(false)`，winit 处理它必
  `SetWindowPos` 一次。
- **截图截不到 GL 之外的东西**：`EFRAME_SCREENSHOT_TO` 只截 framebuffer；系统对话框、
  资源管理器等要用 GDI `CopyFromScreen`。

### egui

- 用 `ui.horizontal/vertical` 拼版一定歪（`item_spacing` + 取整累积），页面层绝对定位。
- 覆盖层不能用 `egui::Area`（sizing pass 把画笔置成渐变到透明，`set_opacity` 救不回）。
- 自绘滚动比 `ScrollArea` 可靠：这里的用法是「先 allocate 再自绘」，ScrollArea 会把内容放错 y；
  浮动条 3px 太细抓不住。统一用 `layout::scroll_begin/scroll_end`。
- 弹层上的 `Response::hovered()` 在行边缘会一帧有一帧没有，动画会闪；用指针坐标自己判命中。
- 颜色过渡要每帧 `request_repaint()`，否则鼠标不动时停在半透明那一格。

### Shell / 注册表

- **预览网格里图标是黑方块**：`ICONINFO` 字段顺序是 `fIcon, xHotspot, yHotspot, hbmMask, hbmColor`。
  写反会把 1bpp 掩码当彩色位图。并且掩码存在时必须参与 alpha 合成（见 `shellicon.rs`）。
- **卸载后仍显示「已安装」**：`open_subkey` 拿到的是**只读**句柄，`set_value` 会静默失败。
  写标记必须 `open_subkey_with_flags(KEY_READ | KEY_WRITE)`。
  另外 `installed()` 要双判据：自己的 `Installed=1` **且** `HKCU\Software\Classes\PackagedCom\Package\MioCompressionMenu_*`
  存在（0.7s 缓存），否则被系统设置移掉的包会让界面一直说已安装。
- **右键菜单装了不出现**：先重启资源管理器；仍没有就看是否退回经典动词（会显示在界面提示里），
  以及清单 `ItemType` 是不是只用了 `*` / `.ext` / `Directory` / `Directory\Background`。
- **菜单那一行图标空白**：包级 App 图标在稀疏包上解析不出来，图标必须走 `GetIcon` +
  `ensure_logos` 生成的 `scale-*` / `targetsize-*` 变体。
- **重装被当成冲突**：包 Identity 版本必须按安装时间递增，DLL 文件名必须版本化。

### 构建与打包

- 离线：本机 `~/.cargo/registry` 已有全部依赖；**加新依赖前先确认缓存里有**，否则 `--offline` 直接失败。
  新增 `windows-sys` 能力只需在 `features` 里开对应模块，不含新代码。
- `rc.exe` 找不到时 `build.rs` 只警告不失败：这时 exe 没有图标与版本资源（资源管理器里是白纸）。
- Inno Setup 7 可能装在用户目录：`build.ps1` 会在 `%LOCALAPPDATA%\Programs` 与 `Program Files` 里找 `ISCC.exe`。
- 便携包与安装包都要带 `menu\MioCompressionMenu.dll` 和 `res\` 里的清单图标，缺一个右键菜单就装不上。

### 网络

- GitHub 的未认证 **API** 按出口 IP 限流（60 次/小时），超了就是 403——这不是本机故障，
  共用出口（公司 / 校园 / 运营商 NAT）尤其容易撞上。所以检查更新改走网页
  `/releases/latest` 的 302，不消耗 API 配额；若以后要加 API 调用，记得先想清楚配额。
- 网页端点要求带 `User-Agent`，没有 UA 会被拒（API 与网页都一样）。
- 仓库还没发 Release 时会 302 到 `/releases` 或 404，属于正常状态，不要当解析失败。

---

## 12. 编码约定

- 注释、错误文案、文档一律**中文**；错误信息写给用户看，别暴露 Rust 类型名。
- **不引入无意义抽象**：一次性逻辑就写在调用处，不为「以后可能」建 trait / 泛型 / 配置项。
- 错误用 `anyhow` + `Fail::classify`（取消 / 密码 / 权限 / 其它），界面按类型决定弹窗，
  **不要**再用 `msg.contains("拒绝访问")` 这种子串猜。
- 新增系统调用优先用已装的 `windows-sys` 模块；能用 `std::process::Command("explorer")` 解决的
  不要引 COM。
- 后台任务统一「线程 + 通道 + 每帧轮询」三件套；UI 线程上只许做常量时间的活。
- 只写 HKCU；需要管理员的操作一律走提权子进程，并在界面上说明为什么。
- 注释解释**为什么**（踩过什么坑），不复述代码在做什么。

---

## 13. 排错手册

| 现象 | 先看哪里 |
| --- | --- |
| 启动即退、无窗口 | 是不是带了 `--selftest` / `--register` 一类参数（`cli::handle()` 处理完就退） |
| 界面一片黑 / 白 | `MIO_THEME` 是否设置错；`theme::pal()` 与 `clear_color` 是否一致 |
| 任务卡在 0% 不动 | 是否在等同名冲突决策（`Conflicts` 闸门），或提权状态文件没更新 |
| 窗口「未响应」 | 是否有阻塞调用跑在 UI 线程（系统对话框 / PowerShell / 网络 / 大目录统计） |
| 解压出乱码文件名 | `archive.rs` 的编码回退（UTF-8 → GB18030），别只按 UTF-8 读 |
| 检查更新总失败 | `cargo test --bins live_api -- --ignored` 分清网络还是解析；403 是限流 |
| 卸载后「应用」里还有 | 安装包 AppId 是否被改；`Installed` 标记与包键是否同时清掉 |

---

## 14. 已知限制 / 待办

- README 的结构图早于模块拆分（`app.rs` / `view.rs` 时代），新增文件以本文为准。
- 只支持 Windows 10/11 x64；ARM64 未验证（`x86-64-v3` 编译目标也不适用）。
- 7z / RAR 只能解压；加密 ZIP 的 AES 由 `zip` crate 处理，但不做「创建加密 ZIP 以外的加密包」。
- 预览只解码 PNG / JPEG；GIF / WebP 走系统缩略图或显示元信息。
- 检查更新只比对版本号，不下载安装包（打开 Release 页由用户决定）。
