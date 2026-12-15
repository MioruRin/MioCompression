<div align="center">
  <img src="docs/images/logo.png" width="88" alt="MioCompression">
  <h1>MioCompression</h1>
  <p>Windows 上的压缩、批量解压与归档管理工具</p>
  <p><a href="https://github.com/MioruRin/MioCompression/releases/latest"><b>下载最新版</b></a> · <a href="CHANGELOG.md">更新记录</a> · <a href="docs/CONFIG.md">配置与命令行</a> · <a href="DEVELOPMENT.md">开发指南</a></p>
</div>

把文件拖入窗口，选好格式和保存位置就能开始压缩。如果只想取出压缩包里的一个文件，可以先浏览目录、预览内容，再解出所选文件。

![在归档管理中展开项目目录，预览 Notes.txt 并解出所选文件](docs/images/archive-light.png)

## 下载与安装

**[v0.3.5 · 记住常用设置，精简解压方式](https://github.com/MioruRin/MioCompression/releases/tag/v0.3.5)** 适用于 Windows 10 / 11 x64，处理器需支持 x86-64-v3 指令集基线（包括 AVX2、BMI2 和 FMA）。

| 下载 | 使用方法 |
| --- | --- |
| [安装版 EXE](https://github.com/MioruRin/MioCompression/releases/download/v0.3.5/MioCompression-Setup.exe) | 日常使用推荐。按当前用户安装，默认目录为 `%LOCALAPPDATA%\Programs\MioCompression`。 |
| [便携版 ZIP](https://github.com/MioruRin/MioCompression/releases/download/v0.3.5/MioCompression-Portable.zip) | 完整解压后运行 `MioCompression.exe`。保留同目录的 `7z.dll`、`menu` 和 `res`，移动时一起移动。 |
| [SHA256SUMS.txt](https://github.com/MioruRin/MioCompression/releases/download/v0.3.5/SHA256SUMS.txt) | 用 PowerShell 的 `Get-FileHash` 计算下载文件的 SHA-256，与同名记录核对。 |

两种版本都能在「设置 → 系统集成」管理文件关联与右键菜单。便携版也会把偏好和密码库保存在当前 Windows 用户的应用数据目录。

## 压缩文件

1. 在「压缩」页拖入文件或文件夹，也可以按 `Ctrl+O` 添加文件，按 `Ctrl+Shift+O` 添加文件夹。
2. 选择输出格式，再选择快速、平衡或极限。展开「高级设置」可调整当前格式支持的参数，并保存为该格式的预设。
3. 核对底部的输出路径，点击「开始压缩」。启用「使用源文件所在目录」时，多项输入以第一项所在目录为准。

| 浅色 · 添加文件 | 深色 · 核对输出 |
| --- | --- |
| ![浅色压缩工作区和拖放区](docs/images/compress-light.png) | ![深色压缩工作区中的文件列表和参数](docs/images/compress-dark.png) |

| 使用场景 | 建议格式 | 需要注意 |
| --- | --- | --- |
| 发给其他人 | ZIP | 默认使用 Deflate。加密 ZIP 需要接收方支持 AES。 |
| 分卷或隐藏文件名 | 7z | 设置密码后再勾选「同时加密文件名」。 |
| 本机多核分块处理 | CSA | MioCompression 自有容器。与他人共享前确认对方能打开。 |
| 保留目录结构并选择压缩算法 | TAR | 可只打包，也可生成 `.tar.zst`、`.tar.xz` 等。 |
| 单个文件 | 单文件流 | 只接收一个文件，不保留目录树。 |

## 批量解压与归档管理

在「解压」页添加一个或多个归档。开始前先选「解压方式」，再确认同名文件如何处理。

| 解压方式 | 文件会放在哪里 |
| --- | --- |
| 按原目录结构解压（默认） | 包内顶层内容直接放入目标目录，保留原有子目录。 |
| 创建同名文件夹解压 | 每个包先创建一个与包同名的文件夹，再按包内结构展开。重名时追加编号。 |

批量解压时，在「保存到」下勾选「使用各压缩包所在目录」，即可把结果分别放在各压缩包旁边。两种解压方式都支持这个选项，处理单个压缩包时该选项不生效。

程序会记住解压方式和同名处理规则。「覆盖已有文件」默认只对本次有效，勾选「以后也直接覆盖同名文件」后才会持续生效。切换压缩格式时会恢复该格式上次使用的参数，手动保存的预设保持独立。文件加密开关会保留，密码需重新输入。

![樱粉深色工作区中的归档目录、解压方式与密码选项](docs/images/extract-dark.png)

**只取部分文件**　从归档所在行选择「操作 → 浏览归档」。点击三角展开目录树，点击目录名切换位置。只有一个顶层文件夹时，窗口会自动进入该层，点击面包屑中的归档名即可返回根目录。

**查看和修改**　单击文件预览文本或图片，双击可用系统默认程序打开。可编辑的 ZIP 和 7z 支持暂存添加、改名和删除。点击「应用改动」才会写回，默认保留 `.bak` 备份。7z 需要解出重建，大包会占用额外时间和空间。

**分卷归档**　将全部分卷保存在同一目录，优先从 `.7z.001`、`.part1.rar` 或 WinZip 分卷的 `.zip` 打开。7z 分卷首次读取会合并到临时文件，请预留空间。分卷不支持写回。

还可读取 RAR4 / RAR5、ISO、CAB、LZH、CPIO、DEB、RPM、WIM 和多种压缩流。详见[格式和参数](docs/CONFIG.md#输出格式)。

## 从资源管理器开始

启用右键菜单后，在文件或文件夹上选择 MioCompression 的压缩或打开操作，即可进入快捷任务窗口。Windows 11 新式菜单受系统策略影响。若默认打开方式没有生效，请到 Windows「设置 → 应用 → 默认应用」确认。

| 进行中 | 已完成 |
| --- | --- |
| ![快捷任务的总进度、当前文件进度和逐文件状态](docs/images/quick-task-progress.png) | ![压缩结束后的大小对比与打开输出文件夹入口](docs/images/quick-task-done.png) |

示例任务展示了两层进度。有当前文件的字节数时才显示第二条进度条。解压遇到密码提示可直接补输。主窗口「任务记录」保留当前会话最近 50 条任务，重新载入后可调整参数。

> **密码库提示**　密码库只做可逆混淆。请勿保存重要账号密码，共用电脑上建议关闭「记住密码」。[查看存储位置与选项](docs/CONFIG.md#密码与备份)

## 外观与系统设置

| 外观 | 系统集成 |
| --- | --- |
| ![暖灰和樱粉配色及明暗模式](docs/images/appearance-dark.png) | ![按格式分组的关联选项与右键菜单状态](docs/images/integration-dark.png) |

暖灰、樱粉均可搭配浅色或深色，也可跟随 Windows 明暗模式。文件关联决定哪些格式出现在「打开方式」中，默认打开方式另行设置。

## 参与开发

项目使用 Rust、eframe 和 egui。请从 [Windows 构建与测试](DEVELOPMENT.md) 开始。报告问题时请附版本、格式、分卷情况、复现步骤与错误信息，先隐去密码和私人路径。

本项目采用 [MIT 许可证](LICENSE)。原生引擎和依赖各自适用上游许可，参见 [7-Zip 许可说明](packforge/native/LICENSE-7-Zip.txt) 和[第三方组件](DEVELOPMENT.md#第三方组件)。

<details>
<summary>自愿支持项目维护</summary>

感谢每一位反馈问题、参与测试和支持开发的用户。捐赠不影响功能使用。

| 微信支付 | 支付宝 |
| :---: | :---: |
| <img src="docs/images/donate-wechat.png" alt="微信捐赠码" width="220"> | <img src="docs/images/donate-alipay.jpg" alt="支付宝捐赠码" width="220"> |

</details>
