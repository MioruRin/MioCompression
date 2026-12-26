# MioCompression 架构审查、迁移与回归

> 本页保留第一轮迁移的历史记录。当前实现、后续处理和仍需实机验证的范围见[业务服务与窗口边界](ARCHITECTURE-V3.md)。

审查基线为 MioCompression 1.0.0 的 `7a29218`。下文记录发布后的本地改动。执行标准见[职责边界与接入约定](MioUI%20职责边界与接入约定.md)。范围包括主窗、快捷窗、归档管理、任务、设置、自解压、共享截图、右键菜单入口和独立 MioUI。

## 变更前

实线为调用或依赖。主程序与自解压已经使用 MioUI 和 Windows 原生绘制。问题集中在职责混合、重复装配、平台调用散落及缺少受控服务回执。

```mermaid
flowchart TB
    A[主程序页面及窗口] --> U[MioUI 控件和桌面宿主]
    S[独立自解压页面] --> U
    A --> R[主程序选择图形后端]
    S --> Q[自解压选择图形后端]
    R --> D[原生绘制后端]
    Q --> D
    U --> D
    D --> G[Direct2D · D3D11 · DirectWrite · DirectComposition]
    A --> P[页面内策略 / 重试 / 任务控制 / 存盘]
    P --> E[任务和归档引擎]
    S --> J[直接操作 Job 和冲突回传]
    U --> W[库内 Windows 服务]
    A --> V[系统查询 / Shell / 窗口操作]
    S --> V
    W --> O[Windows]
    V --> O
```

## 变更后

实线表示调用，虚线表示注入、实现或状态回传。绘制后端直连原生图形接口，系统服务独立注册。产品专用能力由产品装配，UI 控件无需了解归档、文件关联或任务规则。

```mermaid
flowchart TB
    M[主程序和快捷入口] --> H[mio-platform 共享宿主]
    S[自解压入口] --> H
    H --> U[MioUI 控件 · 主题 · 输入 · 动效 · 帧调度]
    H -. 选择 .-> D[Windows 原生绘制后端]
    U --> C[绘制指令与资源接口]
    C --> D
    D --> G[D3D11 / Direct2D / DirectWrite / DirectComposition]
    H -. 注册 .-> X[Extensions 契约]
    U --> X
    W[独立 mioui-windows] -. 实现 .-> X
    W --> O[系统字体 · 外观 · 剪贴板 · 材质 · 变化通知]
    V[主窗 · 任务 · 归档 · 设置 · 自解压页面] --> U
    V -->|输入和操作意图| A[应用控制器 / 自解压 Workflow]
    A --> B[任务 · 队列 · 冲突 · 恢复 · 偏好]
    B --> E[归档引擎 / 预览解码 / 自解压执行]
    B -. 状态和结果 .-> V
    H -. 注册产品服务 .-> P[文件管理 · 对话框 · 窗口 · 集成端口]
    A --> P
    E --> N[归档和文件系统适配]
    P --> OS[操作系统]
    N --> OS
```

## 职责迁移清单

路径相对 `packforge`。每一行都对应实际代码入口。

| 原责任所在 | 现在由谁负责 | 调用方式与验证重点 |
| --- | --- | --- |
| 两个程序分别选择图形接口 | [共享宿主](../packforge/platform/src/lib.rs) 与 [Windows 服务](../packforge/platform/src/windows.rs) | 两个入口调用同一 `run`。主程序保留硬件模式、设备偏好、刷新率和严格模式失败提示。自解压使用自动模式 |
| UI 库内的系统字体、动效偏好、强调色、背景材质、剪贴板和监听 | [通用契约](../packforge/vendor/mioui/src/extensions.rs) 与 [独立扩展](../packforge/vendor/mioui/extensions/windows/src/lib.rs) | 支持空表、按类型替换、移除、回滚和窗口快照。只有材质请求成功才进入对应透明模式 |
| 分散在页面的复制成功提示和直接剪切 | [Context](../packforge/vendor/mioui/src/context.rs)、[桌面宿主](../packforge/vendor/mioui/src/desktop.rs)、[编辑器](../packforge/vendor/mioui/src/edit.rs) | 任务详情、输出路径、密码库路径、颜色、校验值、报告和自解压路径等待真实回执。写入失败、输入已变或失焦不删除选区 |
| 窗口绘制代码直接操作句柄 | [窗口控制器](../packforge/src/app/window_host.rs) 与 [Desktop、Dialogs、Integration](../packforge/src/platform.rs) | 主窗、任务窗和归档窗共用窗口服务。原生标题、文件选择、拖放、进程和菜单实现独立于页面 |
| 压缩参数、输出位置、输入判断和内存策略 | [workspace](../packforge/src/app/workspace.rs)、[compression](../packforge/src/app/compression.rs)、[destination](../packforge/src/app/destination.rs)、[budget](../packforge/src/app/budget.rs) | 普通和快捷模式共用格式切换、密码清空确认、预设、分卷、资源上限与路径描述。文件类型随输入清单更新 |
| 任务窗直接控制作业、拼接恢复逻辑、写密码库 | [操作控制器](../packforge/src/app/operations.rs)、[任务](../packforge/src/app/job.rs)、[队列](../packforge/src/services/queue.rs) | 意图统一校验，失败项重试、冲突回复、暂停、取消、校验、成功后定位和密码保存均由产品处理 |
| 归档读取、嵌套提取、暂存、重命名、关闭确认混在绘制回调 | [会话](../packforge/src/app/previewwin/session.rs)、[命令](../packforge/src/app/previewwin/actions.rs)、[标签控制器](../packforge/src/app/previewwin/tabs.rs) | 菜单、键盘和工具栏共用命令。视图与会话分离，错误保留暂存，嵌套归档保持只读 |
| 拖出手势同步解压 | [后台准备](../packforge/src/engine/transfer.rs)、[手势控制器](../packforge/src/app/previewwin/transfer.rs)、[系统拖放](../packforge/vendor/mioui/extensions/windows/src/drag.rs) | 工作线程准备临时目录并验证目标，窗口线程发起原生拖放。松开、取消、切换或关闭时丢弃未完成交接 |
| 设置页系统查询、工具启停和更新链接 | [集成控制器](../packforge/src/app/integrate.rs)、[工具控制器](../packforge/src/app/tools.rs)、[Web 适配](../packforge/src/platform/web.rs) | 每实例快照和回传通道，变更前失效旧查询。后台读取和写入，页面只提交选择和意图 |
| 预览依赖视图格式化、直接查询平台 | [通用单位](../packforge/src/units.rs)、[归档平台端口](../packforge/src/platform/archive.rs) | 时区、编码转换、Shell 缩略图、容量、偏移写入和自解压图标资源适配在产品侧。解码与校验归业务 |
| 自解压窗口控制冲突、解压和打开目录 | [Workflow](../packforge/sfx/src/workflow.rs)、[Job](../packforge/sfx/src/job.rs)、[解压执行](../packforge/sfx/src/unpack.rs) | 启动、重试、回答冲突、浏览、打开目录和关闭走意图。提交临界区与取消由工作流判定。共享文件端口防止覆盖竞态 |
| 截图混入真实桌面输入 | [共享截图适配](../packforge/shared/capture.rs) | 仅截图构建隔离物理输入，保留系统截图及脚本指定的交互。普通发行构建不启用 |

## 依赖控制和复验

1. 独立 MioUI 的 `src` 定义契约和可选原生绘制，`extensions/windows` 为独立 Rust 包。正式依赖从扩展指向 MioUI。示例和测试可用开发依赖装配扩展。产品使用同一份受控源文件。
2. [同步脚本](../packaging/sync-mioui.ps1)从上游生成[输入摘要](../packforge/vendor/mioui.sha256)。开发机另用 `-Check` 直接复核源文件。将过期输入归档前必须确认受版本控制且未修改。
3. [边界检查](../packaging/check-boundaries.py)覆盖页面、控制器、业务引擎、MioUI 核心及原生绘制，检查常见禁用调用、正式依赖、统一装配和快照摘要。已接入 [CI](../.github/workflows/ci.yml) 与[正式构建前检查](../packaging/release.ps1)。这是源码和清单检查，无法证明所有间接调用都合规。
4. 运行下列命令可复核产品。独立库另跑无默认特性、desktop 和全部特性三套测试、Clippy、带扩展和空表的 Gallery。视觉检查在独立批次进行，保留旧图。

```powershell
python packaging/check-boundaries.py
./packaging/sync-mioui.ps1 -Check
cargo test --locked --manifest-path packforge/Cargo.toml --bins
cargo test --locked --manifest-path packforge/Cargo.toml --bins --features shot
cargo test --locked --manifest-path packforge/sfx/Cargo.toml --all-features
cargo test --locked --manifest-path packforge/platform/Cargo.toml --target-dir packforge/target
cargo test --locked --manifest-path menu/Cargo.toml
cargo build --locked --manifest-path packforge/Cargo.toml --features shot
python docs/shots/matrix.py _scratch/architecture-review light dark
python docs/shots/sfx.py
```

## 本轮验证记录

本机 Windows x64，屏幕 160 Hz，硬件为 NVIDIA GeForce RTX 5090 D。测试均为本地执行。同一测试出现在不同特性组合时分列报告。

| 验证 | 结果 |
| --- | --- |
| 独立 MioUI | 无默认特性 45 项、desktop 47 项、全部特性 54 项通过。覆盖扩展缺失、拒绝、回滚、隔离、剪切失败及输入变化、主按键跨帧保持。Gallery 浅色、深色、无扩展三种配置启动、缩放、键盘和退出正常 |
| 应用及扩展 | 普通主程序 206 项、截图主程序 207 项、独立自解压 7 项、共享平台包 2 项、右键菜单 1 项通过。包含暂存改名、嵌套归档、拖出准备与清理、分卷、重试、过期集成查询、覆盖竞态和截图隔离 |
| 工程边界 | 格式、Clippy 零警告检查、45 个上游输入一致性、三个产品锁文件、边界检查和 Git 空白检查通过。页面组 57 个文件，控制器组 63 个，业务组 35 个，UI 核心组 32 个，原生绘制组 6 个。组间存在重叠 |
| 普通发行构建 | `--version` 返回 1.0.0，`--selftest` 与 `--jobtest` 均退出 0，使用随程序放置的 7z.dll。没有改动发布版本或安装包 |
| 实窗 | 主窗、归档、任务三窗口同时打开，调整子窗、最小化、恢复、逐个关闭通过。主程序默认实色、Mica、Mica Alt 读回的 DWM 背景类型分别为 0、2、4。Gallery 恢复为实色后读回 1 |
| 独立动画 | 先前采样窗口可见性断言失败，调整取样工具只将测试窗置于无遮挡位置后复测。GPU 和 WARP 均在 UI 线程阻塞 1.65 秒期间测得位移、宽度及颜色强度连续变化。仅证明该合成示例可独立运行 |
| 静态及交互对照 | 见下文。各窗口截图尺寸、非空检查和 24 个归档底栏间距断言全部通过。最后收拢解锁、单项解压和确认退出后再拍 20 个关联状态，与本轮完整矩阵一致 |

### 同版本视觉对照

初查发现历史完整矩阵中的关于页显示 0.9.0。最终另从 `7a29218` 导出源码、隔离编译 1.0 截图版，与当前版本使用相同演示归档、相同菜单 DLL 和同一套 121 个场景，浅色和深色各运行一次。最初隔离目录缺少菜单组件，补齐后重拍六张系统集成截图，按钮状态一致。保留 R12 和历史验收图。

- 主程序 242 张中 227 张 RGB 完全一致。其余 15 张中，12 张压缩与自解压设置涉及可用内存读数，部分宽窗存在极小的边缘像素差异。两张任务图片的差异在动态速度和剩余时间区域，一张密码库图片保留了原版物理鼠标悬浮。检查差异区域后未发现可见的布局或层级回退。
- 独立自解压从真实样包运行，12 张浅深色状态与 1 张附加截图均与原先保存的自解压样本一致。此组基准与主程序隔离重建的基准分别记录。
- 本地完整对照在 `docs/shots/_scratch/arch-v1/{release-reference,final}`，精选 48 张在 `docs/shots/ux-verified/arch-v1/`。日志在 `dist/_archive/logs/arch-v1/`，像素差异清单在 `dist/_archive/qa/arch-v1/pixels-reference.json`。这些本机验收材料不随源码分发。

### 帧调度与剩余问题

用 `docs/shots/render_probe.py --suite` 覆盖自动硬件、60 帧上限、显式 WARP、无效适配器回退、性能设置、5000 条目归档、三窗口与活动任务。自动硬件主窗更新耗时中位数为 60 微秒，P95 为 105 微秒。主窗活动帧间隔中位数为 6.245 毫秒，60 帧限制下为 16.664 毫秒。这些是本机采样，不能换算为实际耗电或推断其他设备结果。

- 七个非活动任务场景静置期间绘制提交均为零。主窗口静置更新次数在完整探针和两次单独复测中依次为 39、0、27，三次提交均为零。唤醒来源尚未定位。活动任务样本静置段有一次提交，探针单独处理该场景。
- 主程序仍在同一 Rust 包内共享 `App` 与部分可编辑草稿。意图接口和自动检查减少了越界调用，类型系统仍允许同包代码访问部分内部状态。桌面事件循环、输入法和拖入继续由 winit 宿主接线。平台扩展并不覆盖所有宿主事件。
- 本轮没有修改真实文件关联或安装和卸载右键菜单，未实测 UAC 授权、跨进程剪贴板占用、向资源管理器完整拖放、多显示器切换或 Android。后台准备文件、取消、临时目录释放、剪贴板拒绝和过期回执由测试验证。未运行远程 CI，未推送或发布。
