# 配置与接入说明

适用于 MioCompression 0.3.3。本文只描述**当前真实行为**；命令行是最稳定的接入面，`ui.cfg` 与提权作业文件属于内部实现，可能随版本调整。

## 1. 配置文件

界面偏好与工作状态保存在：

```
%APPDATA%\MioCompression\ui.cfg
```

- 纯文本 `key=value`，UTF-8，一行一个键；`#` 开头为注释。
- 文件不存在、某一行写坏、读失败都只影响对应项，程序回到默认值。
- 删除整个文件即恢复默认；旧版 `PackForge\ui.cfg` 会在首次启动时自动复制过来。
- 密码库不写在这里，密码库是独立存储。

### 1.1 键表

| 键 | 默认 | 取值 / 说明 |
| --- | --- | --- |
| `schema_version` | `1` | 配置格式版本；高于程序支持时整体回默认值，不会按旧语义硬读 |
| `palette` | `warm` | 暖灰 `warm` 或樱粉 `pink`，与明暗模式分开设置 |
| `dark` | `0` | 深色主题 |
| `follow_dark` | `0` | 跟随系统深浅色；关闭后回到 `dark` |
| `nav_collapsed` | `0` | 记住侧栏收起状态。窗口较窄时会自动显示图标栏 |
| `open_after` | `1` | 任务完成后打开输出目录 |
| `update_check` | `1` | 启动时检查更新；关闭后除手动点击外不联网 |
| `format` | `zip` | 输出格式：`csa` / `zip` / `7z` / `tar` / `raw` |
| `algo` | `zstd` | 算法：`store` / `lz4` / `snappy` / `zstd` / `brotli` / `deflate` / `bzip2` / `xz` |
| `preset_<format>` | 空 | 各格式独立的预设，保存算法、等级、线程、块大小、校验、分卷、固实和字典，不含密码和路径 |
| `level` | `5` | 压缩等级；`-1` 表示沿用算法默认等级 |
| `block_mb` | `4` | `.csa` 分块大小（MB），其它格式忽略 |
| `vol_mb` | `0` | 7z / ZIP 分卷大小（MB），六档 `0` / `100` / `500` / `1024` / `2048` / `4000`，另可自定义；ZIP 上限 4095 MB，7z 上限 65536 MB |
| `head_encrypt` | `0` | 7z 头加密（`-hp`），必须有密码 |
| `solid` | `1` | 7z 固实（`-ms`） |
| `dict_mb` | `16` | 7z 字典大小（MB），建议取 16 / 32 / 64 / 128 / 256 |
| `threads` | `0` | 并行线程；`0` = 按物理核自动 |
| `verify` | `1` | `.csa` 额外写入 BLAKE3 整包校验（分块 CRC32 始终写入），其它格式忽略 |
| `same_dir` | `1` | 输出到源文件所在目录 |
| `out_dir` | 空 | 自定义输出目录；空 = 默认桌面 |
| `save_pw` | `0` | 解压成功后把密码存入常用库 |
| `apply_backup` | `1` | 在归档管理窗口写回改动前保留原归档的 `.bak` 备份 |
| `task_geom` | 空 | 任务窗口 `x,y,w,h`，内部状态 |
| `pv_side` | `1` | 预览窗口左侧目录栏展开 |
| `pv_panel` | `1` | 归档管理的内容预览栏偏好。窄窗口下与目录树交替显示 |
| `pv_view` | `list` | 预览视图：`grid` / `list` |
| `pv_geom` | 空 | 预览窗口 `x,y,w,h`，内部状态 |

## 2. 压缩输出与参数

### 2.1 格式矩阵

| `format` | 扩展名 | 编码器 | 等级 | 其它参数 |
| --- | --- | --- | --- | --- |
| `csa` | `.csa` | 所选算法 | 按算法 | `block_mb`、`threads`、`verify` |
| `zip` | `.zip` | 固定 Deflate | `0`–`9` | 有密码时用 AES-256；`vol_mb` 分卷（WinZip `.z01`…`.zip`）；`threads` 用于并行 Deflate；不支持分块 / 校验 |
| `7z` | `.7z` | 固定 LZMA2（官方 `7z.dll`） | `0`–`9` | `solid`、`dict_mb`、`vol_mb`、`threads`、密码、`head_encrypt` |
| `tar` | `.tar` / `.tar.<算法>` | 所选算法 | 按算法 | `store` 产出 `.tar`，其余产出 `.tar.zst` / `.tar.xz` 等；`threads` 仅 Zstd 生效；不支持分块 / 校验 / 密码 |
| `raw` | 按算法 | 所选算法 | 按算法 | 仅支持单文件；无目录结构；`threads` 仅 Zstd 生效；不支持分块 / 校验 / 密码 |

参数适用范围（界面只显示当前格式真正支持的项）：

| 参数 | 生效格式 | 说明 |
| --- | --- | --- |
| `level` | 全部 | ZIP / 7z 固定 `0`–`9`；固定等级的算法（Store / LZ4 / Snappy）不可调，界面显示「—」 |
| `threads` | `csa` / `zip` / `7z`，以及 `tar` / `raw` 的 Zstd | 其余流式编码器是单线程，界面不显示线程行 |
| `block_mb` | `csa` | 其它格式不读 |
| `verify` | `csa` | BLAKE3 校验，其它格式不读 |
| `vol_mb` | `7z` / `zip` | `0` = 不分卷；六档预设 + 自定义。ZIP 上限 4095 MB（32 位卷内偏移），7z 上限 65536 MB |
| 密码 / `head_encrypt` | `zip` / `7z` | 只有这两种格式带标准 AES-256；`head_encrypt` 仅 7z |
| `solid` / `dict_mb` | `7z` | 对应 `-ms` / `-md` |

7z 细节：

- 等级 `0` 为仅存储，此时字典参数会被忽略（7-Zip 的 Copy 方法不接受字典）。
- `head_encrypt=1` 必须同时提供密码，否则启动前会被拦下。
- 分卷产物为 `.7z.001`、`.002`…，应用内可直接打开 `.001` 预览或解压。
- ZIP 分卷按 WinZip 格式切：`.z01`、`.z02`… 最后 `.zip`；任意一卷都能直接打开预览或解压，产物与 7-Zip / WinRAR / Bandizip 兼容。

### 2.2 算法

| `algo` | 单流扩展名 | 等级范围 | 默认等级 | 说明 |
| --- | --- | --- | --- | --- |
| `store` | `.raw` | 0 | 0 | 仅打包 |
| `lz4` | `.lz4` | 0 | 0 | 极速 |
| `snappy` | `.sz` | 0 | 0 | 极速 |
| `zstd` | `.zst` | 1–22 | 3 | 支持原生多线程 |
| `brotli` | `.br` | 0–11 | 9 | 文本压缩率高 |
| `deflate` | `.gz` | 0–9 | 6 | 兼容性最广 |
| `bzip2` | `.bz2` | 1–9 | 9 | 块排序 |
| `xz` | `.xz` | 0–9 | 6 | LZMA2，压缩最慢 |

## 3. 命令行

`MioCompression.exe` 不带参数时打开图形界面。完整列表可用 `--help` 查看。

| 参数 | 说明 |
| --- | --- |
| `--extract <归档> [-o 目录] [-p 密码] [--skip]` | 解压；可重复多组。默认覆盖同名文件，`--skip` 改为跳过 |
| `--list <归档> [-p 密码]` | 列出归档内容；支持所有已识别格式，头加密 7z 用 `-p` 解锁 |
| `--selftest` | 算法、归档、密码库、原生引擎自检 |
| `--jobtest` | 任务编排路径自检 |
| `--algorithms` | 读取并校验自定义算法配置；有错误时退出码为 1 |
| `--register [--no-icons]` | 注册文件关联与右键菜单 |
| `--unregister` | 移除全部关联与菜单 |
| `--menu-install` / `--menu-uninstall` | 只安装 / 卸载右键菜单 |
| `--make-icons <目录>` | 生成格式图标 |
| `--extract-job <作业> --report <状态>` | 提权子进程内部入口，不面向用户 |
| `-h, --help` | 帮助 |
| `-V, --version` | 版本号 |

示例：

```powershell
# 解压到指定目录，遇到同名跳过
MioCompression.exe --extract .\game.7z.001 -o D:\Games --skip

# 加密分卷 RAR
MioCompression.exe --extract .\pack.part1.rar -p "secret"

# 只看目录
MioCompression.exe --list .\data.zip
```

退出码：`0` 成功；`1` 运行失败或被取消；`2` 参数缺失。

说明：

- `--extract` 与图形界面走同一条引擎路径，冲突策略在命令行下固定为「覆盖」或「跳过」，不会等待交互。
- 密码只通过 `-p` 传入，不读环境变量，也不会写进日志。

## 4. 兼容性

### 4.1 能读

| 类型 | 说明 |
| --- | --- |
| `.csa` | 自研分块容器 |
| `.zip` | 含 WinZip AES-256 加密、WinZip 分卷（`.z01`…`.zip`） |
| `.rar` | RAR4 / RAR5，含固实、加密、`.part1.rar` / `.part01.rar` / `.r00` 分卷 |
| `.7z` | 含 AES-256、`-hp` 头加密、`.7z.001` 分卷 |
| `.tar` 系列 | `.tar`、`.tar.gz`、`.tar.xz`、`.tar.bz2`、`.tar.zst`、`.tar.lz4` |
| 单流 | `.gz`、`.xz`、`.bz2`、`.zst`、`.lz4`、`.br`、`.sz` |
| 光盘映像 | ISO9660 / UDF |
| 其它 | CAB、LZH / LHA、CPIO、DEB、RPM、WIM / SWM / ESD |

格式按魔数识别，扩展名被改也能尝试打开。ISO / CAB / LZH / CPIO / DEB / RPM / WIM 支持目录预览、整包解压和「解出选中项」；文本与图片（含 GIF、WebP）可内容预览，单条超过 24 MiB 不做内容预览。

### 4.2 能写

`.csa`、`.zip`（AES-256、WinZip 分卷）、`.7z`（AES-256、`-hp`、分卷、固实 / 字典）、`.tar`、`.tar.gz` / `.tar.xz` / `.tar.bz2` / `.tar.zst` / `.tar.lz4`，以及 `.gz` / `.xz` / `.bz2` / `.zst` / `.lz4` / `.br` / `.sz` / `.raw` 单流。

不创建 RAR、ISO、CAB、LZH、CPIO、DEB、RPM、WIM。

### 4.3 运行环境

- Windows 10 / 11 x64，要求 x86-64-v3（AVX2、BMI2、FMA）。
- 必须与 `7z.dll` 同目录；安装版和便携包已内置，裸 exe 不可用。
- ARM64 未验证；不提供 32 位版本。

## 5. 接入建议

1. **优先用命令行**：`--extract`、`--list`、`--version`、退出码是当前最稳定的接入面。
2. **不要解析 `ui.cfg`**：它是界面状态，不是配置 API；字段可能随版本调整。
3. **不要调用 `--extract-job`**：这是提权子进程的内部协议，作业文件格式不保证兼容。
4. 需要长时间集成时，先固定 MioCompression 版本，再按 `--help` 与本文核对参数。

## 6. 自定义算法配置（0.3.3 只解析，不执行）

配置文件：

```
%APPDATA%\MioCompression\algorithms.cfg
```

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

| 键 | 必填 | 说明 |
| --- | --- | --- |
| `label` | 是 | 界面显示名，1–40 个字符 |
| `ext` | 是 | 小写字母或数字，1–10 位，不能与其它自定义算法重复 |
| `compress` | 是 | 压缩命令模板，必须含 `{in}` 与 `{out}` |
| `decompress` | 是 | 解压命令模板，必须含 `{in}`，以及 `{dir}` 或 `{out}` |
| `levels` | 否 | `1-5` 或 `3`，范围 0–30；缺省为 `0` |
| `enabled` | 否 | `1` / `0`，缺省为 `1` |

占位符：`{in}` 输入路径、`{out}` 输出文件、`{dir}` 输出目录、`{level}` 压缩等级。

校验规则：

- `[algo.<id>]` 的 id 只允许小写字母、数字、`_`、`-`，1–24 位。
- 命令模板不允许 `|`、`&`、`>`、`<`，避免被 shell 解释。
- 未知键、重复键、重复 id / 扩展名都会报错。
- 坏段不会阻断其它合法段；`--algorithms` 会列出可用项和全部错误。

注意：0.3.3 只做读取、校验与展示，**不会真的调用外部程序**，也没有界面入口；执行与压缩页集成在后续版本接入。配置文件版本高于 `schema_version=1` 时会直接报错，避免按旧语义误读。
