# 变更记录

格式参考 [Keep a Changelog](https://keepachangelog.com/zh-CN/1.1.0/)，版本号用语义化版本。

## [未发布]

### 新增

- 引入 7-Zip 官方引擎 `7z.dll`，随安装版与便携包分发
  - 按绝对路径从程序目录加载，不读 PATH 与当前目录
  - 用 `GetNumberOfFormats` 枚举全部处理器与扩展名
  - 已接入列条目：`--selftest` 会验证引擎可加载、可打开归档
- 7z 创建
  - 走 `7z.dll` 的 `IOutArchive` + `IArchiveUpdateCallback`，LZMA2 编码与固实块由官方实现完成
  - 目录条目（含空目录）、修改时间与文件属性一并写入；等级 0..9 与线程数通过 `ISetProperties` 传入
  - 支持 AES-256 加密：压缩密码卡对 7z 同样生效，密码经 `ICryptoGetTextPassword2` 交给官方编码器
  - 支持 `-hp` 头加密：参数卡新增「头加密」开关，需先设置密码；开启后文件名等头信息一起加密
  - 预览窗口遇到头加密 7z 会直接给出密码框，解锁后原地列出目录，密码错误有明确提示
  - 支持分卷创建：参数卡的「分卷」可选 10 / 50 / 100 / 500 MB，产物为 `.7z.001`、`.002`…
  - 支持固实 / 字典独立开关：固实可关（`-ms`），字典可选 16 / 32 / 64 / 128 / 256 MB（`-md`）
  - 应用内可直接解压 / 预览 `.7z.001`：按 `.001`、`.002`… 顺序合并到临时文件后走普通归档路径，选中项解压与双击预览同样可用
  - 压缩页新增「7z」格式卡；选中 7z 时算法区固定显示 LZMA2，不再显示无效的算法网格
- `--selftest` 增加「原生引擎」一节
- ISO / CAB / LZH 解压
  - 按魔数识别（ISO9660 / UDF、`MSCF`、LHA 方法名），扩展名被改也能认
  - 目录预览走 `7z.dll` 列条目，整包解压复用原生引擎的 `IArchiveExtractCallback`
  - 预览窗口的「解出选中项」同样可用，按包内路径落盘
- 系统集成支持 ISO / CAB / LZH / CPIO / DEB / RPM / WIM：右键菜单与可选文件关联都能识别，图标随注册生成
- CPIO / DEB / RPM / WIM 解压
  - 按魔数识别（newc / odc / 二进制 CPIO、ar + `debian-binary`、RPM、`MSWIM`），支持目录预览与整包解压
  - 与 ISO / CAB / LZH 共用同一条原生解压路径，支持整包与「解出选中项」
  - 预览窗口双击文本 / 图片可直接查看；超过 24 MiB 的条目不做内容预览
- RAR 分卷解压
  - 走 `7z.dll` 的 `IArchiveOpenVolumeCallback`，跨卷时由官方解码器主动索取下一卷
  - 支持 `.part1.rar`、`.part01.rar`、`.r00` 三种命名，单卷仍走原有 `unrar` 路径
  - 加密分卷（`-p` 与 `-hp`）通过 `ICryptoGetTextPassword` 取密码
  - 无密码时先读 `kpidEncrypted` 预检，直接返回 `NeedPassword` 让界面弹框；密码错误返回 `WrongPassword`

### 变更

- 分卷合并结果在进程内缓存（最近两组）：预览翻页、双击预览与解压共用同一份合并文件，卷内容变化才重拼；退出时清理，启动时清掉超过 24 小时的残留
- 取消裸 exe 分发形态：程序依赖同目录的 `7z.dll`，只取单个 exe 会提示缺少引擎
- 便携包与安装包都包含 `7z.dll` 与 `licenses/LICENSE-7-Zip.txt`

## [0.1.1] - 2026-12-05

### 新增

- 归档内容预览窗口
  - 左侧目录，中间列表或网格，右侧详情；视图和面板开关记在偏好里
  - 双击文件解到临时目录并用系统默认程序打开，双击文件夹进入该层
  - 右键菜单：解压到此处、解压到…、用默认程序打开，解压复用主界面的任务管线
  - 格式按魔数识别，不依赖扩展名：`.csa` `.zip` `.rar` `.7z` `.tar` `.tar.*` `.gz` `.xz` `.bz2` `.zst` `.lz4` `.br`，RAR 支持 RAR4、RAR5、固实包和加密包
  - 内容预览：PNG 和 JPEG 直接解码，文本带缓存，视频等用系统缩略图取首帧（单文件上限 512 MB），其余显示元信息和系统文件类型图标
  - 目录分批读取，列表每页 1000 项
- 关于页新增「更新与反馈」卡片：作者、仓库链接、检查更新按钮、启动时检查开关
- `DEVELOPMENT.md`：模块地图、线程模型、控件规范、构建打包和踩坑记录

### 修复

- 检查更新报「接口限流 403」。GitHub 未认证 API 按出口 IP 限流每小时 60 次，改为读 `releases/latest` 的 302 取 tag，不再消耗 API 配额
- 卸载后仍显示已安装。写注册表标记时拿到的是只读句柄，改为读写句柄，并加了包键是否存在的第二判据

### 变更

- 关于页按设计规范重排，卡片标题移到卡外，改成段标题加分割线和备注
- 关闭「启动时检查更新」后，除手动点击没有任何联网行为，快捷模式不检查
- 版本号同步到 0.1.1
- 建立版本控制，加 `.gitignore`、MIT 许可证和 CI

## [0.1.0] - 2026-12-04

首个公开版本。

- `.csa` 分块容器：块级独立编码和 CRC32，解压按块并行
- 17 种压缩输出：`.csa`、`.zip`、`.tar` 系列、单流 `.zst` `.gz` `.xz` `.bz2` `.lz4` `.br` `.sz`
- 解压识别 `.csa` `.zip` `.rar` `.tar` `.tar.*` `.gz` `.xz` `.bz2` `.zst` `.lz4` `.br`
- Win11 右键菜单（稀疏包加 IExplorerCommand），12 种格式的文件关联和图标接管
- 常用密码库、深浅色主题、系统强调色跟随、任务窗口、提权子进程
- `--selftest`、`--jobtest`、Inno Setup 安装包、便携包

[未发布]: https://github.com/MioruRin/MioCompression/compare/v0.1.1...HEAD
[0.1.1]: https://github.com/MioruRin/MioCompression/compare/v0.1.0...v0.1.1
[0.1.0]: https://github.com/MioruRin/MioCompression/releases/tag/v0.1.0
