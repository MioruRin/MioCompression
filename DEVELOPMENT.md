# MioCompression 开发指南

写给要改这套代码的人：架构、模块边界、线程模型、构建打包，以及踩过的坑。README 面向用户；两边冲突时以本文为准。配置键、压缩参数、命令行与兼容性说明见 [docs/CONFIG.md](docs/CONFIG.md)。

## 1. 项目定位

Windows 上的压缩 / 解压工具，Rust + egui 自绘界面，单 exe 分发。设计上有三条主线：

1. 多核利用。现实里只有 Zstd 提供原生多线程编码，XZ、BZip2、Brotli 都是单线程实现。`.csa` 容器把输入切成固定大小的独立块并行编码，任何算法都能扩展到多核。校验用硬件加速的 CRC32 加整文件 BLAKE3，两者都能在界面上关掉。
2. 单窗口自绘。不用系统控件，不开第三个窗口。没有系统标题栏，圆角和边框交给 DWM。所有间距按 1000 宽的设计稿坐标绝对定位，缩放只压横轴。
3. 系统集成只写 HKCU。文件关联、图标接管、Win11 右键菜单都在当前用户下，不需要管理员。提权只在目标目录确实写不进去时发起。

不做的事：

- 跨平台。代码里大量 `windows-sys` 直接调用，DWM、COM、稀疏包都是 Windows 专属。
- RAR 压缩。没有合法开源实现；7z 创建走官方 `7z.dll`，不再自行实现。
- 云同步、遥测、自动下载更新。唯一的联网行为是用户点「检查更新」。
- 自带 HTTP / TLS 依赖。联网走系统 WinHTTP（见 §8）。

目标环境 Windows 10/11 x64，要求 x86-64-v3（AVX2、BMI2、FMA），静态链接 CRT，目标机不用装 VC++ 运行库。

## 2. 上手

```powershell
$env:PATH = "$env:USERPROFILE\.cargo\bin;$env:PATH"

cd packforge
cargo check --offline
cargo test  --offline --bins
cargo build --offline

# 全算法往返 + 吞吐 + 密码库；任务编排路径
target\debug\MioCompression.exe --selftest
target\debug\MioCompression.exe --jobtest

# 打包，需要 Inno Setup 7
$env:CARGO_NET_OFFLINE = "true"
powershell -ExecutionPolicy Bypass -File packaging\build.ps1
```

产物：

| 产物 | 说明 |
| --- | --- |
| `dist\MioCompression-Setup.exe` | Inno Setup 7 安装包，按用户装到 `%LOCALAPPDATA%\Programs\MioCompression` |
| `dist\MioCompression-Portable.zip` | 便携包：exe + `menu\MioCompressionMenu.dll` + `res\` 图标 |

只改代码想快速重打包，用 `build.ps1 -SkipBuild`。安装包脚本里的 `AppId` 不要改，改了会让覆盖安装变成装了两个程序。

## 3. 仓库结构

```
.
├── packforge/          主程序（bin，包名 miocompression，产物 MioCompression.exe）
│   ├── src/            见 §3.1
│   ├── res/            编译期嵌入：logo.rgba、miocompression.ico、MiSans 字体、图标字形表
│   ├── design/         设计稿坐标换算脚本，只在改版式时用
│   ├── .cargo/config.toml  分发用的编译目标（x86-64-v3 + crt-static）
│   └── build.rs        用 rc.exe 往 exe 里嵌图标与版本资源
├── menu/               右键菜单 COM 组件（cdylib，产物 MioCompressionMenu.dll）
├── packaging/          MioCompression.iss + build.ps1
├── assets/             logo 源文件与各格式 ico 源件
├── docs/               CONFIG.md、备份源码（backup/）、截图与视觉回归脚本，后两者不入库
├── .github/workflows/  CI：push / PR 时跑 cargo check + cargo test
├── CHANGELOG.md        变更记录
├── LICENSE             MIT
└── DEVELOPMENT.md      本文件
```

两个 crate 不是 workspace，各自有 `Cargo.toml`、`Cargo.lock`、`target`，要分别 `cargo build`。`packaging\build.ps1` 就是按这个顺序编两遍。

### 3.1 packforge/src 模块地图

| 文件 | 职责 |
| --- | --- |
| `main.rs` | 入口。先走 `cli::handle()`，命令行任务处理完即退出；否则建主窗口或快捷模式根窗口，并提供 logo 数据 |
| `cli.rs` | 所有带参数启动、干完就退的路径：`--make-icons` / `--register` / `--unregister` / `--menu-install` / `--menu-uninstall` / `--selftest` / `--jobtest` / `--algorithms` / `--list` / `--extract` / `--extract-job` / `--help` / `--version` |
| `app/mod.rs` | 应用状态（`App` / `Ui` / `Files` / `Pw` / `Task` / `TaskWin` / `Sys`）、页面枚举、启动参数解析、偏好落盘、快捷键、关窗拦截 |
| `app/view/` | 界面层，见 §3.2 |
| `app/job.rs` | 任务生命周期：开始、轮询进度与事件、收尾、取消、同名冲突应答 |
| `app/taskwin.rs` | 独立任务窗口（第二个 viewport）：准备页 → 运行页 → 结果页 |
| `app/previewwin.rs` | 归档内容预览窗口（第三个 viewport）：列表 / 网格、可折叠文件树、面包屑、归档内搜索、右侧内容预览；删除 / 重命名 / 添加的暂存与应用改动；条目拖出到资源管理器 |
| `app/dragout.rs` | 预览窗拖出：先解到临时目录，再用 `SHCreateDataObject` + `SHDoDragDrop` 交给系统拖放 |
| `app/inputs.rs` | 输入队列增删、后台体积统计、系统对话框结果分发、拖放 |
| `app/elevate.rs` | 提权的父进程侧：起子进程、轮询状态文件、把冲突决策回写 |
| `app/integrate.rs` | 右键菜单与文件关联的后台任务起停、轮询 |
| `app/update.rs` | 检查更新的后台任务起停、轮询 |
| `app/paint.rs` | 色板过渡、窗口边框与圆角下发、页面淡入、logo 与窗口按钮自绘 |
| `app/hooks.rs` | 仅 `shot` 特性：`MIO_*` 环境变量把界面摆成指定状态，供视觉回归 |
| `layout.rs` | 绝对定位绘制层：`Sk` 画笔（坐标映射、裁剪）、卡片度量常量、按钮 / 开关 / 滑杆 / 下拉 / 地址框 |
| `engine/` | 引擎层，见 §4 |
| `preview/` | 归档内容预览：`list.rs` 各格式只读列目录，`peek.rs` 单条目内容解码（图片 / 文本 / 元信息） |
| `assoc.rs` | 文件关联与图标接管（HKCU 三层 + RegisteredApplications） |
| `menu.rs` | Win11 稀疏包与 `IExplorerCommand` 菜单的安装、卸载、状态查询 |
| `icons.rs` | 程序化生成 12 种格式的 ICO 与包清单所需 PNG |
| `shellicon.rs` | 走 `SHGetFileInfoW` 取系统文件类型图标，不做内容预览的类型用它 |
| `shellthumb.rs` | 走 `IShellItemImageFactory` 取系统缩略图，视频取首帧 |
| `sysdlg.rs` | 系统原生文件 / 文件夹对话框（rfd → `IFileOpenDialog`），带 owner，跑在工作线程 |
| `syscolor.rs` | 读系统深浅模式与强调色，只读 HKCU，1s 节流 |
| `theme.rs` | 全部配色、字体注册、egui 样式注入。改颜色只改这里 |
| `prefs.rs` | 界面偏好与工作状态持久化（`%APPDATA%\MioCompression\ui.cfg`），`apply_backup` 控制改归档前是否备份 |
| `userchoice.rs` | 默认打开方式：按当前用户 SID 写 `UserChoice`（UTC 时间戳 + 扩展名 Hash），写后核对并被系统改回时给出提示 |
| `vault.rs` | 常用密码库（`vault.dat`，字节混淆，上限 40 条） |
| `widgets.rs` | 矢量图标（Lucide 子集，码位在 `Ic::ch`）、动画小工具、省略号 |
| `winfx.rs` | 无边框窗口的边框补正、系统信息（内存 / 版本）、命令行场景的父控制台附加 |

### 3.2 app/view 模块地图

| 文件 | 职责 |
| --- | --- |
| `mod.rs` | 外壳：标题栏 44 + 标签栏 48 + 页面（1000 宽）+ 状态行 30；滚动与淡入；主窗口的覆盖层调度 |
| `chrome.rs` | 标题栏、标签导航、「更多」菜单、底部状态行 |
| `compress.rs` / `extract.rs` | 压缩页 / 解压页：卡片 + 队列 + 参数 |
| `vault.rs` | 密码库页 |
| `engine_page.rs` | 引擎与硬件页，`chip_pill` 这个共享件在这里 |
| `appearance.rs` | 外观页：深浅、主题色 |
| `integrate.rs` | 系统集成页：关联、右键菜单、命令行说明 |
| `about.rs` | 关于页：版本、格式、作者与仓库、启动检查开关、手动检查更新、构建信息 |
| `list.rs` | 列表卡的统一度量与行件：行高、卡高、滚动、输入行、归档内容行 |
| `picker.rs` | 应用内文件 / 文件夹选择器，以及主题色取色盘 |
| `modals.rs` | 弹窗：密码补输、密码库选择、同名冲突、关闭确认、删除确认 |
| `overlay.rs` | 轻提示、拖拽落点遮罩 |

菜单 crate（`menu/src/lib.rs`）只做一件事：实现 `IExplorerCommand` 与 `IClassFactory`，从 `HKCU\Software\MioCompressionMenu` 读 `ExePath`、`IconPath`，`EnumSubCommands` 返回「压缩」与「打开（解压）」两个子项，`Invoke` 用 `ShellExecuteW` 拉起主程序的 `--compress` / `--open`。

## 4. 引擎层

```
engine/
  job.rs        任务编排：JobOptions → 工作线程 → Summary / Event
  csa.rs        .csa 分块容器（读写）
  archive.rs    标准归档识别、创建、解压，魔数优先、扩展名兜底
  rewrite.rs    归档内编辑：ZIP 原始字节复制 / 7z 解出重建，临时文件原子替换
  custom.rs     外部算法配置解析与校验（0.2.0 只读，不执行命令）
  zipwrite.rs   多线程 ZIP 写入
  rar.rs        RAR4 / RAR5 解压（unrar）
  sevenz.rs     7z 解压（含 AES-256）
  native/       7z.dll 原生引擎：加载、COM 绑定、格式探测、列条目、7z 创建
  algo.rs       算法注册表与编解码实现（zstd / brotli / xz / bzip2 / deflate / lz4 / snappy / store）
  progress.rs   进度上报：原子计数 + 短锁 + 带版本号的行快照
  conflicts.rs  同名冲突闸门：工作线程排队，界面每帧取一次请求
  verify.rs     完整性校验：7z.dll 测试模式 + SHA-256 / BLAKE3 单遍哈希
  error.rs      类型化失败（取消 / 需要密码 / 权限 / 其它），界面据此决定弹什么
  fsutil.rs     不跟随符号链接的遍历、临时文件守卫、路径安全
  elevate.rs    提权协议（作业文件 + 状态文件）
  sys.rs        硬件探测：核心拓扑、SIMD、CPU 型号
  selftest.rs   --selftest / --jobtest
```

### 4.1 原生引擎（`native/`，7z.dll）

从 0.2.0 起引入 7-Zip 官方引擎，选型原则是「官方 C++ 实现优先，Rust 只在官方没有或没有收益时使用」，对标 PeaZip 的做法。

**责任边界**

| 交给 7z.dll | 留在 Rust |
| --- | --- |
| 7z 创建（LZMA2，固实、字典、加密、多线程） | `.csa` 自有容器 |
| RAR4 / RAR5 解压（含分卷） | ZIP 的 Store / Deflate / AES 读写 |
| ISO、CAB、LZH、CPIO、DEB、RPM、WIM 解压（预览 + 整包） | TAR 及 tar.gz / xz / zst 等组合 |
| ZIP 的 BZip2 / LZMA / Zstd / Deflate64 方法 | 单流 gz / xz / bz2 / zst / lz4 / br / sz |
| WinZip 分卷 ZIP（`.z01`）读取 | 7z 的 `.001` 分卷、通用 `.001` 拼接、WinZip 分卷写入 |
| WIM / SWM / ESD 读取（不做创建） | 任务调度、进度、错误映射、预览、测试模式校验 |

**完整性校验**

`IInArchive::Extract` 的第 4 个参数传 `testMode = 1`，7z.dll 只读数据并验 CRC，不调用写盘路径。`verify.rs` 随后对归档文件单遍计算 SHA-256 与 BLAKE3，任务窗口直接展示两行哈希；分卷归档按用户选中的那一卷计算文件哈希。

**加载规则**

`native/mod.rs` 只从程序目录按绝对路径加载 `7z.dll`，不读 PATH、不读当前目录，避免同名 DLL 劫持。候选路径就一条：`current_exe()/7z.dll`；debug 构建额外接受仓库里的 `packforge/native/x64/7z.dll`，省去手工复制到 `target`。加载失败返回 `None`，界面给出「缺少原生引擎」提示，不做静默降级。

**COM 绑定**

7z.dll 没有头文件，接口是 COM 风格 vtable。`native/sevenzip.rs` 手写布局：

- `IInArchive` 只声明前七个槽位（`QueryInterface`、`AddRef`、`Release`、`Open`、`Close`、`GetNumberOfItems`、`GetProperty`），后面的方法不声明也不影响调用，因为 vtable 顺序固定；
- `IInStream` 由我们实现，包一层 `std::fs::File`，`Read` / `Seek` 直接转发；
- 格式列表不硬编码 CLSID，用 `GetNumberOfFormats` + `GetHandlerProperty2` 枚举，`kClassID` 的返回值是特例：`vt` 仍是 `VT_BSTR`，内容却是 16 字节 GUID 二进制；
- `BSTR` 的长度前缀在指针前 4 字节，读完必须 `SysFreeString`，否则每次列目录都会泄漏。

**分发与许可**

`7z.dll` 随安装版和便携包分发，放在 exe 同目录；许可证文本放 `licenses/LICENSE-7-Zip.txt`。7-Zip 是 LGPL-2.1 并带 unRAR 限制条款，动态加载、保留可替换的 dll 文件即满足要求，不修改其源码。

**分卷 RAR 的两个前提**

- `IArchiveOpenVolumeCallback::GetProperty(kpidName)` 必须返回首卷文件名。返回空值不会立刻报错，但跨卷时 7-Zip 直接报数据错误，而且根本不会调用 `GetStream`，看上去像是「解码器不认分卷」。
- `GetStream` 的 name 是普通的 null 结尾宽字符串，不是 BSTR。按 BSTR 的方式读指针前 4 字节当长度会越界，表现为进程直接崩在解压线程里。

**密码提示**

解压前先读条目的 `kpidEncrypted`：有加密条目且没给密码时直接返回 `Fail::NeedPassword`，界面据此弹密码框；带了密码仍然失败（结果码 9）则返回 `Fail::WrongPassword`，弹框会提示「密码不对」。这样 7-Zip 那个模糊的「数据错误」不会直接冒到界面上。

**7z 创建**

- 入口是 `native/write.rs`：`CreateObject(CLSID_7Z, IID_IOutArchive)`，再用 `UpdateItems` 把条目交给官方编码器。`CLSID_7Z` 是固定值，不必遍历格式表。
- `IArchiveUpdateCallback` 按顺序占 8 个槽位：`SetTotal`、`SetCompleted`、`GetUpdateItemInfo`、`GetProperty`、`GetStream`、`SetOperationResult`。每个条目都返回「新数据 + 新属性」，`indexInArchive` 填 `u32::MAX`。
- `GetProperty` 必须对**所有**属性返回 `S_OK`：不认识的属性回一个空 `PROPVARIANT` 即可，返回 `S_FALSE` 会让 `UpdateItems` 直接放弃整个任务并返回 `S_FALSE`，表现是目标文件 0 字节且没有任何 `Write` 回调。
- 路径统一用 `\` 分隔；目录条目也要写进去（`kpidIsDir` + 文件属性里的目录位），否则空目录解压后消失。
- `IOutStream` 由我们实现，除了 `Write` 还要支持 `Seek` 与 `SetSize`：7-Zip 会先写占位头部，编码结束后回填。
- 等级与线程数用 `ISetProperties` 的 `x` / `mt` 传入，**必须一次调用传完**：`SetProperties` 会先重置全部方法属性，分两次调用会把前一次的等级冲掉（表现为等级永远退回默认值）。失败不影响创建。
- 加密：更新回调的 QI 同时提供 `ICryptoGetTextPassword`（v1）与 `ICryptoGetTextPassword2`（v2），v2 的 `passwordIsDefined` 决定是否启用 AES-256。头加密用 `he` 属性（等价 `-hp`），必须和 `x` / `mt` 在同一次 `SetProperties` 里传，且只在有密码时打开。
- 分卷：7-Zip 的分卷就是归档字节流的顺序切分，所以先写单文件再按固定大小切成 `.001` / `.002`（`archive::split_volumes`），产物与官方 `-v` 等价。
- 读取分卷：`archive::join_volumes` 把 `.001`、`.002`… 合并到临时文件，解压、预览列目录、选中项解压与双击预览都复用这条路；大分卷会先占一份临时空间，读完即删。
- 头加密预览：`preview::list::sevenz_stream` / `sevenz_dir` 接受密码，无密码或密码错时回 `Locked`，预览窗口画一张解锁卡原地重试；主界面的小摘要不带密码，只提示去预览窗口解锁。

**调试提示**

COM 调用失败只会返回 `E_FAIL` 之类的 HRESULT，没有堆栈。`hr_text` 输出十六进制码，对照 7-Zip 源码的常量排查；先确认 `available()` 为真，再看 `handlers()` 里有没有目标扩展名，最后才看 `Open` 是否返回 `S_OK`。

### 4.2 `.csa` 布局（小端）

```
0    magic "PFARC\0\0\1"  (8)
8    algo u8 | flags u8 | level i8 | pad u8
12   block_size u32
16   orig_size  u64
24   block_count u32 | pad u32
32   block index: [comp_len u32, raw_len u32, crc32 u32] * block_count
..   block payloads，按索引顺序连续存放
end  [可选] 32 字节 BLAKE3，整文件校验
```

`flags` 的 bit0 表示载荷是 tar 流（多文件归档），bit1 表示末尾带 BLAKE3。分块默认 4 MiB，界面可选 1/2/4/8/16。每块独立编码、独立 CRC32，所以解压也能按块并行，坏块不影响其它块。改格式要同步 `csa.rs` 读写两侧和自检。

### 4.3 任务流

```
App::start_job → engine::job::start_with(opts, conflicts)
    └─ 工作线程 "miocompression-worker"
         ├─ 写 Progress（原子：总字节 / 已完成 / 当前文件 / 行快照版本）
         ├─ 需要用户拍板时进 Conflicts 闸门排队等答案
         └─ 发 Event::Finished(Result<Summary, Fail>) 给界面
App::poll_job 每帧 try_recv，完成后把任务窗口切到结果页
```

取消：`Progress::cancel()` 置原子标志，工作线程在块边界检查，写了一半的文件由 `TempFile` 守卫删除。

同名冲突：`Conflicts` 是工作线程和界面之间的闸门。工作线程发请求后阻塞等通道，界面弹窗把答案（覆盖 / 跳过 / 取消，可「剩余同样处理」）发回去。UI 线程不能等这个通道；弹窗还没画出来时也不能清空请求，否则工作线程永远等不到答案。

进度行：只留最近 `ROW_CAP = 600` 行，带版本号，版本没变时界面不重复拷贝。

### 4.4 提权

目标目录写不进去时（Program Files、公共桌面等）：

1. 父进程写作业文件（`JobOptions` + 输出路径），用 `ShellExecuteEx(runas)` 起同一个 exe 的子进程：`--extract-job <作业文件> --report <状态文件>`。
2. 子进程跑同一个引擎，把进度、冲突、结果写进状态文件，写入有节流。
3. 父进程轮询状态文件并显示进度；用户在父窗口做的冲突决策写回同一文件。

UAC 在后台线程里等，不能阻塞 UI，`Task::elev_rx` 就是给这条回传用的。作业文件里的 `mode` 决定压缩还是解压，`--extract-job` 这个名字是历史包袱。

## 5. 界面层

### 5.1 坐标系

- 页面设计宽 `DW = 1000`，所有 x/y 都是设计稿单位。
- `Sk::x/w` 乘横向缩放 `k`，`Sk::y` 保持 1:1。卡片高度由末行中心加 `TAIL_DY` 推出来。
- 卡片度量只有几个常量：`PAD_X / TITLE_DY / BODY_DY / TAIL_DY / LINE / LINE_S / GAP`。新卡片用 `sk.card_auto(0, top, DW, 末行中心)`，不要手写高度。
- 各页把自己的内容高度返回给外壳，`scroll_begin/scroll_end` 据此决定能不能滚、滚多远。

### 5.2 约定

1. 不用 `ui.horizontal()` / `ui.vertical()` 拼版。egui 没有盒模型，嵌套几层之后 `item_spacing` 和像素取整会把对齐推歪。页面内绝对定位，滚动只发生在定长列表区。
2. 覆盖层不用 `egui::Area`。Area 在首帧 sizing pass 里会把画笔标记成渐变到透明，之后 `set_opacity()` 救不回来，自实现的淡入会让整层消失。统一走 `layout::overlay_ui()`。
3. 弹窗画在所属窗口的 ctx 上。主窗口的弹窗画主窗口，任务进行中的决策画任务窗口（`view::task_modals`），混了就会盖到另一个窗口背后。
4. 动画要自己催帧。鼠标不动时没有输入事件，按时间算的淡入会停在半透明那一格。
5. 颜色只从 `Pal` 取，写死的颜色集中在 `theme::kind` 这类地方。
6. 图标只用 `widgets::Ic`，码位映射在 `Ic::ch()`。加图标改 `res/subset_icons.py` 的 `WANT`。

### 5.3 控件与版式规范

页面由段标题、卡片、卡片里的行组成。尺寸都从下面这几组常量推，不在页面里写零散数字。

间距只有五档：4 / 8 / 12 / 16 / 24。

| 常量 | 值 | 用在哪 |
| --- | --- | --- |
| `PAD_X` | 18 | 卡片左右内边距；卡片内标签的起始 x |
| `TITLE_DY` | 20 | 卡顶到卡内首行标题中心，旧版卡内标题用，新卡不再需要 |
| `BODY_DY` | 44 | 卡顶到正文首行中心 |
| `TAIL_DY` | 26 | 末行中心到卡底，`card_auto` 自动算 |
| `LINE` / `LINE_S` | 22 / 20 | 12.5 号和 11.5 号正文的行距 |
| `GAP` | 16 | 正文块到按钮行、开关行 |

卡片之间：上一张卡底 + 24 到下一个段标题中心，再 +12 到下一张卡顶。页面头部 `Sk::head` 把 24 号标题放在 y=13，12.5 号副标题放在 y=45，后续内容从 y=62 起。

卡片：圆角 12，填充 `pal.card`，1px `pal.border` 描边，无阴影。高度一律用 `sk.card_auto(0, top, DW, 末行中心)`，手写高度会让上下留白不等，曾经规则卡下方就空出过 48px。

标题写在卡外，用 `Sk::sec(y, "标题", Some(("备注", 颜色)))`：左边 12 号 `text3` 标题，中间 1px 分割线（标题右侧 12 起、备注前 12 结束），右边 11.5 号备注。卡片里只放内容行，参考「压缩算法 …… Zstd · 等级 6」那一行。旧页面的卡内 13 号标题不再新增。

左列参数卡是例外：多张卡上下叠在 490 宽的列里，卡外标题的整行分割线会横穿右列的输出卡。这组卡沿用 11.5 号卡内小标题（「压缩参数 / 分块与校验 / 分卷 / 7z 选项」），高度仍按「末行中心 + `TAIL_DY`」推，不手写数字。

文字层级：

| 用途 | 字号 / 字体 |
| --- | --- |
| 页面标题 | 24 semibold |
| 品牌名 | 18 semibold |
| 正文 / 说明 | 12.5 ui |
| 行标签、小字 | 12 ui |
| 备注、列表主文字、状态 | 11.5 ui |
| 尺寸、次级说明 | 11 ui |
| 路径与命令 | 11.5 mono |

颜色只取 `Pal`：正文 `text`、次正文 `text2`、说明 `text3`、强调 `accent`、成功 `ok`、警告 `warn`。状态用 `chip_pill`，文字用状态色，底用同色 alpha 30。

按钮：

| 类型 | 高 | 圆角 | 字重 / 字号 | 内边距 | 用途 |
| --- | --- | --- | --- | --- | --- |
| `Btn::Primary` | 32 | 9 | 13 semibold | 左右各 16，`btn_w` 另加图标 19 | 页面唯一主操作 |
| `Btn::Ghost` | 32 | 9 | 12.5 ui | 同上 | 次级操作，如检查更新、打开仓库、移除 |
| `Btn::Card` | 32 | 9 | 12.5 ui | 同上 | 卡片内的小操作 |
| 弹窗按钮 `mbtn` | 32 | 10 | 14，主按钮加 semibold | 最小宽 76 | 弹窗底部 |

悬停效果：主按钮向白混 10%，按下向黑混 8%；Ghost 与 Card 底色向 `hover_strong`、描边向 `accent` 混 35%。按钮宽度用 `sk.btn_w(label, 有无图标, kind)` 算，不要目测。

列表行内动作单独一档：高 24、字号 11.5、动作间距 2、hover 浮出 22/255 的底色、圆角 6；主操作在左，删除图标在最右。统一走 `sk.text_action` / `sk.icon_action`，设计稿见 `design/preview.html` 的「设计规范 · 行内动作」。

开关 `sk.switch`：轨道 34×20，圆点 14，四周内距 3，开是 `accent`，关是 `card_alt` 加描边。勾选框 `sk.check`：18×18，圆角 4，选中 `accent` 加 1.7 号白色对勾。滑杆 `sk.slider`：轨道 4px 圆角 2，圆点半径 7.5、2px 强调色描边，命中区上下各扩 8。分段 `sk.seg`：高 28，底槽圆角 8，选中格 `accent_dim` 圆角 6，字号 11。

输入框和地址框同一套壳：圆角 9，底色 `card_alt`，1px `border` 描边；聚焦时描边 `accent`、1.4px，地址不合法时 `warn`、1px。右侧动作按钮高 24、圆角 6、字号 11，从右往左排，间隔 6。下拉触发器同输入框，展开时描边亮起；菜单圆角 12，内边距 6，行高 32，最多露 7 行，超出在卡内滚动，下方放不下就向上翻。

列表：行高 `ROW_H = 44`（两行文字 24，上下各 10），列表卡上下内边距 `LIST_PAD = 8`。默认最多露 6 行（`LIST_MAX`），再多在卡内滚动；带表头的队列卡表头高 40。行内左侧是 22×22、圆角 6 的图标块，文字起点距行左 48；右端的动作按钮（删除等）要有自己的命中区，26×26。

交互反馈：可点元素悬停时设 `PointingHand` 光标。可点文字（链接）常驻下划线，悬停换成 `accent`。悬停动画用 `widgets::anim_bool(ctx, id, hovered, 0.10~0.12)`，配 `request_repaint`。命中区可以比视觉大（滚动条 ±7px、行内删除钮 26×26），但不要让整行都触发危险操作。

行与命中区：一行只登记一个整行命中区，右端动作（`text_action` / `icon_action`）在它之后建、靠层序压在上面。**不要**再叠一个同尺寸的命中区接管右键——egui 同一层里后来者在上，会把整行的 hover 和 click 一起抢走，行就点不亮、双击也进不去。右键菜单直接读整行 response 的 `secondary_clicked()`。

行底色：只有悬停一层（队列的「选中」已去掉——表头的批量动作删掉后，选中不再承载任何操作，留着只会让人以为还要按哪里）。动画的 hover 判定用 `rect_contains_pointer`，不要用 `resp.hovered()`——指针移到行内按钮上时它一帧有一帧没有。填充矩形一律 `shrink2` 到行内（圆角 8，左右缩 6、上下缩 2），外扩的部分会被列表裁剪区切成直角。

窄窗口与长文本：同一行左右两段文字不能各自按整行宽度省略，否则窗口一缩就从中缝压到一起——任务窗口进度页的元信息、哈希行用 `put_pair`：右段先量宽，左段只占剩下的空间。底栏说明文字的可用宽度按右侧按钮的实际最左沿算（`btn_left`），别再写死「留 240」。预览窗口内容区最窄只剩两百来像素，列表的时间 / 标记 / 大小三列要整组收起，面包屑与搜索头按剩余宽度收口，加密卡片里的输入框跟卡片宽度走。任务窗口最小宽 520：窄于它，470 宽的同名冲突弹窗会顶到窗口边。

页面滚动：可滚高度是 `page_h + PAD_TOP + PAD_BOTTOM`。`Sk` 的原点自带 PAD_TOP 的留白，页面返回的高度只算到内容底边，把这段漏掉的话滚到底时最后一张卡正好被推出视口，底边和最后一行都被裁掉——看起来就是「卡片显示不全」。

#### 参数卡：可见即可用

压缩页的参数不是一张固定表单，而是「格式 + 算法」组合出来的。规则：

1. **只有当前格式与算法真正读取的参数才画卡。** 密码卡默认只在 ZIP / 7z 出现；其它格式还留着密码时（开始按钮正被它挡着）保留卡片并明确提示不支持加密，否则用户无处清空。分卷卡只在 ZIP / 7z 出现，分块与 BLAKE3 只在 CSA 出现；TAR 与单文件流没有容器选项，就不画第二张卡。线程也按同样标准：只有分块池、并行 Deflate、7-Zip `mt` 或 Zstd 原生多线程真的吃这个值时，才画线程行。
2. **支持但此刻不可调的参数保留控件，右端固定显示「—」。** 典型是 Store / LZ4 / Snappy 的等级：滑杆在、值列是横杠，不假装能调，也不整行消失导致版式跳动。7z 等级 0（Copy 方法）时的字典行同理：保留行位，数值固定「—」，并注明「等级 0 不用字典」。
3. **编码器由格式固定时不画算法网格，改画一行说明。** ZIP 固定 Deflate（等级 0–9），7z 固定 LZMA2。摆着 8 个选不动的算法，比不画更糟——用户会以为选了就生效。
4. **取值范围只有一处判定。** `Format::level_range(algo)` / `has_level` / `uses_threads` 同时供页面与引擎使用，不在两边各写一份。ZIP / 7z 的等级来自格式的 0–9，不借用当前算法的范围（Store / LZ4 的 0..0 会把等级夹成 0）。
5. **换格式或换算法时同步夹取参数**（`App::set_format` / `App::set_algo`），避免从 Zstd 22 级切到 ZIP 后留下越界值，或把「单文件流 + Store」带进任务。
6. **可见控件必须在引擎里找得到对应参数。** 曾经 ZIP / TAR 画着「校验 BLAKE3」，而引擎只有 CSA 读它；这类「假开关」不允许再出现。新增参数时先接引擎、再接界面，最后补文档矩阵。

### 5.4 页面清单

| 页面 | 入口 |
| --- | --- |
| 压缩 / 解压 | 标签栏；右键菜单 `--compress` / `--open`；拖文件到 exe |
| 密码库 | 标签栏，在「更多」里展开 |
| 引擎与硬件 | 「更多」 |
| 外观（主题 / 主题色） | 「更多」 |
| 系统集成 | 「更多」 |
| 关于 | 「更多」 |

新增一页：`app::Page` 加变体，`page_key()` 给稳定数字，`view/mod.rs` 的 `page()` 加分支，`view/` 建文件并 `use xxx::*`，`chrome.rs` 加导航项，最后补 `hooks::page()` 的 `MIO_PAGE` 映射。

行内动作：列表行尾统一用 `sk.text_action(rect, id, label, enabled)` 和 `sk.icon_action(rect, id, ic, hot)`，不要在各页内联 hover 逻辑。度量固定为高 24、字号 11.5、动作间距 2、hover 底色 `text` 22/255、圆角 6；主操作在左，删除图标永远在最右，一页只允许一个主色按钮。设计稿在 `design/preview.html` 的「设计规范 · 行内动作」页，改规范先改那一页。

### 5.5 归档操作窗口（`previewwin.rs`）

预览窗是唯一能改归档内容的地方，其他页面只负责把它打开：

- **入口**：压缩队列归档行、解压页归档行、任务完成页「打开归档」、快捷模式文件行「操作」。行内入口常显，双击或 Enter 等价。表头不再放「操作」——它对哪一行生效全看选中，多个归档时容易猜错；队列卡表头只留清空 / 当前目录 / 添加，进归档统一走行尾那个按钮。分卷组（`.z01`、`.001`）也算归档，判定要看 `volume_of`，只按扩展名会把整组当成普通文件。
- **暂存模型**：删除 / 重命名 / 添加只改内存里的 `staged`，列表和网格显示「待删除 / 已改名」标记；底部操作条显示「N 个待应用改动」，点「应用改动」才调用 `engine::rewrite::apply`。放弃即清空暂存，原归档不动。
- **ZIP 重写**：用 `zip` 的 `raw_copy_file` 保留未改动条目的原始压缩流与加密字节；删除的条目不写，改名的换名写入，新增条目重新压缩；最后写同目录临时文件并原子替换。
- **7z 重写**：解到临时目录 → 在文件系统上执行删 / 改名 / 拷入 → 用原密码、原头加密设置调用 `native::write::create_7z` 重建。临时目录的每个顶层子项分别作为输入，保证归档内顶层名不变。7z 没有字节级复制能力，大归档会明显慢于 ZIP。
- **备份**：偏好 `apply_backup`（默认开）控制写回前是否复制一份 `.bak`；界面在解压页设置区提供开关。
- **限制**：分卷归档在入口和引擎两处都禁用「应用改动」；只支持 ZIP / 7z，其他格式前端先挡。
- **拖出**：`dragout.rs` 先把选中项解到临时目录，再 `SHParseDisplayName` + `SHCreateDataObject` + `SHDoDragDrop` 交给系统；语义是复制，不改原归档，临时文件由调用方清理。
- **搜索 / 树 / 面包屑**：搜索在后台扫全包按名称过滤，结果是扁平列表；左树按需展开并自动展开当前目录的祖先；面包屑按内容区宽度收口，根名截断、深层折叠成 `…`，不会画进右侧详情栏。


## 6. 系统集成

### 6.1 文件关联（`assoc.rs`）

只写 HKCU，分三层：

1. ProgID（`HKCU\Software\Classes\MioCompression.zip`）：显示名、图标、命令行。
2. OpenWithProgids（`...\Classes\.zip\OpenWithProgids`）：进「打开方式」候选，不动用户默认。
3. DefaultIcon：只换资源管理器里显示的图标，随时可撤。

再加 RegisteredApplications 和 Capabilities，让程序出现在「设置 → 默认应用」里。这是唯一不违反 `UserChoice` 保护的做法，程序没有权限静默改默认打开方式。

### 6.2 Win11 右键菜单（`menu.rs` + `menu/` crate）

用稀疏包加 IExplorerCommand，不用 `HKCR\*\shell` 动词。后者只能进「显示更多选项」，也不会出现在「应用扩展」设置里。

包 Identity 名固定 `MioCompressionMenu`，版本 `1.0.<天>.<秒%86400>`，按安装时间递增。同名同版本重装会被系统当成冲突而不是升级。

DLL 用版本化文件名 `MioCompressionMenu-v<unix秒>.dll`，从不覆盖已加载的文件。旧版把 COM 常驻在 explorer.exe 里，覆盖后留下悬空映射，右键就崩桌面。

顶层只注册一个 `CLSID_ROOT`，靠 `EnumSubCommands` 给出「压缩 / 打开（解压）」两个子项；子项图标走 `GetIcon`，包级 App 图标在稀疏包上解析不出来，那一行会是空白。`ensure_logos` 负责补齐 UWP 需要的 `scale-*` 和 `targetsize-*` PNG 变体，缺了同样空白。

清单里 `desktop5:ItemType/@Type` 只接受 `*`、`.ext`、`Directory`、`Directory\Background`，写 `AllFilesystemObjects` 会得到 `0xC00CE169` / `0x80080204`。

注册失败时（没有开发者模式、无签名、策略拦截）自动退回 HKCU 经典动词，并把原因显示在界面上。

卸载时 `uninstall()` 先把 `Installed` 标记写成 0，再在后台退包；命令行和卸载器走 `uninstall_blocking()`，要等包真的退掉。

### 6.3 图标与缩略图

- `icons.rs` 程序化画 12 种格式的 ICO（品牌色 + 格式字形），`--make-icons <目录>` 可以单独导出。
- `shellicon.rs` 用 `SHGetFileInfoW` 加 `SHGFI_USEFILEATTRIBUTES`，按扩展名向系统要图标。
- `shellthumb.rs` 用 `IShellItemImageFactory::GetImage` 取系统缩略图。视频不解码，先解到临时目录取首帧，单文件上限 512 MB，取完立即删。
- 预览窗口按目录分页（`PAGE = 1000`），文本预览带缓存，避免每帧读盘。

## 7. 数据与持久化

| 数据 | 位置 | 说明 |
| --- | --- | --- |
| 界面偏好 / 工作状态 | `%APPDATA%\MioCompression\ui.cfg` | 纯文本 `key=value`，21 项；0.6s 节流落盘，退出强写；写盘用临时文件加 rename |
| 常用密码库 | `%APPDATA%\MioCompression\vault.dat` | `PFV1` 头加字节混淆，不是加密，界面上如实说明；每条密码带必填备注；最多 40 条，按使用次数和时间排序 |
| 右键菜单 | `HKCU\Software\MioCompressionMenu` + 稀疏包 | `ExePath` / `IconPath` / `Installed` |
| 文件关联 | `HKCU\Software\Classes\...` | 见 §6.1 |
| 提权任务 | 临时目录 | 作业文件加状态文件，任务结束即删 |

几个约定：

- 老目录 `PackForge` 在首次读取时自动迁移，迁移代码不要删。
- 偏好里的数字解析失败就保持默认，不能因为一行坏数据丢掉整套设置。
- 归档改写默认先写 `.bak`（`apply_backup`，默认开），临时文件必须与原归档同目录，rename 才是同卷原子替换。
- 删掉 `ui.cfg` 等于恢复默认，这是文档化的用户操作，不要加隐藏状态。

## 8. 检查更新（`update.rs`）

联网时机：启动时查一次，在 `App::new` 里发起，快捷模式不查；之后只有用户点「检查更新」才会再查。没有后台轮询，也没有遥测。

开关与离线：偏好项 `update_check`，默认开。关掉后除手动点击外没有任何网络行为，段标题右侧的备注会同步改成「已关闭自动检查 · 仅手动点击时联网」。

传输层用系统 WinHTTP（`Win32_Networking_WinHttp`），不引 HTTP crate。离线依赖里没有 TLS 栈，WinHTTP 自带 https、系统代理和证书链。请求要带 `User-Agent`，GitHub 对没有 UA 的请求会拒绝。

接口用网页端点而不是 API：`GET https://github.com/MioruRin/MioCompression/releases/latest`，关掉自动重定向（`WINHTTP_OPTION_REDIRECT_POLICY_NEVER`），从 302 的 `Location`（`.../releases/tag/v0.2.0`）里取 tag。没有 `/tag/` 说明仓库还没发过版；`Location` 是相对路径时补 `https://github.com` 前缀。

不用 `api.github.com` 的原因：未认证请求按出口 IP 限流，每小时 60 次。家里或公司共用出口时容易被别人用光，界面上就会显示 403 限流。网页端点只回一个 302，不消耗 API 配额，也省掉了 JSON 解析。排查方式见 §11 的网络一节。

版本比较只看前三段数字，`v0.2.0-beta` 也算有新东西；解析不出数字就当已最新，免得界面一直提示升级。

状态机 `Idle → Checking → Latest / Newer{tag,url} / Failed(msg)`，`Checking` 期间按钮禁用。线程模型与 `app/integrate.rs` 一致：起工作线程加结果通道，`App::poll_update` 每帧收；通道断开（线程 panic）要落到 `Failed`，不能让按钮停在「检查中」。

`cargo test --bins live_api -- --ignored` 会真连一次接口，拿到 tag 或「仓库还没有发布版本」都算通，用来区分网络问题和解析问题，正常情况一秒内返回。

## 9. 构建、打包与发布

### 9.1 编译配置（`packforge/.cargo/config.toml`）

- `target-cpu=x86-64-v3`。不要用 `native`，它会按构建机启用 AVX-512，到了默认关闭 AVX-512 的 12/13/14 代 CPU 上直接非法指令崩溃。blake3 和 zstd 自带运行时分发，新 CPU 仍会走快路径。
- `target-feature=+crt-static`，VC++ 运行库静态链接，目标机不用装 Redistributable。
- `[profile.release]`：`lto = "thin"`，fat 在 250 多个依赖上编译时间差一个数量级，性能差不到 5%；`codegen-units = 16`；`panic = "abort"`；`strip = true`。

### 9.2 打包

1. `packaging\build.ps1`：先编 `packforge` 的 release，再编 `menu`，然后用 ISCC 出安装包，最后在临时目录压便携包。
2. `packaging\MioCompression.iss`：按用户安装（`PrivilegesRequired=lowest`），默认目录 `%LOCALAPPDATA%\Programs\MioCompression`；可选任务 `associate` 会在安装完跑 `--register`；卸载钩子先 `--menu-uninstall` 再 `--unregister`，最后才删文件。`AppId` 固定。
3. 便携包不带安装器，右键菜单要在应用内「系统集成」页手动装，它只写 HKCU。
4. 原生引擎 `7z.dll` 与 `licenses/LICENSE-7-Zip.txt` 同时进安装包与便携包：两处清单分别写在 `build.ps1`（便携目录）和 `MioCompression.iss`（`[Files]`），新增原生组件时两边都要改，漏一处就会出现「安装版能用、便携版提示缺少引擎」。

### 9.3 版本号要同步三处

| 位置 | 字段 |
| --- | --- |
| `packforge/Cargo.toml` | `[package] version`，关于页和检查更新都读 `CARGO_PKG_VERSION` |
| `packforge/build.rs` | `FILEVERSION` / `PRODUCTVERSION` / `"FileVersion"` 字符串，资源管理器属性里看到的就是这个 |
| `packaging/MioCompression.iss` | `#define AppVersion`，安装包和应用列表里看到的是这个 |

发版流程：改完三处，跑 `build.ps1`，跑一次 `--selftest`，打 tag（如 `v0.1.2`），把 `dist\MioCompression-Setup.exe` 传到 GitHub Release。关于页的检查更新读的就是这个 tag。

### 9.4 版本控制约定

- 提交信息用中文 conventional，例如 `feat: 关于页检查更新`、`fix: 卸载后仍显示已安装`。
- 发版时除了三处版本号，还要在 `CHANGELOG.md` 顶部补一节，格式固定为新增 / 修复 / 变更。
- 许可证是 MIT，贡献代码即视为同意按同一许可证分发。
- 不提交：`target/`、`target-shot/`、`dist/`、`docs/shots/`、`docs/screenshots/`、`*.pdb`，规则在 `.gitignore`。
- `docs/backup/` 是拆分前的源码快照，只作对照，不要在那边改代码。

## 10. 测试与验证

| 手段 | 覆盖什么 |
| --- | --- |
| GitHub Actions（`.github/workflows/ci.yml`） | push / PR 时在 windows-latest 跑 `cargo check --locked` 和 `cargo test --locked --bins`，clippy 只提示不阻塞 |
| `cargo test --offline --bins` | 输出名推导、CSA 往返、提权作业文件、Zip 分块、冲突闸门、预览分页、版本比较、URL 取 tag、归档重写（ZIP / 7z 往返）等 |
| `--selftest` | 全算法往返一致性、真实吞吐、密码库 |
| `--jobtest` | 任务编排路径（CSA / ZIP / TAR / 单流） |
| `shot` 特性 + `MIO_*` | 视觉回归：把界面摆成指定状态后截图比对 |

视觉回归示例：

```powershell
cd packforge
$env:EFRAME_SCREENSHOT_TO = "C:\temp\about.png"
$env:MIO_PAGE = "about"; $env:MIO_THEME = "dark"; $env:MIO_NOANIM = "1"
cargo run --offline --features shot
```

其余钩子 `MIO_MODAL` / `MIO_PICKER` / `MIO_CONFLICT` / `MIO_TOAST` / `MIO_DROP` / `MIO_BUSY` / `MIO_TASK` / `MIO_QUICK` / `MIO_TASKSHOT` / `MIO_ACCENT` / `MIO_FOLLOW` 见 `app/hooks.rs`；预览窗与队列另有 `MIO_PREVIEW` / `MIO_PVSHOT` / `MIO_PV_DIR` / `MIO_PV_STAGE` / `MIO_PV_WAIT` / `MIO_QSEL` / `MIO_QPV`。它们只在 `shot` 特性下参与编译，不要当成后门搬进主流程。

改完至少跑 `cargo check --offline` 和 `cargo test --offline --bins`，有界面改动再截一张改动页的图看一眼。

## 11. 踩过的坑（按现象查）

### 窗口与 DWM

- 四周 8px 白边、失焦才出现：不要开 `with_transparent(true)`。per-pixel alpha 之后 GL 没覆盖到的边缘会露出窗口类的默认背景刷，DWM 重画就白一圈。圆角交给 `DWMWA_WINDOW_CORNER_PREFERENCE`。
- 凭空长出系统标题栏、四周白边，对话框关掉又消失：`IFileDialog::Show` 阻塞在 UI 线程上，系统判定窗口未响应并画了幽灵框。对话框要在工作线程里 `Show()`（见 `sysdlg.rs`），并且 `set_parent(owner)`，否则不居中、任务栏多一项、点主窗口还会被压下去。
- 标题栏返祖：winit 偶尔把 `WS_CAPTION` 写回来，每帧用 `winfx::ensure_no_caption()` 兜一次。
- 窗口句柄过期：从安全桌面回来之后系统可能重建窗口，`sys.hwnd` 每帧从 `frame.window_handle()` 重新认领。句柄换了要把 `chrome_applied` 置空，重新下发样式。
- 白闪：句柄没变的帧不要重复下发 `ViewportCommand::Decorations(false)`，winit 处理它必然调一次 `SetWindowPos`。
- 截图截不到 GL 之外的内容：`EFRAME_SCREENSHOT_TO` 只截 framebuffer，系统对话框和资源管理器要用 GDI 的 `CopyFromScreen`。

### egui

- 用 `ui.horizontal/vertical` 拼版一定歪，`item_spacing` 加上取整误差会累积，页面层统一绝对定位。
- 覆盖层不能用 `egui::Area`，sizing pass 会把画笔设成渐变到透明，`set_opacity` 救不回。
- 自绘滚动比 `ScrollArea` 可靠。这里的用法是先 allocate 再自绘，ScrollArea 会把内容放到错误的 y；系统浮动条 3px 也太细抓不住。统一用 `layout::scroll_begin/scroll_end`。
- 弹层上的 `Response::hovered()` 在行边缘会一帧有一帧没有，动画跟着闪，改用指针坐标自己判命中。
- 颜色过渡要每帧 `request_repaint()`，否则鼠标不动时会停在半透明那一格。

### Shell 与注册表

- 默认打开方式勾选后过一两秒又自己取消：`UserChoice` 的 `LastWriteTime` 是 FILETIME，但 Hash 计算和系统校验都按 **UTC** 解释。用 `GetLocalTime` 再转 `SystemTimeToFileTime` 在东八区会整体偏 8 小时，Hash 必然对不上。只用 UTC。另外只给主扩展名写 `UserChoice`，不要给 `.z01–.z99` / `.001–.099` 批量写，系统会把分卷扩展名上的无效项当成篡改。
- 系统仍拒绝默认程序：`UserChoice` 受保护，写后要重新读出来核对；被改回去时不要循环重试，直接提示用户去「设置 → 默认应用」。
- 预览网格里图标是黑方块：`ICONINFO` 的字段顺序是 `fIcon, xHotspot, yHotspot, hbmMask, hbmColor`，写反会把 1bpp 掩码当彩色位图。掩码存在时必须参与 alpha 合成，见 `shellicon.rs`。
- 卸载后仍显示已安装：`open_subkey` 拿到的是只读句柄，`set_value` 会静默失败，写标记要用 `open_subkey_with_flags(KEY_READ | KEY_WRITE)`。另外 `installed()` 要两个判据同时成立：自己的 `Installed=1`，且 `HKCU\Software\Classes\PackagedCom\Package\MioCompressionMenu_*` 存在，缓存 0.7s。否则从系统设置里移掉的包会让界面一直说已安装。
- 右键菜单装了不出现：先重启资源管理器；还没有就看是否退回了经典动词（界面会提示），以及清单 `ItemType` 是否只用了 `*` / `.ext` / `Directory` / `Directory\Background`。
- 菜单那一行图标空白：包级 App 图标在稀疏包上解析不出来，图标必须走 `GetIcon` 加 `ensure_logos` 生成的 `scale-*` / `targetsize-*` 变体。
- 重装被当成冲突：包 Identity 版本要按安装时间递增，DLL 文件名要版本化。

### 构建与打包

- 离线构建依赖本机 `~/.cargo/registry` 里的缓存。加新依赖前先确认缓存里有，否则 `--offline` 会直接失败。新增 `windows-sys` 能力只需要在 features 里开对应模块。
- 找不到 `rc.exe` 时 `build.rs` 只警告不失败，这时 exe 没有图标和版本资源，资源管理器里显示成白纸。
- Inno Setup 7 可能装在用户目录，`build.ps1` 会在 `%LOCALAPPDATA%\Programs` 和 `Program Files` 里找 `ISCC.exe`。
- 便携包和安装包都要带 `menu\MioCompressionMenu.dll` 和 `res\` 里的清单图标，缺一个右键菜单就装不上。

### 网络

- GitHub 的未认证 API 按出口 IP 限流，60 次每小时，超了返回 403。这不是本机故障，公司、校园、运营商 NAT 共用出口时尤其容易撞上。所以检查更新改走网页端点的 302；以后要加 API 调用，先想清楚配额。
- 网页端点同样要求 `User-Agent`，没有 UA 会被拒。
- 仓库还没发 Release 时会 302 到 `/releases` 或者 404，属于正常状态，不要当成解析失败。

## 12. 编码约定

- 注释、错误文案、文档都用中文。错误信息写给用户看，不暴露 Rust 类型名。
- 不为「以后可能」建抽象。一次性逻辑就写在调用处，不专门造 trait、泛型或配置项。
- 错误走 `anyhow` 加 `Fail::classify`（取消 / 密码 / 权限 / 其它），界面按类型决定弹窗，不要用 `msg.contains("拒绝访问")` 这种子串判断。
- 新增系统调用优先用已经引入的 `windows-sys` 模块；`std::process::Command("explorer")` 能解决的不要引 COM。
- 后台任务统一用线程加通道加每帧轮询，UI 线程上只做常量时间的活。
- 只写 HKCU。需要管理员的操作走提权子进程，并在界面上说明原因。
- 注释写为什么这么做、踩过什么坑，不复述代码在干什么。

## 13. 排错手册

| 现象 | 先看哪里 |
| --- | --- |
| 启动即退、没有窗口 | 是不是带了 `--selftest` / `--register` 一类参数，`cli::handle()` 处理完就退出 |
| 界面一片黑或白 | `MIO_THEME` 是否设错；`theme::pal()` 和 `clear_color` 是否一致 |
| 任务卡在 0% 不动 | 是否在等同名冲突决策（`Conflicts` 闸门），或者提权状态文件没更新 |
| 窗口未响应 | 是否有阻塞调用跑在 UI 线程：系统对话框、PowerShell、网络、大目录统计 |
| 解压出乱码文件名 | `archive.rs` 的编码回退，顺序是 UTF-8 → GB18030，不能只按 UTF-8 读 |
| 检查更新总是失败 | `cargo test --bins live_api -- --ignored` 区分网络和解析；403 是限流 |
| 卸载后「应用」里还有 | 安装包 AppId 是否被改；`Installed` 标记和包键是否一起清掉 |

## 14. 已知限制

- README 里的结构图早于模块拆分，新增文件以本文为准。
- 只支持 Windows 10/11 x64，ARM64 没验证过，`x86-64-v3` 编译目标也不适用。
- 预览内置解码 PNG / JPEG / GIF / WebP，动图只取第一帧；其余格式交给系统缩略图或者显示元信息。
- 检查更新只比版本号，不下载安装包，打开 Release 页由用户自己决定。
- 0.2.0 引入 `7z.dll`，已接入加载、格式探测、列条目、7z 创建（AES-256、`-hp` 头加密、分卷、固实 / 字典）、`.001` 分卷读取、RAR 分卷解压，以及 ISO / CAB / LZH / CPIO / DEB / RPM / WIM 的预览与整包解压。
- RAR 分卷解压依赖 `7z.dll` 的 `IArchiveOpenVolumeCallback`，加密分卷通过 `ICryptoGetTextPassword` 取密码，`-p` 与 `-hp` 都支持；单卷加密 RAR 仍由 `unrar` 处理。
- 不提供裸 exe：程序依赖同目录的 `7z.dll`，只拿走一个 exe 会提示缺少引擎。
- 归档内编辑只支持 ZIP / 7z，分卷归档禁用「应用改动」。7z 是解出重建，耗时和磁盘占用都高于 ZIP 的字节级重写；加密 7z 重建沿用原密码与头加密，但重新压缩后的字节不再与旧包相同。
