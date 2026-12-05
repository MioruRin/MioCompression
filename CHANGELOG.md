# 变更记录

本项目的所有重要变更都记录在这里。格式参考 [Keep a Changelog](https://keepachangelog.com/zh-CN/1.1.0/)，
版本号遵循 [语义化版本](https://semver.org/lang/zh-CN/)。

## [Unreleased]

## [0.1.1] - 2026-12-05

### 新增

- **归档内容预览窗口**：打开压缩包后先看清里面有什么，再决定解出哪个文件
  - 左侧目录、中间列表 / 网格、右侧详情；视图与面板开关跟随偏好保存
  - 双击文件解到临时目录并用系统默认程序打开，双击文件夹进入该层
  - 选中右键：解压到此处 / 解压到… / 用默认程序打开，解压复用主界面的任务管线
  - 按魔数识别格式，不依赖扩展名：`.csa` `.zip` `.rar`（RAR4 / RAR5 / 固实 / 加密）`7z` `.tar` `.tar.*` `.gz` `.xz` `.bz2` `.zst` `.lz4` `.br`
  - 内容预览：PNG / JPEG 解码、文本带缓存、视频等走系统缩略图（取首帧，临时文件上限 512 MB），其余显示元信息与系统文件类型图标
  - 目录按批流式读取，列表分页（每页 1000 项），大归档不卡界面
- 关于页「更新与反馈」卡片：作者、仓库链接、检查更新按钮与「启动时检查更新」开关
- `DEVELOPMENT.md` 开发指南：模块地图、线程模型、控件与版式规范、构建打包流程、踩坑清单

### 修复

- 检查更新在共用出口 IP 下报「接口限流（403）」：GitHub 未认证 API 按出口 IP 每小时 60 次，
  改为读取 `releases/latest` 的 302 跳转从中取 tag，不再消耗 API 配额
- 卸载后仍显示「已安装」：注册表标记的只读句柄导致写入静默失败，改为读写句柄并加双判据

### 变更

- 关于页按设计规范重排：卡片标题移到卡外，改为「段标题 + 分割线 + 右侧备注」
- 关闭「启动时检查更新」后，除手动点击外不再有任何联网行为；快捷模式从不检查
- 版本号同步到 0.1.1（`Cargo.toml` / `build.rs` / `MioCompression.iss`）
- 首次建立版本控制，源码、打包脚本与文档入库；新增 `.gitignore` 与 MIT 许可证

## [0.1.0] - 2026-12-04

首个公开版本。

### 新增

- 自研 `.csa` 分块容器：块级独立编码与 CRC32 校验，解压同样可按块并行
- 17 种压缩输出：`.csa`、`.zip`、`.tar` 系列、单文件流 `.zst` / `.gz` / `.xz` / `.bz2` / `.lz4` / `.br` / `.sz`
- 解压识别：`.csa` `.zip` `.rar` `.tar` `.tar.*` `.gz` `.xz` `.bz2` `.zst` `.lz4` `.br`，按魔数判定
- Windows 11 右键菜单（稀疏包 + `IExplorerCommand`）、12 种格式的文件关联与图标接管
- 常用密码库、深浅色主题与系统强调色跟随、任务窗口与提权子进程
- 引擎自检（`--selftest` / `--jobtest`）与 Inno Setup 安装包、便携包

[Unreleased]: https://github.com/MioruRin/MioCompression/compare/v0.1.1...HEAD
[0.1.1]: https://github.com/MioruRin/MioCompression/compare/v0.1.0...v0.1.1
[0.1.0]: https://github.com/MioruRin/MioCompression/releases/tag/v0.1.0
