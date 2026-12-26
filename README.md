<div align="center">
  <img src="docs/images/logo.png" width="72" alt="">
  <h1>MioCompression</h1>
  <p>Windows 压缩工具，支持批量解压、归档预览和任务排队。</p>
  <p>
    <a href="https://github.com/MioruRin/MioCompression/releases/download/v1.0.1/MioCompression-Setup.exe"><b>下载安装版</b></a>　·
    <a href="https://github.com/MioruRin/MioCompression/releases/tag/v1.0.1">v1.0.1 更新日志</a>
  </p>
</div>

<picture>
  <source media="(prefers-color-scheme: dark)" srcset="docs/images/v1.0.0/compress-empty-dark.png">
  <img src="docs/images/v1.0.0/compress-empty-light.png" width="100%" alt="压缩主界面，左侧切换功能，中间可拖入文件，右侧选择 ZIP 和平衡档位">
</picture>

把文件或文件夹拖进清单，在右侧选择格式、压缩偏好和保存位置。确认底部显示的输出路径后，点击「开始压缩」或按 `Ctrl+Enter`。

[安装](#安装)　·　[压缩](#压缩)　·　[解压](#解压)　·　[归档管理](#归档管理)　·　[任务队列](#任务队列)　·　[文件工具](#文件工具)　·　[外观](#快捷模式与外观)　·　[开发文档](DEVELOPMENT.md)

## 安装

支持 **Windows 10 / 11 x64**，处理器需支持 x86-64-v3 指令集（包括 AVX2、BMI2 和 FMA）。

运行 `MioCompression-Setup.exe`，默认安装到当前用户的 `%LOCALAPPDATA%\Programs\MioCompression`。

下载后可用 PowerShell 的 `Get-FileHash` 核对 [发行说明](https://github.com/MioruRin/MioCompression/releases/tag/v1.0.1)中的 SHA-256。

## 压缩

拖动设置栏左边缘调整宽度，双击恢复默认。压缩和解压共用同一栏宽，下次打开时会记住。

按 `Ctrl+O` 添加文件，按 `Ctrl+Shift+O` 添加文件夹。多项压缩时，在「保存位置」选择「第一项所在目录」，归档将保存到清单首项所在的位置。也可以直接粘贴自定义路径。

清单支持 `Ctrl` 逐项选择、`Shift` 连选和 `Ctrl+A` 全选。`Delete` 从清单移除所选项，源文件保留。`Ctrl+Z` 可撤销最近十次移除或清空。选择只用于编辑清单，开始任务时会处理本页全部输入。

| 想做什么 | 选择格式 | 使用提示 |
| --- | --- | --- |
| 给未安装解压工具的 Windows x64 用户 | EXE | 双击确认后解压，可合并已有目录并处理重名文件。只运行来源可信的程序。 |
| 发给同事或朋友 | ZIP | 默认使用 Deflate。加密时请确认接收方支持 AES。 |
| 分卷传输或隐藏文件名 | 7z | 设置密码后可勾选「同时加密文件名」。 |
| 在本机多核压缩 | CSA | MioCompression 自有格式，共享前请确认对方能打开。 |
| 保留目录结构并指定压缩算法 | TAR | 可以只打包，也可生成 `.tar.zst`、`.tar.xz` 等。 |
| 单独压缩一个文件 | 单文件流 | 只能选择一个文件，不保留目录树。 |

日常使用可以从「平衡」开始。展开高级设置调整参数后，程序会按格式自动记住选择。估算峰值超过可用内存的 75% 时，可点击「降低内存占用」。[查看格式与参数](docs/CONFIG.md#输出格式)

## 解压

把 `demo.zip` 拖入「解压」页，列表下方就能查看包内目录。右侧选择解压方式、输出位置和同名文件处理规则。

<picture>
  <source media="(prefers-color-scheme: dark)" srcset="docs/images/v1.0.0/extract-empty-dark.png">
  <img src="docs/images/v1.0.0/extract-empty-light.png" width="100%" alt="解压工作区，拖入压缩包后可在右侧选择解压方式、保存位置和同名处理规则">
</picture>

| 解压方式 | 输出位置 |
| --- | --- |
| 按原目录结构解压（默认） | 顶层内容直接放入目标目录，保留子目录。 |
| 创建同名文件夹解压 | 每个包单独建一个同名文件夹，重名时追加编号。 |
| 智能解压 | 单个顶层项直接解出。多个顶层项自动放进同名文件夹，避免文件散落。 |

一次添加多个归档时，在「保存位置」选择「各压缩包所在目录」可以让结果分别留在原包旁边。批量任务遇到失败项会继续处理其余归档，结束后可单独补输密码或重试。

> **密码库只做可逆混淆。** 请勿保存重要账号密码，共用电脑上建议关闭「记住密码」。[查看存储位置与备份方法](docs/CONFIG.md#密码与备份)

## 归档管理

> **0.5.0 使用提醒**　请先升级到 0.5.1 或更新版本再编辑加密 ZIP。已用旧版写回的归档请保留原包和 `.bak`，升级无法自动恢复损坏内容。修复说明见[更新记录](CHANGELOG.md)。

只想取出一张图时，点击标题栏右侧的「打开归档」，或点击解压页的「浏览归档」。打开右上角的预览栏，单击 `banner.png` 确认内容，再点「解压所选」。

<picture>
  <source media="(prefers-color-scheme: dark)" srcset="docs/images/v1.0.0/pv-image-dark.png">
  <img src="docs/images/v1.0.0/pv-image-light.png" width="100%" alt="归档管理中选中 banner.png，左侧显示目录树，右侧显示图片预览">
</picture>

- **切换目录**　点击目录箭头展开或收起，点击名称进入目录。在目录树内用上下键移动，左右键展开或收起。路径栏中的「…」可直接跳转到任意隐藏的上级目录。
- **查找文件**　按 `Ctrl+F` 搜索整个归档，或用「筛选」限定扩展名、大小和修改时间。点击搜索结果的列标题排序，再次点击切换升降序。
- **同时浏览多个包**　点击「＋ 打开」添加标签。双击内层归档可进入只读标签。切换前先应用或放弃暂存的改动。
- **修改内容**　可编辑的 ZIP 和 7z 支持暂存添加、改名和删除。选中单个文件后按 `F2` 改名。点击「应用改动」才会写回，默认保留 `.bak` 备份。7z 需要解出重建，请预留空间。

<details>
<summary>校验归档、打开分卷与其他格式</summary>

在解压页的「归档内容」旁点击「校验」可检查完整性，无需写出解压文件。CSA 会逐块校验 CRC32，并核对写入时附带的 BLAKE3。

将全部分卷放在同一目录，从 `.7z.001`、`.part1.rar` 或 WinZip 分卷的 `.zip` 打开。7z 分卷可直接跨卷读取，CSA 和 TAR 系列数字分卷会先合并到临时文件。分卷归档不支持写回。

还可读取 RAR4 / RAR5、ISO、CAB、LZH、CPIO、DEB、RPM、WIM 和多种压缩流。

</details>

## 任务队列

有任务运行或排队时，侧栏会显示「任务队列」。任务运行期间可以继续添加任务，查看进度，调整等待顺序或移除等待项。失败后队列暂缓，处理完点击「继续队列」。等待项仅保留在当前会话中。批量任务可在结果窗口单独处理失败项。

## 文件工具

侧栏的「文件工具」支持拖入文件，或按 `Ctrl+O` 选择输入。

| 文件工具 | 用法 |
| --- | --- |
| 哈希比对、生成与验证清单 | 计算 SHA-256 和 BLAKE3，或用 `SHA256SUMS.txt` 批量核对文件。 |
| 格式转换 | 将归档重新压缩为 ZIP、7z、tar.zst 或 CSA。**新包不保留原加密和归档注释。** |
| 合并分卷 | 选择任意数字分卷，程序按序拼接。普通分卷无法自动判断末卷是否缺失。WinZip 分卷会合并成未加密的 ZIP。RAR 分卷请使用解压或格式转换。 |

## 自解压程序

选择 EXE 格式，展开高级设置，指定程序图标、标题和默认解压位置。收到程序的人可以修改保存路径，选择同名文件处理方式。已加密的文件需要输入密码。开始保存前可取消，完成后可打开文件夹或复制路径。新界面只随新生成的自解压文件分发。

## 快捷模式与外观

在「设置 → 系统集成」启用右键菜单后，可从资源管理器直接进入快捷任务窗口。Windows 11 新式菜单受系统策略影响。默认打开方式可在 Windows「设置 → 应用 → 默认应用」中调整。

在「设置 → 外观」选择浅色、深色或跟随系统。可独立启用 Windows 主题色，也可以关闭界面动画。打开「自定义配色」，可以点色块取色，也可以输入六位色值。先设全局默认，再为压缩、解压、归档管理等页面单独调整。明暗模式分别保存。

在「窗口材质」中选择纯色、Mica 或 Mica Alt。系统关闭透明效果时使用纯色。自定义侧栏颜色优先于窗口材质。

在「设置 → 性能与引擎 → 界面渲染」调整渲染方式、图形设备和帧率上限。默认由 Windows 分配显卡，帧率跟随当前显示器刷新率。帧率上限即时生效，渲染方式和显卡在下次启动时生效。[查看渲染配置](docs/CONFIG.md)

在「归档文件图标」中切换 Mio 归档盒、折角拉链、精装书脊或封箱纸带。选择只影响交由 MioCompression 管理的文件图标，默认打开方式保持不变。

<picture>
  <source media="(prefers-color-scheme: dark)" srcset="docs/images/v1.0.0/appearance-dark.png">
  <img src="docs/images/v1.0.0/appearance-light.png" width="100%" alt="外观设置中的浅深色预览、四套归档图标和窗口材质选项">
</picture>

## 开发与反馈

[构建与测试](DEVELOPMENT.md) · [界面规范](docs/UI-SPEC.md) · [控件与接口](docs/DESIGN.md) · [配置与命令行](docs/CONFIG.md) · [更新记录](CHANGELOG.md)

在 [Issues](https://github.com/MioruRin/MioCompression/issues) 报告问题时，请附版本、文件格式、分卷情况、复现步骤与错误信息，先隐去密码和私人路径。

本项目采用 [MIT 许可证](LICENSE)。原生引擎和依赖各自适用上游许可，参见 [7-Zip 许可说明](packforge/native/LICENSE-7-Zip.txt) 和[第三方组件](DEVELOPMENT.md#第三方组件)。
