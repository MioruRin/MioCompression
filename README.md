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

一款面向现代 Windows 的多核压缩 / 解压工具。使用 Rust + egui 构建，自研 CSA 分块容器配合并行编码、硬件加速校验和浅色 / 深色双主题，兼顾速度、兼容性与操作体验。

当前版本：**0.1.1**。

## 开发初衷

市面上缺少一款能够同时做好**自带密码管理、高级算法与格式支持、现代美观界面**的解压缩软件。MioCompression 希望把这三件事放进同一个连贯、易用的工具中，而不是让用户在功能、性能与体验之间取舍。

## 下一步目标：开放、统一、可持续扩展

以下是后续的演进方向，**不是当前版本已经完成的算法插件功能**：

- **统一行为和接口**：收敛不同算法的参数、任务、进度、错误与校验行为，让新增算法遵循同一套调用约定。
- **补齐配置文档**：提供清晰的算法配置、接口接入与兼容性说明，降低用户和第三方开发者的接入成本。
- **开放算法导入**：让用户可以通过配置文件与开放接口自行导入、配置和更新算法，不必等待主程序逐个内置。
- **追求长期兼容**：以稳定接口、可版本化配置和持续扩展为设计目标，尽量避免算法生态变化让软件过时。

## 功能特性

- **多核并行压缩**：CSA 将输入切分为独立块，通过 rayon 并行编码；Zstd 还可使用原生多线程后端。
- **8 种算法**：LZ4、Snappy、Zstd、Brotli、Deflate、Bzip2、XZ / LZMA2、Store，可调整等级、线程、分块大小与 BLAKE3 校验。
- **17 种压缩输出**：`.csa`、`.zip`、`.tar`、多种 `.tar.*` 组合，以及 `.zst`、`.gz`、`.xz`、`.bz2`、`.lz4`、`.br`、`.sz` 单文件流。
- **广泛的解压支持**：CSA、ZIP、RAR4 / RAR5、7z、TAR 及常见压缩流；按文件魔数识别格式，扩展名被改动也可尝试解压。
- **加密归档**：支持创建 WinZip AES-256 加密 ZIP，以及解密受支持的加密 ZIP、RAR、7z。
- **安全解压与冲突处理**：检查归档内路径，遇到同名文件时可覆盖、跳过或取消，并可对剩余冲突应用同一选择。
- **归档预览与任务窗口**：解压前查看内容；独立任务窗口展示进度、速度和逐文件状态，支持需要权限的输出目录通过 UAC 提权。
- **常用密码库**：保存、填入和管理常用密码。注意：密码库采用混淆而非真正的加密，共用电脑上请勿保存敏感密码。
- **现代界面**：浅色 / 深色主题、自定义强调色、跟随系统外观、拖放添加、可编辑路径、自定义输出文件名和偏好持久化。
- **Windows 集成**：文件关联、格式图标，以及 Windows 11 新版资源管理器右键菜单。
- **命令行与自检**：支持列目录、命令行解压、算法往返自检和任务编排测试。

## 最新截图

### 压缩与解压

| 深色主题 | 浅色主题 |
| --- | --- |
| ![深色压缩界面](docs/images/compress-dark.png) | ![浅色压缩界面](docs/images/compress-light.png) |

![归档预览与解压设置](docs/images/extract-dark.png)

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
- 压缩与解压都在同一个轻量任务流程中完成，可查看实时百分比、速度、剩余时间、当前文件和逐文件状态，结束后可直接打开输出文件夹。

右键入口依赖完整安装版或便携压缩包中的菜单 DLL；仅使用裸 exe 时没有右键入口。

| 进行中 · 实机截图 | 已完成 · 实机截图 |
| --- | --- |
| ![便捷模式任务进行中](docs/images/quick-task-progress.png) | ![便捷模式任务完成](docs/images/quick-task-done.png) |

## 安装版、便携包与裸 exe

| 分发形式 | 适用场景 | 右键菜单完整模式 |
| --- | --- | --- |
| **安装版 `MioCompression-Setup.exe`** | 标准安装 / 卸载、开始菜单与可选桌面快捷方式、文件关联 | **支持**，安装版包含 `menu\MioCompressionMenu.dll` 和所需清单图标 |
| **便携压缩包 `MioCompression-Portable.zip`** | 解压即用，保留完整目录结构 | **支持**，便携压缩包同样包含菜单 DLL 和 `res` 资源，可在「更多 → 系统集成」中安装 |
| **裸 `MioCompression.exe`** | 只需要核心压缩 / 解压功能 | **不支持**，单个 exe 不携带菜单 DLL，系统集成页会提示组件缺失 |

**右键菜单完整模式依赖 `MioCompressionMenu.dll`。** 它不是仅靠自己内嵌全部组件的裸 exe 功能；请使用完整安装版或完整便携压缩包，不要只解压或复制其中的 exe。

安装版默认安装到 `%LOCALAPPDATA%\Programs\MioCompression`，按当前用户安装，通常不需要管理员权限。右键菜单使用 Windows 11 稀疏包与 `IExplorerCommand`，只作用于当前用户；未签名稀疏包在部分系统上可能需要开启开发者模式。若菜单没有立即刷新，可重启资源管理器。

界面偏好和密码库分别保存在 `%APPDATA%\MioCompression\ui.cfg` 与 `vault.dat`。只有主动启用文件关联或右键菜单时，才会写入相应的当前用户注册表项。

## 运行环境

- Windows 10 / 11 x64；Windows 11 新版右键菜单仅适用于 Windows 11。
- 处理器需支持 **x86-64-v3** 基线（AVX2、BMI2、FMA 等）。
- 无需另装 VC++ 运行库，发布配置使用静态 CRT。
- 「引擎与硬件」页可查看处理器、线程、指令集及加速状态。

## 已知问题与限制

- **极少数窗口状态下仍有短暂旧框架残留**：Windows 11 无边框窗口在激活状态变化、弹窗勾选等局部重绘时，DWM 可能短暂合成旧系统框架，随后自行恢复；已接受的视觉瑕疵，不影响任务数据。
- **分卷 RAR**：当前仅支持单卷 RAR4 / RAR5，不完整支持跨分卷解压。
- **实机覆盖仍有限**：尚未对所有格式、超大文件、复杂权限与各类加密 / 固实归档组合进行完整回归，后续会持续补齐测试并修复问题。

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
DEVELOPMENT.md         开发指南：架构、线程模型、控件规范与踩坑清单
```

发布编译配置见 `packforge/.cargo/config.toml`：固定 `x86-64-v3` 并启用静态 CRT，避免使用构建机专属的 `native` 指令集。

动手改代码前请先读 **[DEVELOPMENT.md](DEVELOPMENT.md)**：里面是模块地图、线程模型、构建打包流程、控件设计规范和逐条踩坑记录。

## 许可证

本项目以 [MIT 许可证](LICENSE) 发布，Copyright (c) 2026 MioruRin。可以自由使用、修改与再分发，保留版权声明即可。

## 捐赠支持

我会持续维护这个项目，继续更新功能、修复问题并优化使用体验。如果 MioCompression 对你有帮助，欢迎自愿捐赠支持；捐赠完全自愿，不影响任何功能的使用。

| 微信支付 | 支付宝 |
| :---: | :---: |
| <img src="docs/images/donate-wechat.png" alt="微信捐赠码" width="240"> | <img src="docs/images/donate-alipay.jpg" alt="支付宝捐赠码" width="240"> |
