# 开发指南

[项目首页](README.md) · [配置与命令行](docs/CONFIG.md) · [变更记录](CHANGELOG.md)

本指南对应 **MioCompression 0.7.0**。仓库包含主程序、独立自解压器与菜单组件三个 Rust 工程。`packforge` 生成桌面程序，`menu` 生成 Windows 11 资源管理器菜单 DLL。修改界面通常只需构建前者，验证安装和系统集成时需要两者。

## 在 Windows 上构建

准备 Rust stable 的 `x86_64-pc-windows-msvc` 工具链、Visual Studio C++ 生成工具和 Windows SDK。制作发行包还需要 Inno Setup 7。确认仓库包含 [7z.dll](packforge/native/x64/7z.dll) 和 [7-Zip 许可证](packforge/native/LICENSE-7-Zip.txt)。

在仓库根目录打开 PowerShell，进入各工程运行 Cargo。进入 `packforge` 能让 Cargo 读取该目录的 [构建配置](packforge/.cargo/config.toml)。分发版使用 `x86-64-v3` 并静态链接 CRT，请勿把本机专用指令集带入发布包。

```powershell
Push-Location .\packforge
cargo check --locked
cargo test --locked --bins
cargo run --locked
Pop-Location

Push-Location .\menu
cargo check --locked
Pop-Location
```

运行桌面程序后关闭窗口，终端才会继续执行。首次构建需要下载依赖，缓存完整后可加 `--offline`。若应用缺少图标或文件版本，先检查构建日志中的 `rc.exe` 资源编译步骤。

## 从界面找到源码

![0.3.3 的性能与引擎页，显示硬件检测及编码后端](docs/images/engine-dark.png)

以下路径从 [packforge/src](packforge/src) 开始。排查某个界面动作时，先找到入口，再沿着任务参数检查引擎。

| 想修改的行为 | 首先查看 | 相关代码 |
| --- | --- | --- |
| 启动、命令行、窗口状态 | `main.rs`、`cli.rs` | `app/mod.rs`、`prefs.rs`、`winfx.rs` |
| 导航和工作区布局 | `app/view/desk.rs` | `app/inputs.rs`、`app/view/extract.rs` |
| 文件列表、压缩参数和历史记录 | `app/view/desk/files.rs`、`parameters.rs`、`history.rs` | `app/queue.rs`、`app/job.rs` |
| 主题、动画和交互 | `theme.rs`、`widgets.rs` | `layout.rs`、`app/view/appearance.rs`、`syscolor.rs` |
| 任务进度、冲突和密码追问 | `app/taskwin.rs`、`app/view/modals.rs` | `app/job.rs`、`engine/progress.rs`、`engine/conflicts.rs` |
| 目录树、搜索、内容预览 | `app/previewwin.rs` | `preview/list.rs`、`preview/peek.rs`、`app/dragout.rs` |
| 暂存与写回 | `engine/rewrite.rs` | `app/previewwin.rs`、`engine/fsutil.rs` |
| 密码库 | `app/view/vault.rs` | `vault.rs`、`prefs.rs` |
| 文件关联、右键菜单 | `app/view/integrate.rs`、`app/integrate.rs` | `assoc.rs`、`menu.rs`、[菜单工程](menu/src/lib.rs) |
| 检查更新、版本展示 | `update.rs`、`app/view/about.rs` | `packforge/Cargo.toml`、`packforge/build.rs`、`packaging/MioCompression.iss`（相对仓库根目录） |

## 界面规范

主窗口、快捷模式、归档管理、任务中心、设置页和所有弹层均遵守以下要求。实现前查阅[控件规格和共享函数](docs/DESIGN.md)，修改通用行为时同步更新该文档和截图用例。

### 先按操作含义选控件

| 用户意图 | 应用方式 | 验收要点 |
| --- | --- | --- |
| 切换页面 | 侧栏用当前项标记，横向导航用文字和短下划线 | 设置与系统集成的子页层级清晰，悬停不改变当前页 |
| 修改单个参数 | 少量互斥值用紧凑分段，多项或可搜索值用下拉 | 主题、转换格式、压缩偏好按内容限宽。选中项在移开指针后仍能辨认 |
| 开关或多选 | 独立布尔项用方形滑动开关，多选列表用复选框 | 文本与控件共同响应一次点击，禁用项不可触发 |
| 执行操作 | 每个操作区只突出一个实心主按钮。次要操作用图标配文字，纯图标给出提示 | 返回、浏览、添加、预设不重复套框。危险动作标出对象及范围，确认时使用警示色 |
| 编辑数值 | 滑杆旁显示右对齐的只读数值。独立精确输入使用数值框 | 拖动时控件位置固定，数值、单位与警告互不遮挡 |

### 排版与交互状态

- 保留暖灰、樱粉和薄荷配色、1 点微圆角、线性图标和现有字体。尺寸均为逻辑点。页面左右内边距 18，标准控件高 32，同组间距 8，组间 16。标题、正文、提示分别使用 21、14、12–13 点。用留白和细分隔线分组。
- 压缩与解压的开始按钮固定在右侧参数区底部，和表单共用背景及对齐线。表单内容独立滚动。快捷模式要给底部操作留出空间。任务中心各工具共用参数列与操作位置。
- 文件表共用名称、类型、大小和行尾操作列，行高 39。大小右对齐，长名称省略并提供完整提示。目录树保留缩进、展开箭头和层级连线，避免再加一份归档文件明细。切换条目不自动开启预览栏。
- 下拉触发器展示当前值和方向箭头，菜单选中项用稳定底色和可用的勾选位，悬停底色更轻。键盘焦点必须可见。滚动条独占侧边空间，滚动后仅可点击可见行，超长文本不得盖住操作图标。
- 弹窗标题、正文和尾部操作对齐。内容少时收紧高度，超限只滚动列表。常用密码按备注识别，默认遮挡，重新打开时恢复遮挡。独立选择器最多显示五行，解压追问内最多四行。关闭、取消和 Esc 不应误提交。

### 窗口与系统对话框

由 `winfx::prepare` 在窗口创建时绑定消息处理，销毁时解除。窗口样式、非客户区尺寸与激活状态随 Windows 消息更新。禁止逐帧重设窗口样式或靠定时器反复重绘标题栏。文件选择统一经过 `App::pick` 和 `run_pick`，工作线程绑定发起窗口的 HWND，返回时核对原窗口再应用结果。

### 界面变更验收

1. 在仓库根目录运行 `python docs/shots/matrix.py matrix`。对照浅色与深色截图，复核窄窗口、空列表、长文件名、下拉展开、弹窗、任务失败和快捷模式。使用示例数据，截图留在本地。
2. 交互检查涵盖悬停、选中、禁用、键盘焦点、滚动和取消。检查 100%、125%、150%、200% 缩放，以及暖灰、樱粉和薄荷三套配色。记录实际覆盖范围。
3. 从主窗口和归档管理分别唤起系统选择器，验证打开、取消、确认、切回窗口、最大化和还原。检查单层标题栏、父窗口模态状态与焦点恢复。截图回归无法替代系统窗口交互检查。

### 工作区与弹窗实现

主工作区按可用宽度安排文件列表和设置。窄窗口会收起导航，归档窗口会协调左右面板的显示。主窗口、任务窗口与归档管理各有自己的 viewport，弹窗应挂在发起动作的窗口上。覆盖层使用 `layout::overlay_ui`，自绘区域使用 `Sk`。

- 颜色来自 `Pal`，明暗模式与暖灰、樱粉、薄荷配色分开保存。应用内控件使用 `theme::RADIUS`，原生窗口由 `winfx` 请求 Windows 小圆角。
- `widgets::check` 与 `check_cell` 共享 15 × 15 方框、主题色对勾和 26 高的点击区。点击文字也要触发一次状态更新，禁用行不能响应。格式分组后仍按 `assoc::KINDS` 的原始下标提交关联。
- `paint_switch` 的轨道为 28 × 14。密码输入框右侧给 `reveal` 留出按钮区域，分别检查文本编辑区和控件外框的位置。
- `sidebar_motion` 控制约 220 ms 的面板过渡。中途反向切换应从当前宽度继续。设置选项卡使用 `segmented_ex` 的导航样式。
- 新增页面时检查 `Page`、`desk.rs` 的导航与工作区分发、`app/hooks.rs` 的截图映射。新增压缩参数时同步核对各格式参数持久化、提权作业、命令行和[参数说明](docs/CONFIG.md)。

## 任务如何运行

1. `app/job.rs` 的 `start` 或 `start_verify` 整理输入，再由 `begin_job` 记录任务并提交。校验、解压和压缩各有独立模式。
2. `engine/job.rs` 在工作线程上执行。`JobOptions` 传递格式、源路径、输出和参数，`Conflicts` 带入目录布局与同名文件决策。
3. `Progress` 记录总量、当前文件和最近 600 行状态。界面根据版本号决定是否复制行快照。引擎缺少单文件总量时，界面只显示已知进度。
4. 界面通过 `poll` 接收事件，完成后进入 `finish_ok` 或 `finish_fail`。当前会话的任务历史最多 50 条，与进度行缓存分开。

| 工作线程正在执行 | 等待用户补充信息 |
| --- | --- |
| ![有当前文件进度时的快捷任务窗口](docs/images/quick-task-progress.png) | ![任务窗口内的密码弹窗](docs/images/password-prompt.png) |

**冲突与取消**　工作线程可以等待覆盖、跳过或取消的回答，界面线程应继续绘制并接收输入。关闭弹窗也要结束这次等待。取消通过进度对象传递，实际响应点取决于编码块和后端回调。检查临时输出是否清理，同时保护此前存在的目标文件。

**权限不足**　`app/elevate.rs` 与 `engine/elevate.rs` 负责父子进程交接。父进程通过 `runas` 启动同一程序，子进程读取作业并回传进度。`--extract-job` 是历史入口名，实际模式来自作业。父窗口继续处理交互，已提权任务失败时避免再次请求提权。

**批量解压**　检查四种 `Route`，尤其是不同源目录、同名归档和已存在的目标。当前解压循环遇到未处理错误可能提前返回。回归测试应验证已完成的输出、失败项与尚未处理的输入。

## 编码与归档

### 按格式追踪

| 格式 | 入口 | 验证重点 |
| --- | --- | --- |
| ZIP | `engine/zipwrite.rs`、`engine/archive.rs` | 并行 Deflate 的块顺序、CRC、空文件、ZIP64、加密与分卷路径 |
| 7z | `engine/native/write.rs`、`engine/sevenz.rs` | 仅存储、固实、字典、头加密、空目录、修改时间与跨卷读取 |
| RAR | `engine/rar.rs`、`engine/native/` | RAR4 / RAR5、固实、缺卷、密码错误与分卷回调 |
| CSA | `engine/csa.rs`、`engine/algo.rs` | 块索引、解码长度、CRC32、可选整包 BLAKE3 |
| TAR 与单文件流 | `engine/job.rs`、`engine/algo.rs` | 目录打包、后缀、单文件限制和 Zstd 线程参数 |
| ISO、CAB、LZH、CPIO、DEB、RPM、WIM | `engine/native/`、`preview/list.rs` | 列目录、整包解压和提取选中项 |

`Format::level_range`、`has_level`、`uses_threads` 决定界面和引擎接受的参数。特别测试从 Store、LZ4 或 Snappy 切到 ZIP / 7z 的情况，保留格式自己的 0–9 等级范围。

### CSA 文件结构

多字节整数使用小端序。读取器和写入器共用 [csa.rs](packforge/src/engine/csa.rs) 的常量。变更格式时需补旧文件读取和新文件往返测试。

| 偏移 | 内容 |
| --- | --- |
| 0 | 8 字节魔数 `PFARC\0\0\x01` |
| 8 | 算法编号 u8、标志 u8、等级 i8、保留字节 |
| 12 | 块大小 u32 |
| 16 | 原始长度 u64 |
| 24 | 块数 u32、保留字段 u32 |
| 32 | 每块 12 字节索引，依次为压缩长度、原始长度、CRC32，均为 u32 |
| 索引之后 | 按索引顺序连续排列的压缩块 |
| 文件末尾 | 启用整包校验时追加 32 字节 BLAKE3 |

标志位 0 表示 TAR 载荷，位 1 表示附带整包哈希。分块默认 4 MiB，各块独立编码。校验时要区分块损坏、文件截断和尾部哈希不匹配。

### 7-Zip 原生接口

发行包从程序目录加载 `7z.dll`，开发环境还可使用仓库内 `packforge/native/x64` 的副本。先检查引擎能否加载，再核对格式处理器、`Open` 和各条目回调的结果。保留原始 HRESULT，便于区分缺少处理器与数据损坏。

- **创建**　`IOutArchive::UpdateItems` 需要能够写入、定位和修改长度的输出流。目录应单独上报，以保留空文件夹。对不认识的条目属性返回空 `PROPVARIANT` 和 `S_OK`。
- **编码选项**　通过一次 `ISetProperties` 调用传入等级、线程及头加密等属性。分开调用可能重置之前的设置。等级 0 跳过字典，头加密必须有密码。
- **跨卷**　RAR 回调须通过 `kpidName` 返回首卷名称，`GetStream` 的文件名按以零结尾的宽字符串读取。7z 字节分卷走 `archive::join_volumes`，在临时目录合并，进程内最多缓存两组。
- **错误映射**　区分需要密码、密码错误、缺卷和一般数据错误。头加密归档应允许用户在原窗口解锁后重新读取。
- **校验**　`engine/verify.rs` 将归档测试与文件哈希计算分开。原生测试使用 `testMode`。分卷哈希针对用户选中的文件。

### 浏览、拖出与写回

`preview::load_dir` 按目录请求数据，每页 1000 项。ZIP 切换目录时会重新扫描条目，性能排查应分别测首次打开、重复导航、翻页和内容预览。不要把合并分卷缓存当作目录索引。

树节点的展开与进入是两个动作。折叠时隐藏整个后代分支，保留同级分支的状态。指定条目优先于自动进入唯一顶层目录。拖出使用临时文件和系统拖放，完成后检查临时文件生命周期。

添加、删除和改名暂存在内存。应用变更时，ZIP 尽可能原样复制未修改条目的压缩流，7z 解出后重建。验证放弃改动、写回前备份、错误时保留原件、加密设置以及分卷只读限制。

## Windows 集成

[菜单工程](menu/src/lib.rs) 提供 `IExplorerCommand`，应用侧 `menu.rs` 处理安装和卸载。保持菜单 DLL 文件名的版本隔离，避免覆盖已加载的版本。资源管理器菜单缺失时，先核对 `menu`、`res` 和当前用户的注册状态，再检查稀疏包部署结果。

文件关联和默认打开方式是两个操作。Windows 可能拒绝更改默认应用，写入后应重新读取实际状态，必要时引导用户打开系统设置。测试时使用独立账户，记录原关联，完成后还原。

`update.rs` 从 GitHub `releases/latest` 的重定向目标解析版本。新版发布后应核对最新标签、关于页版本和安装程序属性。程序只提示更新，下载由用户决定。

## 截图与验证

仓库图片来自 `shot` 特性。以下示例在独立 PowerShell 会话运行，临时配置目录让截图不读取日常使用的密码库。生成完毕后关闭该会话，避免环境变量影响后续操作。

```powershell
Set-Location .\packforge
cargo build --locked --features shot
$env:APPDATA = Join-Path $env:TEMP ("MioDocs-" + [guid]::NewGuid())
New-Item -ItemType Directory -Path $env:APPDATA | Out-Null
$env:MIO_PAGE = "integrate"
$env:MIO_THEME = "dark"
$env:MIO_W = "1120"
$env:MIO_H = "740"
$env:MIO_NOANIM = "1"
$env:EFRAME_SCREENSHOT_TO = Join-Path $env:TEMP "MioCompression-integration.png"
.\target\debug\MioCompression.exe | Out-Host
```

| 要查看的状态 | 环境变量 |
| --- | --- |
| 压缩、解压、设置 | `MIO_PAGE=compress`、`extract`、`settings`、`appearance`、`engine`、`integrate`、`about` |
| 明暗、配色、窄窗口 | `MIO_THEME=light` 或 `dark`，`MIO_PALETTE=warm`、`pink` 或 `mint`，`MIO_CUSTOM=1` 展开自定义区，配合 `MIO_W` 和 `MIO_H` |
| 归档管理 | `MIO_PVSHOT=1`、`MIO_PREVIEW` 指向示例包，`MIO_ENTRY` 指定包内路径，`MIO_WAIT_CONTENT=1` |
| 进度和结果 | `MIO_TASKSHOT=1`，`MIO_TASK=run`、`done` 或 `fail` |
| 密码追问 | 失败任务配合 `MIO_PWASK=save` 或 `pick`，需要示例密码库时设置 `MIO_DEMO_VAULT=1` |

静态截图应逐张核对标题版本、路径、文字截断和滚动区域。动画和键盘焦点需要额外测试。提交图片前移除个人信息，只使用示例文件。正式发行包使用默认特性。

## 数据写回要求

- ZIP 编辑须先写同目录临时文件。加密条目必须验证原密码，保留的加密内容与新增文件使用 AES-256 写入。混合归档保留原明文条目的状态。替换前回读全部输出，核对名称、大小、加密标志及内容。错误密码、校验失败和取消都不得替换原包。
- 密码库的写操作必须在同一把跨进程文件锁内读取最新快照、按记录身份修改并原子替换。不能以旧窗口的行号修改新快照。写入失败时保留原状态并提示错误。达到 40 条时先从原记录中移除最久未使用的条目。
- 提交前在两个工程运行 `cargo fmt --all -- --check` 和 `cargo clippy --locked --all-targets --all-features -- -D warnings`。主程序还需分别执行默认及 shot 特性的单元测试。

### 主题与测试

按页面和当前明暗模式调用 `Colors::resolve`。优先使用页面覆盖值，随后查找全局值，最后采用预设。每组覆盖值包含四个颜色，分别控制页面、侧栏、主操作和标记。独立窗口按各自的页面范围取色。组件只消费 `Pal`，成功、警告、错误和关闭按钮的状态色独立于自定义项。详见[界面规范](docs/DESIGN.md)。

常规测试会访问 GitHub 检查更新。临时离线时可运行 `cargo test --locked --bins -- --skip live_api_reachable`，正式发布检查保留联网测试。

## 打包与发布

在仓库根目录运行以下命令。脚本将分别构建两个工程，再生成安装版和便携包。

```powershell
powershell.exe -NoProfile -ExecutionPolicy Bypass -File .\packaging\build.ps1
Get-FileHash .\dist\MioCompression-Setup.exe, .\dist\MioCompression-Portable.zip
```

1. 同步 `Cargo.toml`、`Cargo.lock`、`build.rs` 和 `packaging/MioCompression.iss` 的主程序版本。检查图标、文件版本和 `--version`。
2. 运行 [CI](.github/workflows/ci.yml) 对应的主程序编译检查、单元测试及菜单编译检查。静态检查须零警告。
3. 将便携包解到新的空目录，确认 `7z.dll`、`licenses`、`menu` 和 `res` 完整。运行 `.\MioCompression.exe --selftest | Out-Host` 与 `.\MioCompression.exe --jobtest | Out-Host` 并核对退出码。
4. 在测试账户验证安装、升级、右键菜单、卸载和关联恢复。测试普通文件、长路径、加密归档、分卷及取消后的输出。
5. 更新文档与截图。发布标签指向测试过的提交，附安装版、便携版和 `SHA256SUMS.txt`。上传后再比对哈希与最新版本入口。

### 自动验包与发布草稿

在仓库根目录用 PowerShell 7.4 或更新版本运行 `./packaging/release.ps1`，完成测试、构建、校验清单核对、便携包解压和两项自检。已构建后可用 `-VerifyOnly` 单独验包。脚本在 `dist/<版本号>/` 保留已验证产物。

使用 `-UploadDraft` 需要 GitHub CLI 已登录，当前提交已推送到 origin/main 且没有已跟踪改动。脚本从 CHANGELOG.md 提取对应版本，创建草稿并回下载三个附件核对 SHA-256。检查通过后再人工发布，已有版本不覆盖。分发文件如需签名，应在生成校验清单之前完成并检查签名状态。

## 第三方组件

依赖版本以 [Cargo.toml](packforge/Cargo.toml) 与 [Cargo.lock](packforge/Cargo.lock) 为准。分发原生引擎时保留 [7-Zip 许可文件](packforge/native/LICENSE-7-Zip.txt)。项目自身的 [MIT 许可证](LICENSE) 不替代第三方组件的许可。

- 桌面界面与系统接口使用 eframe、egui、image、rfd、windows-sys、winreg 等。
- 编码和归档处理使用 Zstandard、Brotli、XZ、BZip2、LZ4、Snappy、Deflate、zip、tar、sevenz-rust2、unrar 及 7-Zip。
- 并行任务、映射和校验依赖 Rayon、memmap2、CRC32、BLAKE3 与 SHA-256 等实现。

<details>
<summary>算法出处、上游实现与致谢</summary>

### 压缩算法

| 算法 | 算法出处 | 本工程使用的实现 |
| --- | --- | --- |
| Zstandard | [facebook/zstd](https://github.com/facebook/zstd) · [官网](https://facebook.github.io/zstd/) | [gyscos/zstd-rs](https://github.com/gyscos/zstd-rs)（`zstd` 0.13，`zstdmt` 多线程） |
| Brotli | [google/brotli](https://github.com/google/brotli) · [规范 RFC 7932](https://www.rfc-editor.org/rfc/rfc7932) | [dropbox/rust-brotli](https://github.com/dropbox/rust-brotli) |
| XZ / LZMA2 | [tukaani-project/xz](https://github.com/tukaani-project/xz) · [官网](https://tukaani.org/xz/) | [alexcrichton/xz2-rs](https://github.com/alexcrichton/xz2-rs) |
| BZip2 | [sourceware.org/bzip2](https://sourceware.org/bzip2/) | [alexcrichton/bzip2-rs](https://github.com/alexcrichton/bzip2-rs) |
| LZ4 | [lz4/lz4](https://github.com/lz4/lz4) | [pseitz/lz4_flex](https://github.com/pseitz/lz4_flex) |
| Snappy | [google/snappy](https://github.com/google/snappy) | [BurntSushi/rust-snappy](https://github.com/BurntSushi/rust-snappy) |
| Deflate | [zlib](https://zlib.net/) · [RFC 1951](https://www.rfc-editor.org/rfc/rfc1951) | [rust-lang/flate2](https://github.com/rust-lang/flate2)（`miniz_oxide`） |
| PPMd（仅解压） | [7-Zip PPMd SDK](https://www.7-zip.org/sdk.html) | 由 `sevenz-rust2` 内的 PPMd 实现提供 |
| RAR（仅解压） | [RARLAB](https://www.rarlab.com/)（算法专有） | [muja/unrar.rs](https://github.com/muja/unrar.rs)（封装官方 unrar 源码） |

### 归档容器

| 用途 | 组件 |
| --- | --- |
| ZIP 读写（含 WinZip AES 解密） | [zip-rs/zip2](https://github.com/zip-rs/zip2) |
| TAR 读写 | [alexcrichton/tar-rs](https://github.com/alexcrichton/tar-rs) |
| 7z / PPMd / AES-256 解压 | [`sevenz-rust2`](https://crates.io/crates/sevenz-rust2) |
| RAR4 / RAR5 解压、固实包 | [muja/unrar.rs](https://github.com/muja/unrar.rs) |

### 校验

| 用途 | 组件 |
| --- | --- |
| 整文件校验 BLAKE3 | [BLAKE3-team/BLAKE3](https://github.com/BLAKE3-team/BLAKE3) |
| 分块校验 CRC-32（硬件加速） | [srijs/rust-crc32fast](https://github.com/srijs/rust-crc32fast) |

### 界面与基础设施

| 用途 | 组件 |
| --- | --- |
| 界面与渲染 | [emilk/egui](https://github.com/emilk/egui)、[eframe](https://github.com/emilk/egui/tree/master/crates/eframe) |
| 并行调度 | [rayon-rs/rayon](https://github.com/rayon-rs/rayon) |
| 字形光栅化（格式图标） | [alexheretic/ab-glyph](https://github.com/alexheretic/ab-glyph) |
| PNG / JPEG 解码（预览） | [image-rs/image](https://github.com/image-rs/image) |
| 系统文件对话框 | [PolyMeilex/rfd](https://github.com/PolyMeilex/rfd) |
| 内存映射 | [RazrFalcon/memmap2-rs](https://github.com/RazrFalcon/memmap2-rs) |
| 错误上下文 | [dtolnay/anyhow](https://github.com/dtolnay/anyhow) |
| CPU 拓扑探测 | [seanmonstar/num_cpus](https://github.com/seanmonstar/num_cpus) |

### 系统集成

| 用途 | 组件 |
| --- | --- |
| Win32 API（WinHTTP、Shell、GDI、注册表） | [microsoft/windows-rs](https://github.com/microsoft/windows-rs)（`windows-sys` 0.59 / `windows` 0.58） |
| 注册表读写 | [gentoo90/winreg-rs](https://github.com/gentoo90/winreg-rs) |

</details>

### 自解压模块

`packforge/sfx` 是独立的 Windows x64 Rust 工程。主程序的 build.rs 在编译时构建其 release 版本并嵌入。解压模块只负责用户确认后的解压，禁止自动启动归档内容。修改尾部格式时同时更新 engine/sfx.rs 与 sfx/src/unpack.rs，运行 standalone_roundtrip，并在 sfx 目录单独执行 cargo fmt 和 cargo clippy。

自解压器与主程序共用 `sfx/src/controls.rs`，独立解压器只读取自身附带的归档。创建时先更新临时 EXE 图标资源，然后写入 64 × 64 RGBA 窗口图标、归档数据和 MIOSFX02 尾部。测试时设置 `MIO_SFX_TEST_OUT` 为已有目录可导出两份测试样包。

解压到同卷临时目录后先解决所有冲突，再提交移动。已有目录合并，文件与目录冲突时禁止覆盖。覆盖仅替换普通文件，拒绝重解析点。提交阶段按条目移动，写入失败时不保证整个目录回滚。
