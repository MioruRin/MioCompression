# 开发指南

[项目首页](README.md) · [配置与命令行](docs/CONFIG.md) · [变更记录](CHANGELOG.md)

本指南对应 **MioCompression 1.0.1**。仓库包含主程序、独立自解压器、菜单组件及配套服务包。`packforge` 生成桌面程序，`menu` 生成 Windows 11 资源管理器菜单 DLL。修改界面通常只需构建前者，验证安装和系统集成时需要两者。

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

在「设置 → 性能与引擎」查看计算机配置、工作线程、界面渲染和算法后端。

以下路径从 [packforge/src](packforge/src) 开始。排查某个界面动作时，先找到入口，再沿着任务参数检查引擎。

| 想修改的行为 | 首先查看 | 相关代码 |
| --- | --- | --- |
| 启动、命令行、窗口状态 | `main.rs`、`cli.rs` | `app/mod.rs`、`prefs.rs`、`winfx.rs` |
| 导航和工作区布局 | `app/view/desk.rs`、`app/view/desk/navigation.rs` | `app/commands.rs`、`app/picker.rs`、`app/inputs.rs`、`app/destination.rs` |
| 文件列表、压缩参数与队列 | `app/view/desk/files.rs`、`parameters.rs` | `services/queue.rs`、`services/tasks.rs`、`app/job.rs` |
| 主题、动画和交互 | `theme.rs`、`widgets.rs` | `layout.rs`、`app/view/appearance.rs`、`syscolor.rs` |
| 任务进度、冲突和密码追问 | `app/taskwin.rs`、`app/view/modals.rs` | `app/job.rs`、`engine/progress.rs`、`engine/conflicts.rs` |
| 目录树、搜索、内容预览 | `app/previewwin.rs` | `preview/list.rs`、`preview/peek.rs`、`app/previewwin/transfer.rs` |
| 暂存与写回 | `engine/rewrite.rs` | `app/previewwin.rs`、`engine/fsutil.rs` |
| 密码库 | `app/view/vault.rs` | `vault.rs`、`prefs.rs` |
| 文件关联、右键菜单 | `app/view/integrate.rs`、`app/integrate.rs` | `assoc.rs`、`menu.rs`、[菜单工程](menu/src/lib.rs) |
| 检查更新、版本展示 | `update.rs`、`app/view/about.rs` | `packforge/Cargo.toml`、`packforge/build.rs`、`packaging/MioCompression.iss`（相对仓库根目录） |

## 界面规范

**0.9.0 R12 是长期设计基准。** 新增功能、页面、状态和独立窗口均须遵循[界面、交互与动效规范](docs/UI-SPEC.md)。先对照[定稿实图](docs/UI-SPEC.md#22-定稿实图)确定布局与交互层级，再从[界面与操作接口](docs/DESIGN.md)查找已有实现。组件缺少能力时先扩展共享层，保留页面间的行为一致性。

按[长期职责约定](docs/MioUI%20职责边界与接入约定.md)开发，先看[依赖和迁移清单](docs/ARCHITECTURE.md)。在仓库根目录用 Python 3.11 以上执行 `python packaging/check-boundaries.py`。独立检出使用 `packforge/vendor/mioui.sha256` 校验源码，具备同级 MioUI 时还应执行 `./packaging/sync-mioui.ps1 -Check`。CI 与发布前检查覆盖新接入包 `packforge/platform`。配套回归包括主程序两种特性、自解压、共享平台包与菜单扩展。

主程序从 `packforge/src/widgets.rs` 导入控件，基础色板、路径编辑、菜单和任务窗口控件由 [MioUI](docs/MIOUI-MIGRATION.md) 提供。通用库在同级 `../MioUI` 维护，通过 `./packaging/sync-mioui.ps1` 单向同步至 `packforge/vendor/mioui`，加 `-Check` 可检查一致性。主窗口命令见 `app/commands.rs`，选择器及返回值见 `app/picker.rs`，归档窗口操作见 `app/previewwin/actions.rs`。

切换主题、窗口大小或 DPI 后，检查选中、禁用、焦点和滚动边界。涉及写入的操作还应检查取消、冲突、失败与重试。完成前按[新功能与页面验收清单](docs/UI-SPEC.md#104-新增功能与页面的完成条件)逐项复核。新增页面须补上对应规则、截图场景与交互测试。更新验收图时保留版本化定稿原图。

界面线稿以 `packforge/vendor/mioui/res/ui.paths` 为源，主程序与自解压构建时共用 `build_icons.rs`。Windows 归档图标位于 `packforge/res/file-icons/`，Cargo 直接嵌入 ICO。只有重新生成图标时才需要 Node.js、Playwright 和 Edge，运行 `node packforge/res/file-icons/generate.cjs` 后检查四套图标的全部尺寸。

## 任务如何运行

1. 页面提交工作模式与输入草稿。[业务服务](docs/ARCHITECTURE-V3.md)负责参数约束、预检、队列、执行、冲突及失败恢复。
2. 服务接收命令，普通任务完成或遇到冲突时主动唤醒协调器。等待队列按条件自动推进。文件关联也由独立串行工作线程执行。
3. 宿主只消费通知和只读进度，按版本更新明细行，负责窗口、焦点、提示和打开系统界面。用户命令携带对应的任务或问题编号。
4. 独立自解压的状态机与解包器在单独的 Cargo 包内运行。主程序装配时嵌入经验证的解压器，业务包可独立编译测试。

| 工作线程正在执行 | 等待用户补充信息 |
| --- | --- |
| ![运行中的快捷任务窗口（0.3.3）](docs/images/quick-task-progress.png) | ![任务窗口内的密码弹窗（0.9.0）](docs/images/v0.9.0/password-dark.png) |

**冲突与取消**　工作线程可以等待覆盖、跳过或取消的回答，界面线程应继续绘制并接收输入。关闭弹窗也要结束这次等待。取消命令由服务按运行编号转交引擎，实际响应点取决于编码块和后端回调。检查临时输出是否清理，同时保护此前存在的目标文件。

**权限不足**　`services/elevation.rs` 与 `engine/elevate.rs` 负责父子进程交接。父进程通过 `runas` 启动同一程序，子进程读取作业并回传进度。`--extract-job` 是历史入口名，实际模式来自作业。父窗口继续处理交互，已提权任务失败时避免再次请求提权。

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
$env:MIO_SCREENSHOT_TO = Join-Path $env:TEMP "MioCompression-integration.png"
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

### 界面渲染验证

从仓库根目录运行 `./packaging/sync-mioui.ps1 -Check`，确保共享代码来自同级 MioUI。主程序与自解压在各自清单中启用可选的 `windows-d2d`，启动入口注入适配器。性能抽样使用独立配置，不修改当前用户偏好。

```powershell
cargo build --manifest-path packforge/Cargo.toml --locked --release --features shot,console
python docs/shots/render_probe.py --suite
cargo build --manifest-path packforge/Cargo.toml --locked --release
```

完整套件用临时配置和 5000 项合成 ZIP。默认四种配置之外，覆盖引擎页、归档列表、主窗加两个子窗和进行中的模拟任务。可传 `--exe 当前测试程序 --compare 对照测试程序` 交替测试。两者都要用带计时探针的 `shot,console` 构建，所在目录应有 `7z.dll`。运行时避免操作测试窗口。区分 `median_us` 更新间隔和 `update_median_us` 应用回调耗时。活动任务允许更新进度，其他测试窗口应在静置期停止更新与提交。

最后一条恢复普通构建，打包前确认测试钩子未进入交付版。图像回归用 `python docs/shots/matrix.py _scratch/render-check light dark` 和 `python docs/shots/sfx.py`。前者的环境变量 `ONLY=pv-unknown` 可缩小到未知文件。命令行自检时确保程序同目录有交付用的 `packforge/native/x64/7z.dll`。

## 数据写回要求

- ZIP 编辑须先写同目录临时文件。加密条目必须验证原密码，保留的加密内容与新增文件使用 AES-256 写入。混合归档保留原明文条目的状态。替换前回读全部输出，核对名称、大小、加密标志及内容。错误密码、校验失败和取消都不得替换原包。
- 密码库的写操作必须在同一把跨进程文件锁内读取最新快照、按记录身份修改并原子替换。不能以旧窗口的行号修改新快照。写入失败时保留原状态并提示错误。达到 40 条时先从原记录中移除最久未使用的条目。
- 提交前在两个工程运行 `cargo fmt -- --check` 和 `cargo clippy --locked --all-targets --all-features -- -D warnings`。主程序还需分别执行默认及 shot 特性的单元测试。仓库根目录执行 `./packaging/test-services.ps1`，独立检查三个无窗口业务包。

### 主题与测试

按页面和当前明暗模式通过 `Colors::effective` 取得色板。`Colors::resolve` 优先使用页面覆盖值，随后查找全局值，最后采用预设。每组覆盖值包含四个颜色，分别控制页面、侧栏、主操作和标记。系统强调色启用且可用时优先作用于交互色。独立窗口按各自的页面范围取色。组件只消费 `Pal`，成功、警告、错误和关闭按钮的状态色独立于自定义项。详见[主题规则](docs/UI-SPEC.md#4-主题)。

常规测试会访问 GitHub 检查更新。临时离线时可运行 `cargo test --locked --bins -- --skip live_api_reachable`，正式发布检查保留联网测试。

新增业务规则、参数计算和任务流程应在独立业务包中实现，并提供无窗口测试。页面与宿主负责将用户操作映射为请求、适配窗口和展示结果。保持业务接口不依赖具体 UI 框架。修改任务交接时，在主程序构建后运行 `python packaging/test-quick-window.py` 复测快捷入口。

## 打包与发布

在仓库根目录运行以下命令。脚本将分别构建两个工程，再生成安装版和便携包。

```powershell
powershell.exe -NoProfile -ExecutionPolicy Bypass -File .\packaging\build.ps1
Get-FileHash .\dist\MioCompression-Setup.exe, .\dist\MioCompression-Portable.zip
```

1. 同步主程序与 `mio-services`、`mio-sfx-service`、`mio-file-ports` 的包版本及相关 `Cargo.lock`，同步 `packaging/MioCompression.iss` 的默认版本。命令行版本由 `mio-services` 提供。`build.rs` 从 `CARGO_PKG_VERSION` 读取版本。检查图标、文件版本和 `--version`。
2. 运行 [CI](.github/workflows/ci.yml) 对应的主程序编译检查、单元测试及菜单编译检查。静态检查须零警告。
3. 将便携包解到新的空目录，确认 `7z.dll`、`licenses`、`menu` 和 `res` 完整。运行 `.\MioCompression.exe --selftest | Out-Host` 与 `.\MioCompression.exe --jobtest | Out-Host` 并核对退出码。
4. 在测试账户验证安装、升级、右键菜单、卸载和关联恢复。测试普通文件、长路径、加密归档、分卷及取消后的输出。
5. 更新文档与截图。发布标签指向测试过的提交，附 Windows x64 安装包，在发行说明中列出 SHA-256。上传后再比对哈希与最新版本入口。

### 自动验包与发布草稿

在仓库根目录用 PowerShell 7.4 或更新版本运行 `./packaging/release.ps1`，完成测试、构建、校验清单核对、便携包解压和两项自检。已构建后可用 `-VerifyOnly` 单独验包。脚本在 `dist/<版本号>/` 保留已验证产物。

使用 `-UploadDraft` 需要 GitHub CLI 已登录，当前提交已推送到 origin/main 且没有已跟踪改动。脚本从 CHANGELOG.md 提取对应版本，创建草稿并重新下载安装包核对 SHA-256。检查通过后再人工发布，已有版本不覆盖。分发文件如需签名，应在生成校验清单之前完成并检查签名状态。

## 第三方组件

依赖版本以 [Cargo.toml](packforge/Cargo.toml) 与 [Cargo.lock](packforge/Cargo.lock) 为准。分发原生引擎时保留 [7-Zip 许可文件](packforge/native/LICENSE-7-Zip.txt)。项目自身的 [MIT 许可证](LICENSE) 不替代第三方组件的许可。

- 桌面界面与系统接口使用 MioUI、winit、Direct2D、DirectWrite、DirectComposition、ab_glyph、image、rfd、windows-sys、winreg 等。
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
| 界面与渲染 | [MioUI](packforge/vendor/mioui)、winit、Direct2D、DirectWrite、DirectComposition、ab_glyph |
| 并行调度 | [rayon-rs/rayon](https://github.com/rayon-rs/rayon) |
| 矢量图标路径编译 | [kurbo](https://github.com/linebender/kurbo) |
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

自解压器与主程序共用 `vendor/mioui/src/design/mod.rs`，独立解压器只读取自身附带的归档。创建时先更新临时 EXE 图标资源，然后写入 64 × 64 RGBA 窗口图标、归档数据和 MIOSFX02 尾部。测试时设置 `MIO_SFX_TEST_OUT` 为已有目录可导出两份测试样包。

解压到同卷临时目录后先解决所有冲突，再提交移动。已有目录合并，文件与目录冲突时禁止覆盖。覆盖仅替换普通文件，拒绝重解析点。提交阶段按条目移动，写入失败时不保证整个目录回滚。
