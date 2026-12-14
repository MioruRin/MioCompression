<div align="center">
  <img src="docs/images/logo.png" alt="MioCompression 软件图标" width="120">
  <h1>MioCompression · 压缩工坊</h1>
  <p>
    <img src="https://img.shields.io/badge/Rust-2021-DEA584?style=flat-square&logo=rust&logoColor=white" alt="Rust 2021">
    <img src="https://img.shields.io/badge/egui-0.31-4B8BBE?style=flat-square" alt="egui 0.31">
    <img src="https://img.shields.io/badge/Rayon-1.10-6C5CE7?style=flat-square" alt="Rayon 1.10">
    <img src="https://img.shields.io/badge/Windows-10%20%2F%2011%20x64-0078D4?style=flat-square&logo=windows&logoColor=white" alt="Windows 10 / 11 x64">
    <img src="https://img.shields.io/badge/Inno%20Setup-7-5E5E5E?style=flat-square" alt="Inno Setup 7">
    <img src="https://github.com/MioruRin/MioCompression/actions/workflows/ci.yml/badge.svg" alt="CI">
    <img src="https://img.shields.io/badge/License-MIT-3DA639?style=flat-square" alt="MIT License">
  </p>
</div>

Windows 上的多核压缩 / 解压工具，Rust + egui 编写。自研 CSA 分块容器配合并行编码，校验走硬件加速，界面有浅色和深色两套主题。

当前版本 **0.3.3** · [界面实用性改造](CHANGELOG.md#界面实用性改造)

## 界面实用性改造

工作区采用可收起的侧栏。选择文件或拖入文件后，在右侧设置输出格式、压缩偏好和保存位置。高级设置可按格式保存一组预设。首次启动默认使用浅色主题和 ZIP，已有用户沿用原配置。

解压页支持搜索和逐层浏览。批量解压时可选自动整理目录、各自创建同名文件夹、直接解压到指定目录，或分别解压到各自源目录。

独立任务窗口在运行时常显总进度和文件状态，有当前文件进度数据时同时显示第二条进度条。主窗口的任务记录仅保留当前会话最近 50 条，重新载入后可调整参数。

## 开发初衷

想要的是一个工具就把话说完：密码管理、常用的算法和格式、看着舒服的界面，不用在几款软件之间来回换。MioCompression 是照这个想法做的。

## 路线与现状

- **统一行为和接口**：与「开放算法导入」合并，长期搁置；现有算法维持各自成熟的调用路径，不做大规模收敛。
- **配置与接入文档**：已完成。`docs/CONFIG.md` 维护配置键、参数矩阵、命令行用法与兼容性说明。
- **开放算法导入**：暂缓。`%APPDATA%\MioCompression\algorithms.cfg` 支持读取与校验（`--algorithms`），但不会调用外部程序，也没有界面入口。
- **长期兼容**：持续项。`ui.cfg` / `algorithms.cfg` 都带 `schema_version`，命令行是稳定的对外接入面。

## 功能特性

- **多核并行压缩**：CSA 将输入切分为独立块，通过 rayon 并行编码；Zstd 还可使用原生多线程后端。
- **8 种算法**：LZ4、Snappy、Zstd、Brotli、Deflate、Bzip2、XZ / LZMA2、Store；可调项按格式给出：等级与线程在支持它的格式上出现，`.csa` 另有分块大小与 BLAKE3 校验。
- **多种压缩输出**：`.csa`、`.zip`、`.7z`、`.tar`、多种 `.tar.*` 组合，以及 `.zst`、`.gz`、`.xz`、`.bz2`、`.lz4`、`.br`、`.sz` 单文件流。7z 还支持分卷（`.001` / `.002`）、AES-256 加密、`-hp` 头加密（文件名也加密），以及固实与字典大小独立设置。
- **广泛的解压支持**：CSA、ZIP、RAR4 / RAR5、7z、ISO、CAB、LZH、CPIO、DEB、RPM、WIM、TAR 及常见压缩流；按文件魔数识别格式，扩展名被改动也可尝试解压。7z 创建走官方 `7z.dll`，产出的包与 7-Zip 本体同源；ISO / CAB / LZH 等格式的目录预览与整包解压同样由 `7z.dll` 完成。
- **加密归档**：支持创建 WinZip AES-256 加密 ZIP、AES-256 加密 7z，以及解密受支持的加密 ZIP、RAR、7z。
- **安全解压与冲突处理**：检查归档内路径，遇到同名文件时可覆盖、跳过或取消，并可对剩余冲突应用同一选择。
- **归档预览与任务窗口**：点击文件名查看内容，或在列表中直接解压单个文件；独立任务窗口展示进度、速度和逐文件状态，支持需要权限的输出目录通过 UAC 提权。归档管理窗口提供可折叠文件树、面包屑地址栏和归档内搜索，任务完成页可直接「打开归档」继续操作。
- **完整性校验**：归档管理窗口和解压完成页可对归档做 7z 测试，并显示 SHA-256 / BLAKE3。
- **归档内编辑（ZIP / 7z）**：在归档管理窗口里删除、重命名、拖入添加条目，先在本地暂存，点「应用改动」才写回；默认先复制一份 `.bak` 再原子替换。ZIP 走原始字节复制，未改动的条目保持原压缩流与加密；7z 采用解出后重建。条目还可以直接拖到资源管理器。
- **常用密码库**：保存、填入和管理常用密码，每条带一句备注；注意：密码库采用混淆而非真正的加密，共用电脑上请勿保存敏感密码。
- **现代界面**：浅色 / 深色主题、暖灰与樱粉配色、跟随系统外观、拖放添加、可编辑路径、自定义输出文件名和偏好持久化。
- **Windows 集成**：文件关联、格式图标，以及 Windows 11 新版资源管理器右键菜单；可按格式设置默认打开方式，系统拒绝写入 `UserChoice` 时会在界面上给出明确指引。
- **命令行与自检**：支持列目录、命令行解压、算法往返自检和任务编排测试。

## 最新截图

### 压缩与解压

| 深色主题 | 浅色主题 |
| --- | --- |
| ![深色压缩界面](docs/images/compress-dark.png) | ![浅色压缩界面](docs/images/compress-light.png) |

| 解压工作区 | 归档管理 |
| --- | --- |
| ![解压列表与输出目录设置](docs/images/extract-dark.png) | ![目录树、文件列表与文本预览](docs/images/archive-light.png) |

在文件列表选择「操作 → 浏览归档」进入归档管理。点击左侧三角展开或收起目录，点击目录名进入该层。单击文件查看预览，选中文件后可直接解出。支持编辑的 ZIP 和 7z 会先暂存改动，点击「应用改动」后才写回原归档。

### 个性化与密码管理

| 外观设置 | 常用密码库 |
| --- | --- |
| ![外观设置](docs/images/appearance-dark.png) | ![密码库](docs/images/vault-dark.png) |

### 硬件信息与系统集成

| 引擎与硬件 | Windows 系统集成 |
| --- | --- |
| ![引擎与硬件](docs/images/engine-dark.png) | ![系统集成](docs/images/integration-dark.png) |

## 便捷模式：无需打开完整主界面

便捷模式会直接拉起独立的快捷任务窗口，**不展开完整主程序界面**，适合在资源管理器里随手处理文件：

- **右键文件或文件夹**，选择「使用 MioCompression 压缩」，直接进入压缩准备与参数设置。
- **右键受支持的压缩包**，选择「使用 MioCompression 打开（解压）」，直接设置解压位置和密码。
- **双击已关联的压缩文件**，也可以直接拉起快捷解压任务；需先启用文件关联并将对应格式交给 MioCompression。
- 压缩与解压都在同一个轻量任务流程中完成，可查看实时百分比、速度、剩余时间、当前文件和逐文件状态，结束后可直接打开输出文件夹；每个归档行右侧有常显的「操作」，不用先右键。

右键入口依赖完整安装版或便携压缩包中的菜单 DLL。

| 进行中 · 示例任务 | 已完成 · 示例任务 |
| --- | --- |
| ![便捷模式任务进行中](docs/images/quick-task-progress.png) | ![便捷模式任务完成](docs/images/quick-task-done.png) |

## 安装版与便携包

| 分发形式 | 适用场景 | 右键菜单完整模式 |
| --- | --- | --- |
| **安装版 `MioCompression-Setup.exe`** | 标准安装 / 卸载、开始菜单与可选桌面快捷方式、文件关联 | **支持**，包含 `menu\MioCompressionMenu.dll` 和所需清单图标 |
| **便携压缩包 `MioCompression-Portable.zip`** | 解压即用，保留完整目录结构 | **支持**，同样包含菜单 DLL 和 `res` 资源，可在「设置 → 系统集成」中安装 |

两种形式都带有 `7z.dll`（7-Zip 官方引擎）。请整包使用，不要只拿走一个 exe 或单独一个 dll。

右键菜单需要 `MioCompressionMenu.dll` 和清单图标，两者都已包含在安装版与便携包中。

安装版默认安装到 `%LOCALAPPDATA%\Programs\MioCompression`，按当前用户安装，通常不需要管理员权限。右键菜单使用 Windows 11 稀疏包与 `IExplorerCommand`，只作用于当前用户；未签名稀疏包在部分系统上可能需要开启开发者模式。若菜单没有立即刷新，可重启资源管理器。

界面偏好和密码库分别保存在 `%APPDATA%\MioCompression\ui.cfg` 与 `vault.dat`。只有主动启用文件关联或右键菜单时，才会写入相应的当前用户注册表项。

## 运行环境

- Windows 10 / 11 x64；Windows 11 新版右键菜单仅适用于 Windows 11。
- 处理器需支持 **x86-64-v3** 基线（AVX2、BMI2、FMA 等）。
- 无需另装 VC++ 运行库，发布配置使用静态 CRT。
- 容器引擎随包分发 `7z.dll`（7-Zip 官方，LGPL-2.1 + unRAR 限制），不需要系统预装 7-Zip；`7z.dll` 必须与 `MioCompression.exe` 同目录。
- 「引擎与硬件」页可查看处理器、线程、指令集及加速状态。

## 已知问题与限制

- **极少数窗口状态下仍有短暂旧框架残留**：Windows 11 无边框窗口在激活状态变化、弹窗勾选等局部重绘时，DWM 可能短暂合成旧系统框架，随后自行恢复；已接受的视觉瑕疵，不影响任务数据。
- **分卷 RAR**：已支持 `.part1.rar`、`.part01.rar`、`.r00` 三种命名，需要完整的安装版或便携包（依赖其中的 `7z.dll`）；加密分卷（`-p` / `-hp`）同样支持，密码按界面提示或 `-p` 参数传入。
- **7z 分卷**：创建支持 `.7z.001` / `.002` 等分卷；应用内可直接打开 `.001` 解压与预览（会自动合并到临时文件）。
- **ISO / CAB / LZH / CPIO / DEB / RPM / WIM**：支持目录预览、整包解压、「解出选中项」，以及文本 / 图片（含 GIF、WebP）的内容预览。
- **归档内编辑只支持 ZIP / 7z**：分卷归档、单文件流和 CSA 等格式可以在预览窗查看、解出，但不能应用改动。7z 是「解出重建」，会按常规参数重新压缩，大归档耗时明显高于 ZIP 的字节级重写；加密 7z 重建时会沿用原密码与头加密设置。
- **默认打开方式受 Windows 保护**：程序只能写当前用户的关联与候选，不能静默改 `UserChoice`。如果系统仍把默认程序改回去，界面会提示去「设置 → 默认应用」手动选择。
- **实机覆盖仍有限**：加密 / 固实 / 分卷 / 头加密的组合已有自动化回归，但超大 ISO、多映像 WIM、真实 DEB / RPM 安装包仍需更多实机验证。

## 从源码构建

### 环境要求

- Rust 稳定版（MSVC 工具链）
- Visual Studio C++ 生成工具与 Windows SDK（`rc.exe` 用于 exe 图标和版本资源）
- 仅构建安装包时需要 [Inno Setup 7](https://jrsoftware.org/isinfo.php)

### 一键构建安装版与便携包

```powershell
powershell -ExecutionPolicy Bypass -File .\packaging\build.ps1
```

产物写入 `dist\`：

- `MioCompression-Setup.exe`
- `MioCompression-Portable.zip`

已有最新构建产物时，可加 `-SkipBuild` 只重新打包。

### 单独构建与测试

```powershell
cd .\packforge
cargo build --release
cargo test --release
.\target\release\MioCompression.exe --selftest
.\target\release\MioCompression.exe --jobtest
```

右键菜单 DLL 位于独立的 `menu` crate，可执行 `cd menu; cargo build --release` 单独构建。

## 源码结构

```text
packforge/             主程序、压缩引擎、界面与内嵌资源
menu/                  Windows 11 右键菜单 COM 组件
packaging/             Inno Setup 脚本与一键打包脚本
docs/images/           README 使用的最新界面截图与捐赠码
docs/CONFIG.md         配置键、压缩参数、命令行与兼容性说明
DEVELOPMENT.md         开发指南
```

发布编译配置在 `packforge/.cargo/config.toml`，固定 `x86-64-v3`，静态链接 CRT。

改代码前先看 [DEVELOPMENT.md](DEVELOPMENT.md)，模块地图、线程模型、构建打包、控件规范和踩坑记录都在里面；配置项与命令行接入看 [docs/CONFIG.md](docs/CONFIG.md)。

## 致谢与第三方组件

下面列出每个算法的出处，以及工程里实际使用的 Rust 实现。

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
| 整文件校验 BLAKE3 | [BLAKE3-team/BLAKE3](https://github.com/BLAKE3-team/BLAKE3)（crate `blake3` 1.5，启用 rayon 并行） |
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

这些组件的许可证是 MIT / Apache-2.0 / BSD / Zlib 等，与本项目的 MIT 兼容。

## 许可证

MIT，全文见 [LICENSE](LICENSE)。Copyright (c) 2026 MioruRin。

## 捐赠支持

我会持续维护这个项目，继续更新功能、修复问题并优化使用体验。如果 MioCompression 对你有帮助，欢迎自愿捐赠支持；捐赠完全自愿，不影响任何功能的使用。

| 微信支付 | 支付宝 |
| :---: | :---: |
| <img src="docs/images/donate-wechat.png" alt="微信捐赠码" width="240"> | <img src="docs/images/donate-alipay.jpg" alt="支付宝捐赠码" width="240"> |
