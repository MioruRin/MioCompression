# MioCompression · 压缩工坊

现代多核压缩 / 解压工具。Rust + egui 自绘界面，浅色 / 深色双主题（中性黑白灰底 + 粉色强调）。
支持 CSA（自研分块容器）、ZIP、TAR、以及 10 种单流算法，全程 rayon 并行 + 硬件加速。

---

## 目录结构

```
.
├── dist/                        构建产物（由 packaging/build.ps1 生成）
│   ├── MioCompression-Setup.exe ★ 安装包（Inno Setup 7，双击安装，带卸载信息）
│   └── MioCompression-Portable.zip 便携包（解压即用，不写注册表）
├── packaging/                   ★ 打包：Inno Setup 脚本与一键构建
│   ├── MioCompression.iss        安装包定义（按用户安装、快捷方式、文件关联、卸载）
│   └── build.ps1                 构建主程序 + 菜单 DLL → 安装包 + 便携包
├── README.md                    本文件
├── .cargo/config.toml           ★ 分发安全编译配置（x86-64-v3 + 静态 CRT）
│
├── packforge/                   主程序源码
│   ├── src/
│   │   ├── main.rs                入口、命令行参数、图标数据
│   │   ├── app.rs                 状态、任务编排、系统对话框排队、调试钩子
│   │   ├── layout.rs              ★ 绝对定位绘制层（Sk 画笔 + 基础控件）
│   │   ├── view.rs                ★ 六个页面 + 覆盖层（弹窗 / 提示 / 拖拽 / 二级菜单）
│   │   ├── taskwin.rs             独立任务窗口（多视口）
│   │   ├── sysdlg.rs              ★ 系统原生文件 / 文件夹对话框（rfd）
│   │   ├── widgets.rs             图标字体映射（Ic::ch）+ 动画小工具
│   │   ├── theme.rs               ★ 全部配色 + 内嵌字体注册（改主题只改这里）
│   │   ├── preview.rs             ★ 归档内容预览（zip / rar / csa 只读列目录）
│   │   ├── prefs.rs               界面偏好与工作状态持久化（%APPDATA%\MioCompression\ui.cfg）
│   │   ├── icons.rs               文件类型 ICO 生成（含高清字形）
│   │   ├── assoc.rs               文件关联 / 图标注册（仅 HKCU）
│   │   ├── menu.rs                Win11 右键菜单（稀疏包）
│   │   ├── vault.rs               常用密码库
│   │   ├── winfx.rs               标题栏毛玻璃 / DWM
│   │   └── engine/                压缩引擎（算法、归档、CSA、系统探测、自检）
│   ├── res/                       构建期嵌入资源（logo.rgba、miocompression.ico、
│   │                               MiSans-Medium.ttf、MiSans-Demibold.ttf）
│   └── build.rs                   exe 图标 + 版本信息（rc.exe）
│
├── packforge-menu/              右键菜单 COM 组件源码（cdylib）
├── assets/                      源文件：logo、图标 ICO、预览图
├── docs/
│   ├── icon_review.html          旧自绘字形审查页（已废弃，仅存档）
│   └── screenshots/              开发过程截图归档
├── menu/                        右键菜单 DLL 副本
└── tools/                       开发辅助脚本与测试样本
```

---

## 给最终用户

### 两种用法

**便携包**：解压 `MioCompression-Portable.zip` 到任意位置（`MioCompression.exe` + 右键菜单 DLL），
双击主程序即用。logo、图标、字体全部内嵌，**不向所在目录释放任何文件**。
需要落盘的数据只有两类：界面偏好（`ui.cfg`）和密码库（`vault.dat`），都写在 `%APPDATA%\MioCompression`。

**安装版**：双击 `dist\MioCompression-Setup.exe`，走 Windows 标准安装向导（简体中文 / English），
默认位置 `%LOCALAPPDATA%\Programs\MioCompression`，也可以改到别的目录，全程不需要管理员权限。
可选「关联压缩格式」（仅写 HKCU，加入「打开方式」并替换图标）和桌面快捷方式；
安装完成立即能在「设置 → 应用」里找到并卸载，卸载时会自动撤销文件关联与右键菜单。

### 界面行为
- **状态持久化**：主题、导航收起、输出格式、算法、等级、分块大小、线程数、校验开关、
  输出目录、「完成后打开所在目录」、解压时保存密码等 13 项，都会写到
  `%APPDATA%\MioCompression\ui.cfg`（纯文本 `key=value`），下次启动原样恢复。
  改设置后 0.6 秒节流落盘，关窗时 `on_exit` 再强制落盘一次；写盘用「临时文件 + rename」，
  中途崩溃不会留下半截配置。删掉该文件即恢复默认。
- **打开压缩文件先预览**：解压页选好归档后会显示「内容预览」卡片，zip / rar 只读列出内部文件
  （名称 + 大小，最多 400 项），CSA 显示算法/分块数/分块大小/原始大小/校验值，其它格式给出格式说明；
  **不会**先把文件解压出来。
- **完成后打开所在目录**：压缩页 / 解压页的输出位置卡片各有一个勾选框，任务成功后自动用
  资源管理器打开输出目录（状态随偏好持久化）。
- **同名冲突当场问**：压缩输出已存在、解压遇到同名文件都会暂停任务并弹窗，
  可选「覆盖 / 跳过 / 取消」，勾选「剩余同名文件按同样方式处理」后本次任务不再重复打断。
- **选择目录不弹系统对话框**：所有「解压到… / 压缩到… / 添加文件」都用应用内的自绘选择器。
  主窗口是无边框 + 透明 + DWM 亚克力，系统对话框作为另一个顶层窗口压上来会让 Win11 合成错乱
  （边框、圆角、阴影花掉，关掉后还可能留白边），所以全程只有一个窗口。
- **字体**：MiSans 由 `include_bytes!` 编译期内嵌（正文 Medium、标题 Demibold），
  不读 `%WINDIR%\Fonts`、不随包外带字体文件，换机器也不会掉字或变字形。
  代价是单文件体积变大：主程序约 25 MB，安装包（LZMA2 压缩）约 14 MB，其中字体占约 15 MB。

### 目标环境
- 系统：Windows 11
- 硬件：Intel 11 代及以后 / AMD 同期及以后（x86-64-v3 基线，含 AVX2/BMI2/FMA）
- 无需预装 VC++ 运行库（CRT 已静态链接）
- 软件内 **「引擎与硬件」** 页实时显示每项加速是否生效；不支持的硬件自动走标量路径并标明「硬件不支持」，功能不受影响。

### 卸载
在「设置 → 应用 → 已安装的应用」里卸载 MioCompression（或运行安装目录下的 `unins000.exe`）。
卸载器会先撤销右键菜单与文件关联，再删除程序文件；密码库与界面偏好保留在 `%APPDATA%\MioCompression`。

---

## 给开发者

> 架构、模块地图、线程模型、构建打包与全部踩坑清单见 **[DEVELOPMENT.md](DEVELOPMENT.md)**（本文件的目录树停留在模块拆分之前）。

### 环境
- Rust 稳定版（rustup）、Windows SDK（提供 `rc.exe` 用于 exe 图标）
- 字体运行时从 `%WINDIR%\Fonts` 读取，不随包分发

### 构建
```powershell
# 一键打包（主程序 + 右键菜单 DLL → 安装包 + 便携包）
powershell -ExecutionPolicy Bypass -File packaging\build.ps1

# 产物
#   dist\MioCompression-Setup.exe      Inno Setup 7 安装包
#   dist\MioCompression-Portable.zip   便携包
```

打包依赖 [Inno Setup 7](https://jrsoftware.org/isinfo.php)（`winget install JRSoftware.InnoSetup.7`）。
只改代码、想快速重打包时加 `-SkipBuild` 跳过 cargo；安装包定义在 `packaging\MioCompression.iss`
（AppId 固定，别改，否则覆盖安装会变成两个程序）。

### 编译配置说明（`packforge/.cargo/config.toml`）
- `target-cpu=x86-64-v3`：覆盖 Win11 + 11 代以后目标机；**不要用 native**（AVX-512 在 12/13/14 代默认关闭会崩）。
  blake3 / zstd 内部是运行时 CPUID 分发，遇到 AVX-512 机器仍会自动启用。
- `target-feature=+crt-static`：VC++ 运行库静态链接，目标机免装 Redistributable。

### 自检
```bash
MioCompression.exe --selftest   # 全算法往返 + 吞吐 + 密码库
MioCompression.exe --jobtest    # 任务编排路径（CSA/ZIP/TAR/单流）
```

### 维护约定
- **界面分层**：只有两层，别再加第三层。
  - `layout.rs`：绝对定位绘制层（`Sk` 画笔 + 按钮/开关/滑杆等基础控件）；
  - `view.rs`：六个页面 + 覆盖层（弹窗 / 轻提示 / 拖拽 / 二级菜单）。
  页面坐标写设计稿单位（`DW = 1000` 宽），`Sk` 负责横向缩放与纵向 1:1 映射。
  **不要用 `ui.horizontal()/vertical()` 去拼版**——egui 的 `item_spacing` 和像素取整会一路累积，
  设计稿上对齐的东西落地就歪；间距只走 4/8/12/16/24。
- **覆盖层不能用 `egui::Area`**：Area 在首帧的 sizing pass 会把画笔置为「渐变到透明」，
  之后 `set_opacity()` 救不回来，自己实现的淡入动画会让整层消失（截图里表现为弹窗全空）。
  统一走 `view::overlay_ui()`（直接建 `Order::Foreground` 图层上的 Ui）。
- **系统对话框**：文件 / 文件夹一律走 `sysdlg.rs`（`rfd` → Windows `IFileOpenDialog`），
  不要再写应用内文件浏览器。弹窗前先把请求塞进 `App::pickq`，`run_pick()` 再起工作线程去
  `Show()`，结果回到主线程落地。两件事缺一不可：
  - **必须挂 owner**（`set_parent`）：不挂的话对话框不属于主窗口——不跟主窗口居中、
    任务栏多一个条目、点一下主窗口就能把它压到后面。
  - **必须在工作线程里跑**：`IFileDialog::Show` 是阻塞调用，放在 UI 线程上会把消息循环停住，
    Windows 判定窗口「无响应」，DWM 于是给自绘的无边框窗口画一条**带标题栏的幽灵框**——
    看起来就像凭空长出系统标题栏 + 四周一圈白边，对话框关掉后又自己消失。这类现象截图
    抓 GL 画面是看不见的（`EFRAME_SCREENSHOT_TO` 只截 framebuffer），要用 GDI `CopyFromScreen`。
  - 等待期间每 120ms 请求一次重绘，保证 DWM 合成的始终是我们自己画的画面。
- **配色**：只在 `theme.rs::pal()` 改，其余代码一律取 `Pal` 字段；写死颜色只允许放在
  `theme::kind`（文件类型语义色）等集中位置。
- **图标**：全部来自 **Lucide 子集**（`res/icons.ttf`，39 个字形，13.5 KB，ISC），按字形绘制。
  `widgets.rs::Ic::ch()` 是「语义变体 → 码位」的唯一映射表，100 多处调用点只认 `Ic` 变体，
  换图标只改这张表。
  - 加图标/换图标：改 `res/subset_icons.py` 的 `WANT` → `python res/subset_icons.py`
    （缺源字体时脚本会自己从 CDN 下载；它会先摘掉 GSUB，否则 fontTools 子集化会崩）→
    把新码位填进 `Ic::ch()`。
  - `widgets::icon()` 内部把字号乘 0.92：Lucide 字形在 24 网格四周留约 2.5 的空隙，
    视觉边长约字号的 0.85，乘完 `size` 才等于「看上去这么大」。
  - 垂直居中不需要补偏移（`y_offset_factor: 0.0`）：Lucide 的 ascent 1000 / descent 0，
    字形压在基线上，egui 按 ascent/descent 居中后正好落在文字的视觉中线上。
  - 自绘版实现留在 `docs/backup/widgets-self-drawn.rs.bak`，仅作对照，不要再改回。
  视觉回归钩子（配合 `--features shot`）：`MIO_THEME=dark|light`、`MIO_PAGE=compress|extract|vault|engine|integrate|about`、
  `MIO_MODAL` / `MIO_PICKER` / `MIO_CONFLICT`（二三级弹窗）、`MIO_TOAST=err`、`MIO_DROP`、
  `MIO_MENU`、`MIO_BUSY` / `MIO_TASK=run|fail|done`，以及 `MIO_NOANIM=1` 关动画。
- **主题切换过渡**：`App::fade_to()` 记录起止色板，`theme::blend()` 在 0.35s 内 ease-in-out 插值，
  `update()` 中每帧刷样式并请求重绘；新增主题入口一律走 `fade_to()`，不要直接改 `self.dark`。
- **硬件加速**：`engine/sys.rs` 用运行时 CPUID 探测；状态页根据 `HwInfo` 显示「生效 / 硬件不支持」，
  不支持时不启用对应路径，但绝不删除加速实现。
