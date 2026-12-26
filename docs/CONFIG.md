# 配置与命令行

[项目首页](../README.md) · [开发指南](../DEVELOPMENT.md) · [版本记录](../CHANGELOG.md)

适用版本 **0.9.0**。要调整压缩参数，先看[输出格式](#输出格式)。要从脚本列目录或解压，直接看[命令行](#命令行)。应用会保存界面偏好，常规使用无需手动编辑配置。

## 输出格式

| 工作区选项 | `format` | 输出 | 可调参数 |
| --- | --- | --- | --- |
| EXE | `exe` | Windows x64 自解压程序 | 仅存储、Deflate、Zstandard、LZMA2、密码、窗口标题、默认位置、自定义图标 |
| ZIP | `zip` | `.zip`，Deflate / Zstandard / BZip2 / LZMA 或仅存储 | 等级 0–9、线程、AES-256 密码、分卷 |
| 7z | `7z` | `.7z`，LZMA2 / LZMA / BZip2 / PPMd 或仅存储 | 等级 0–9、线程、固实、字典、密码、文件名加密、分卷 |
| CSA | `csa` | `.csa` | 算法、等级、块大小、线程、BLAKE3、分卷 |
| TAR | `tar` | `.tar` 或 `.tar.zst` 等 | 算法、等级、分卷，Zstd 可用多线程 |
| 单文件流 | `raw` | `.gz`、`.xz` 等 | 单个文件，算法与等级，Zstd 可用多线程 |

在压缩页展开「高级设置」。ZIP 等级 0 使用 Store（仅存储），等级 1–9 默认使用 Deflate，也可在高级设置选 Zstandard、BZip2、LZMA。7z 默认 LZMA2，可选 LZMA、BZip2、PPMd，等级 0 仅存储。分享给他人前请确认接收端支持所选算法。切换文件格式后，参数区会按新格式显示可用项。各格式自动保留上次的压缩参数。

EXE 内置独立解压器，无需安装 MioCompression。不支持分卷。LZMA2 可在设置密码后加密文件名。双击后可修改目标路径并确认解压，已有文件夹将合并。开始前可选询问、跳过、保留两份或覆盖，默认逐项询问。冲突时可取消或将选择应用到后续冲突。文件与目录重名时不可覆盖。高级设置可指定 ICO、PNG 或 JPEG（最大 16 MiB、宽高各不超过 4096 像素），清空图标地址后使用默认程序图标。归档数据通过 SHA-256 校验，不会自动执行内容。校验无法确认发送者身份，只运行来自可信来源的 EXE。

### 算法与等级

展开压缩选项中的高级设置可调整算法、等级与工作线程。可用参数随格式和算法变化。

下表的默认值来自编码器。已保存的等级和快速选项都可能改变实际值。ZIP 和 7z 始终按格式取 0–9，不能套用上一个算法的范围。

| `algo` | 单文件流后缀 | 等级范围 | 算法默认值 |
| --- | --- | --- | --- |
| `store` | 不提供单文件流 | 固定 | 0 |
| `lz4` | `.lz4` | 固定 | 0 |
| `snappy` | `.sz` | 固定 | 0 |
| `zstd` | `.zst` | 1–22 | 3 |
| `brotli` | `.br` | 0–11 | 9 |
| `deflate` | `.gz` | 0–9 | 6 |
| `bzip2` | `.bz2` | 1–9 | 9 |
| `xz` | `.xz` | 0–9 | 6 |

- TAR 配合 `store` 只打包。7z 等级 0 使用 Copy，此时字典大小不生效。
- CSA 每块都写入 CRC32。`verify` 控制额外的整包 BLAKE3，与归档管理中的「校验」操作分开。
- ZIP 和 7z 可设置密码。需要同时隐藏文件名时选择 7z，并设置密码后启用文件名加密。

### 读取和分卷

普通 ZIP 的 Store、Deflate、Zstandard 和 BZip2 由内置读取器处理。整包解压和选中解压会在写出前检查所需条目，其他压缩方法交由随附的 7z.dll 尝试读取。实际可读范围取决于引擎，密码错误或数据损坏不会触发换引擎重试。

除以上输出格式外，还可读取 RAR4 / RAR5、ISO、CAB、LZH、CPIO、DEB、RPM 和 WIM。程序会结合文件内容识别格式。读取、预览、写回的支持范围各有不同，目前只支持写回非分卷 ZIP 和 7z。

| 类型 | 文件示例 | 打开建议 |
| --- | --- | --- |
| WinZip 分卷 | `data.z01`、`data.z02`、`data.zip` | 把尾卷 `.zip` 一起放在源目录。创建时每卷最多 4095 MB。 |
| 7z 分卷 | `data.7z.001`、`data.7z.002` | 从 `.001` 开始。解压和预览按需跨卷读取。每卷最多 65536 MB。 |
| CSA、TAR 系列 | `data.csa.001`、`data.tar.zst.001` | 读取前合并到临时目录。每卷最多 65536 MB。 |
| RAR 分卷 | `data.part1.rar`、`data.part01.rar` 或 `data.rar` 与 `data.r00` | 选择该组首卷，保留编号和同目录中的其他卷。 |

如果只能看到条目属性，请先检查条目类型和大小。文本、图片的内容预览有 24 MiB 限制，GIF 和 WebP 动图显示首帧。需要完整内容时可以解出所选文件。

## 命令行

以下示例使用 PowerShell。进入程序目录，准备一个名为 `Archive.zip` 的测试包。`| Out-Host` 让 PowerShell 等待这个 Windows 窗口程序退出后再检查结果。

```powershell
.\MioCompression.exe --version | Out-Host
.\MioCompression.exe --list .\Archive.zip | Out-Host
.\MioCompression.exe --extract .\Archive.zip -o .\Output --skip | Out-Host
if ($LASTEXITCODE -ne 0) { throw "解压失败，退出码 $LASTEXITCODE" }
```

**命令行解压默认覆盖同名文件。** 加 `--skip` 会保留已有文件。脚本中建议显式指定输出目录。图形界面中的同名冲突选择不会代替命令行参数。

| 参数 | 用途 |
| --- | --- |
| `--list <归档> [-p 密码]` | 输出归档条目。头加密 7z 需要密码才能列出文件名。 |
| `--extract <归档> [-o 目录] [-p 密码] [--skip]` | 执行解压，支持重复传入多组。含空格的路径需要引号。 |
| `-h`、`--help` / `-V`、`--version` | 输出帮助或版本。 |
| `--selftest` / `--jobtest` | 分别检查编码与引擎、任务编排。 |
| `--algorithms` | 校验自定义算法配置。 |
| `--register [--no-icons]` / `--unregister` | 注册或移除当前用户的关联与菜单。`--no-icons` 跳过格式图标。 |
| `--menu-install` / `--menu-uninstall` | 只安装或卸载右键菜单。 |
| `--make-icons <目录>` | 在指定目录生成格式图标。 |

退出码 `0` 表示成功，`1` 表示失败或取消，`2` 表示缺少参数。`-p` 的内容可能出现在命令历史或进程参数里，敏感密码建议在界面输入。`--extract-job` 和 `--report` 供程序内部提权流程使用。

## 密码与备份

| 密码库 | 解压时补输密码 |
| --- | --- |
| ![使用示例条目展示备注和操作](images/ui-spec/r12/vault-storage-dark.png) | ![密码可见性按钮、记住密码和必填备注](images/v0.9.0/password-dark.png) |

- `%APPDATA%\MioCompression\vault.dat` 存储常用密码。启用记住密码、填写备注并成功解压后才会自动保存。相同密码会去重，最多保留 40 条。满额时先淘汰原有记录中最久未使用的一条。多个窗口写入冲突时按提示重新选择或重试。
- 密码库采用可逆混淆。请勿提交、分享此文件或将它用于保存重要凭据。`save_pw=0` 关闭后续自动保存，已有条目需在密码库中管理。
- 「设置 → 常规与归档」可控制写回前是否创建 `.bak`。这项设置只影响归档编辑，与解压同名文件的处理策略无关。

## 界面配置

`%APPDATA%\MioCompression\ui.cfg` 使用 UTF-8，每行一个 `key=value`，`#` 表示注释。建议先完全退出程序并备份原文件。要恢复默认，可将文件改名后重新启动。首次运行可能迁移旧版 `PackForge\ui.cfg`。

在「设置 → 性能与引擎 → 界面渲染」调整渲染方式、图形设备与帧率上限。渲染方式和设备在下次启动时改变，帧率上限即时生效。软件模式隐藏设备选项，保留上次选择。独立自解压默认使用自动模式。

以下为配置对象的默认值。布尔值采用 `1` 开、`0` 关。界面可能按硬件、已选格式和窗口尺寸调整最终显示。

| 键 | 默认值 | 作用 |
| --- | --- | --- |
| `schema_version` | `1` | 缺省按版本 1 读取。遇到更高版本时回到默认配置。 |
| `windows_accent` | `0` | 1 跟随 Windows 主题色，0 使用黑白基础配色。旧版的 palette 名称不再生效。 |
| `file_icons` | `box` | Windows 归档图标。box 为 Mio 归档盒，zipper 为折角拉链，book 为精装书脊，parcel 为封箱纸带。可在「设置 → 外观」中切换，不修改默认打开方式。 |
| `render_mode` | `auto` | `auto` 优先硬件，失败时回退到系统 WARP。`hardware` 强制硬件，初始化失败时询问是否仅本次使用软件模式。`warp` 使用系统软件设备。 |
| `gpu_adapter` | 留空 | 由 Windows 分配。手动选择后保存设备标识。显卡不可用时可改回系统分配。 |
| `frame_limit` | `0` | 跟随当前显示器刷新率。可选 30、60、90、120、144、165、240 帧上限，仍受显示器限制。静止时按需唤醒。 |
| `animations` | `1` | 0 关闭界面动画。Windows 禁用动画时优先遵从系统设置。 |
| `custom_colors` | `0` | 1 启用自定义。关闭或选择预设时保留已保存的颜色。 |
| `colors_<模式>_<范围>` | 未设置 | 模式为 light 或 dark。范围为 global、compress、extract、archive、tasks、quick、vault、settings。依次保存页面背景、侧栏背景、主按钮、开关与标记四个六位 RGB 色值，逗号分隔。缺失或无效时沿用全局或预设。 |
| `dark` / `follow_dark` | `0` / `0` | 手动深色与跟随系统。启用跟随后取 Windows 明暗模式。 |
| `options_width` | `0` | 压缩和解压页的右栏宽度，单位为逻辑像素。0 表示自动，双击分隔线恢复。 |
| `nav_collapsed` | `0` | 收起侧栏。窄窗口会自动显示图标栏。 |
| `open_after` / `update_check` | `1` / `1` | 完成后打开输出目录、启动检查更新。 |
| `format` / `algo` / `level` | `zip` / `zstd` / `5` | 输出格式、可选算法与等级。固定编码的格式优先使用自身规则。 |
| `threads` / `block_mb` | `0` / `4` | 线程数为 0 时自动选择。分块大小只影响 CSA。 |
| `verify` | `1` | CSA 额外写入整包校验。 |
| `vol_mb` | `0` | 0 表示不分卷，非零值用 MB 表示。 |
| `head_encrypt` / `solid` / `dict_mb` | `0` / `1` / `16` | 7z 文件名加密、固实模式和字典大小。 |
| `same_dir` / `out_dir` | `1` / 空 | 优先使用源目录，关闭时使用自定义输出位置。 |
| `save_pw` / `apply_backup` | `0` / `1` | 默认记住解压密码、写回归档前备份。 |
| `pv_side` / `pv_panel_manual` | `1` / `0` | 目录树和预览栏独立控制。首次升级忽略旧的自动预览标志，之后记住手动选择。 |
| `pv_view` | `list` | 列表 `list` 或网格 `grid`。 |
| `main_geom` / `task_geom` / `pv_geom` | 空 | 主窗口、任务窗口和归档窗口的 `x,y,w,h`。 |

## 自定义算法配置

0.5.0 可读取和校验 `%APPDATA%\MioCompression\algorithms.cfg`。该版本不会执行模板或将其加入压缩菜单。以下内容用于测试解析器。

```ini
schema_version=1

[algo.zpaq]
label=ZPAQ
ext=zpaq
compress=zpaq a {out} {in} -m{level}
decompress=zpaq x {in} -o {dir}
levels=1-5
enabled=1
```

运行 `.\MioCompression.exe --algorithms | Out-Host` 查看结果。合法段和错误会分别列出，有错误时退出码为 1。

- 段名 `[algo.<id>]` 中的 ID 长 1–24 位，可含小写字母、数字、下划线和短横线。`label` 长 1–40 个字符，`ext` 为 1–10 位小写字母或数字。
- `compress` 必须包含 `{in}` 与 `{out}`。`decompress` 必须包含 `{in}`，以及 `{dir}` 或 `{out}`。模板禁止竖线、与号和尖括号。
- `levels` 可填 0–30 内的单值或范围，默认 0。`enabled` 默认 1。未知键、重复键、重复 ID、重复扩展名或不支持的配置版本都会报错。
