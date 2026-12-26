# MioCompression 业务服务与窗口边界

适用于 Windows 桌面主程序、快捷入口、归档管理、命令行与独立自解压。上一次复查保留在[历史记录](ARCHITECTURE-V2.md)。本页记录 1.0.0 R4 的重构与验收，随 1.0.1 正式发布。

## 改造前

```mermaid
flowchart TD
    V[主窗、快捷窗、任务窗] --> A[App 控制器]
    P[归档与工具] --> R[窗口内后台线程与结果通道]
    A --> Q[窗口轮询、队列推进、冲突与重试]
    Q --> E[同一二进制内的引擎]
    R --> E
    E --> I[编译引擎时直接嵌入自解压程序]
    S[自解压窗口] --> J[同一二进制内的解压工作流]
    J --> H[含 UI 依赖的平台包]
    V --> M[MioUI]
    S --> M
```

窗口曾负责调度后续任务。窗口停止消费事件就会推迟下一项工作。页面已有单帧接口，但执行与权限恢复仍依赖窗口生命周期。

## 当前结构

```mermaid
flowchart TD
    V[主窗、快捷窗、任务、归档、工具] --> A[页面接口与产品控制器]
    A -->|操作意图| T[mio-services]
    T -->|只读进度、队列投影与单次通知| A
    CLI[命令行和作业子进程] --> T
    T --> B[队列、引擎、归档、文件、配置、集成]
    T --> F[mio-file-ports]
    A --> W[产品装配与桌面适配器]
    W --> F
    S[自解压窗口] -->|Panel 与 Intent| J[mio-sfx-service]
    J --> F
    S --> W
    W --> UI[MioUI 桌面与 Windows 扩展]
    UI --> D[Direct2D 与 D3D11]
```

双向箭头表示请求与响应。Cargo 依赖始终从宿主指向服务。主程序在启动时向引擎提供独立解压器字节。编译业务包无需该文件。主程序对自解压业务包的 Rust 依赖只在回环测试启用。两个可执行程序各自选择桌面特性，独立自解压不引入主程序压缩引擎、菜单、材质与文件拖出能力。

## 职责迁移

| 入口 | 产品服务负责 | 窗口与适配器保留 |
| --- | --- | --- |
| 压缩、解压、校验 | [参数与规则](../packforge/src/services/options.rs)、[输入归类与统计](../packforge/src/services/inputs.rs)、[业务引擎](../packforge/src/engine/job.rs) | 表单草稿、输入焦点、页签与选择 |
| 队列、冲突、提权 | [协调器](../packforge/src/services/tasks.rs)、[队列](../packforge/src/services/queue.rs)、[子进程会话](../packforge/src/services/elevation.rs) | [窗口适配](../packforge/src/app/job.rs)、窗口句柄、系统确认和焦点 |
| 归档管理 | [查询、搜索、暂存、备份、写回、嵌套与导出](../packforge/src/services/archives.rs) | 显示目录、选择、拖动手势、原生拖出接口 |
| 文件工具 | [校验、清单、转换、合并与取消](../packforge/src/services/tools.rs) | 控件、密码显隐、报告展开 |
| 密码与配置 | [密码库](../packforge/src/vault.rs)、[加锁合并与替换](../packforge/src/services/settings.rs) | 可见字段、主题和图形选项与配置文本的转换 |
| 系统集成 | [关联计划、串行提交、回读验证](../packforge/src/services/integration.rs)、[文件操作](../packforge/src/services/files.rs) | 系统界面交接、反馈与刷新 |
| 独立自解压 | [工作流](../packforge/sfx/src/workflow.rs)、[解包与提交](../packforge/sfx/src/unpack.rs) | 宿主注入、窗口生命周期、字段编辑、绘制 |

## 运行约定

- 主业务库入口为 [services.rs](../packforge/src/services.rs)，独立解压业务库入口为 [service.rs](../packforge/sfx/src/service.rs)。两者使用轻量的 [文件契约](../packforge/file-ports/src/lib.rs)。原生文件操作与业务系统集成仍属于 Windows 产品。
- 每个主程序实例有一个协调器。空闲时阻塞等待消息，普通任务完成、失败与冲突主动通知。只有活跃的提权会话按 40 毫秒检查文件协议。运行中的窗口可按需采样进度，独立自解压在工作中采样报告。冲突、密码和系统授权仍需外部决定。
- 提交、立即执行、重试和密码答复使用递增的请求编号。服务确认相同编号前，空闲客户端进入 `Submitted`，只拦截重复启动和意外关闭。旧快照不能提前解除保护。`Authorizing` 保留任务条目，未取得子进程句柄前没有可展示进度。`Running` 来自服务已启动通知或带进度的快照。`AwaitingPassword` 在控制端保留至服务处理答复，关闭、取消和 Esc 走同一入口。等待期间不按运行中频率采样。正在执行的任务不受后续提交遮挡。
- 等待项用稳定标识重排或删除。每次启动分配运行编号，冲突另有问题编号。过期答复、暂停和取消不能作用于后续任务。批量失败记录保留原始输入索引，只有失败项可以重试。
- 观察者读取队列、状态、进度和结果类别。控制端独占密码提示，观察者不能获得完整作业、凭据和引擎控制句柄。密码库沿用现有未加密格式，测试和诊断不得记录明文。
- 页面与控制器仍共同编译进宿主。页面权限由窄接口、Rust 私有字段、源码检查及反向编译用例共同约束。服务层是独立 Cargo 编译单元。既有引擎和 CLI 文件沿用原目录，归属由库入口决定。

## 复测

在仓库根目录执行下列命令。产物验证需要先在各自目录完成普通 release 构建。

```powershell
./packaging/sync-mioui.ps1 -Check
python packaging/check-boundaries.py
./packaging/test-services.ps1
Push-Location packforge
try {
    cargo test --locked --bins
    cargo test --locked --bins --features shot
    cargo clippy --locked --all-targets --all-features -- -D warnings
    cargo test --locked --manifest-path sfx/Cargo.toml --all-features
    cargo build --release --locked
} finally { Pop-Location }
python packaging/test-ui-isolation.py
python packaging/test-quick-window.py
./packaging/check-ui-package.ps1 -Binaries
python packaging/test-windows-delivery.py
python packaging/test-menu-dll.py
python docs/shots/matrix.py _scratch/service-v3/final light dark
```

[无界面用例](../packforge/src/services/task_tests.rs)覆盖不消费通知时的连续解压、多个只读观察者、错误密码后重试、部分失败重跑、过期冲突答复、退出清理和真实作业文件协议。权限测试用替身启动端口验证拒绝、异常退出和本地工作线程回传。真实工作子进程另由交付脚本验证。

## 1.0.0 R4 增量验收

- 取消窗口的 `task.running` 字段。任务状态和请求确认由 [业务服务](../packforge/src/services/tasks.rs) 提供。任务栏和队列区分提交、授权与执行，只有服务确认运行后才显示进度、允许暂停或取消。拒绝提权不显示任务成功。
- 新增五个服务用例和一个窗口按键用例。无窗口业务测试 137 + 7 + 1 项通过。主程序普通版 95 项、截图版 96 项、平台 2 项、自解压窗口 1 项通过。普通版和截图版存在重叠。24 项越权编译均被拒绝，46 份选定输入与 MioUI 一致。
- [快捷窗口测试](../packaging/test-quick-window.py) 在临时源码副本中加入测试驱动，用隔离配置从真实 `--compress` 和 `--open` 入口启动。普通 ZIP 压缩、解压后校验、加密压缩、Esc 退出密码提示及取消按钮对应的处理路径均通过。重复发出开始与校验意图没有产生重复任务。检查了原始数据、ZIP 内文件和还原文件的字节。测试在进程内发出操作，无需接管键鼠。
- 常规 release 自检、作业自检、10 项工作进程协议、38 组 Shell 选择、内嵌自解压及安装包 8 项载荷核验通过。未在用户系统安装或卸载，未修改系统默认应用。授权成功、拒绝及失败用可控宿主验证，未操作真实 UAC 安全桌面。
- 视觉矩阵浅深色共 242 张，对照上轮 service-v3 有 225 张逐像素一致，17 张存在微小差异，主要集中在可用内存、实时速率等动态文字。最后调整密码按键和授权交接后，另用最终源码的优化构建复跑 36 张任务、快捷窗和队列图，35 张逐像素一致，1 张差异仅位于冲突弹窗后方的速度与剩余时间区域。未改动 R12 定稿图。
- 硬件、限帧、WARP、设备回退、性能设置、5000 项归档、多窗口和任务共 8 个渲染场景通过。7 个静态场景各自一秒采样中，内部唤醒、界面更新、绘制提交均为零。采样不代表其他设备或长时间运行结果。
- MioUI 维护对话对 R4 进行只读增量复核，确认任务归属、等待授权、密码取消、选用依赖和交付载荷均符合约定，无阻断项。日常安装包 `dist/MioCompression-Setup-1.0.0-r4.exe` 的 SHA-256 为 `8efa9aa346e92c763caba63b5fd26afb9af8cfe70cc7677c1ee816787592b8a0`，旧 R3 归档并校验一致。
- 复测日志位于 `dist/_archive/logs/service-v3-final/`。上一轮手工和自解压截图记录继续单列，不作为本次新增测试计数。

## 先前 service-v3 验收

| 检查 | 本机 Windows x64 结果 |
| --- | --- |
| 独立无窗口测试 | 主业务 132、自解压业务 7、文件端口 1，均通过。三个依赖树的普通与构建边均未发现窗口依赖 |
| 宿主和其他产物 | 主程序普通版 94、截图版 95、自解压宿主 1、平台适配 2、菜单 DLL 2，均通过。普通版和截图版有重叠 |
| 静态与编译边界 | Rust 格式检查和 Clippy 通过。主程序 20 项、自解压 2 项违规操作均按预期被 rustc 拒绝。选定的 46 个 MioUI 输入与独立库一致 |
| 实际执行 | 主程序自检与作业自检、10 项工作进程协议、38 组真实 Shell 选择通过。手动路径实测快捷解压两个文件、校验、进入归档、预览文本及冲突全部跳过，输出逐字节一致，跳过时保留哨兵文件 |
| 视觉回归 | 主程序浅深色 242 张与上轮同名截图比对，204 张逐像素相同，38 张有差异。差异集中在实时吞吐、可用内存和输入样本大小。自解压 12 张逐像素相同。未覆盖或替换 R12 基准 |
| 交付核对 | 普通 release 的主程序内嵌解压器与独立构建逐字节一致。验收安装包 8 项载荷均与本次构建一致。未安装、未发布，既有 R3 保留 |
| 性能 | 原生硬件、60 Hz、WARP、无效设备回退、性能设置、5000 项归档、多窗口和任务八个场景通过。七个静态场景各一秒采样中额外绘制提交为零。并发开窗曾产生外部焦点通知，日志分别记录外部事件和内部唤醒 |

原始日志位于本机 `dist/_archive/logs/service-v3/`，验收安装包和比对统计位于 `dist/_archive/qa/service-v3/`，截图位于 `docs/shots/_scratch/service-v3/`。完整安装、卸载、系统默认应用写入、真实 UAC 授权及不同机器的驱动行为未验证。未修改独立 MioUI 或其他平台项目。
