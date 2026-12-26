# MioCompression 桌面架构复查与交付验证

> 本页保留第二轮复查记录。当前业务服务与验收见[第三轮架构记录](ARCHITECTURE-V3.md)。

2026-12-27，本地 Windows x64，基于[第一轮审查](ARCHITECTURE.md)继续复查。发布版本仍为 1.0.0。

**MioCompression 是交付主体。** 业务、页面编排、配置、系统集成、选择绘制后端和打包由产品维护。公共 UI 契约、控件与实现先进入独立 MioUI，再同步实际选用的文件。通用 Windows 服务由独立扩展提供。产品没有引入其他平台宿主、扩展、示例或资源。

本页保留第一批复查时的数据。补充的实机测试、缺陷修复、当前安装包和待验证项见 [Windows 1.0.0 R3 验收记录](WINDOWS-R3.md)。

## 变更前

```mermaid
flowchart LR
    P[主窗、任务和归档页面] --> A[可变 App 与任务状态]
    P --> Q[完整队列与密码记录]
    T[文件工具页面] --> B[Tools 与任务控制]
    S[自解压页面] --> F[Workflow]
    A --> E[引擎与文件服务]
    A --> D[产品内 OLE 拖出]
    H[桌面宿主] --> N[窗口动作、输入法、拖入]
    H --> R[原生绘制]
    L[全目录同步] --> V[同一套服务注册]
```

## 当前调用路径

```mermaid
flowchart TB
    Main[主窗、快捷、任务] --> Screen[Screen]
    Archive[归档管理] --> AS[ArchiveScreen]
    Tools[文件工具] --> TS[ToolScreen]
    Sfx[自解压] --> Panel[Panel]
    Screen -->|查询、表单、意图| C[产品控制器]
    AS --> C
    TS --> C
    Panel --> W[自解压工作流]
    C --> E[压缩解压、归档、队列、凭据、失败恢复]
    W --> J[自解压任务与冲突处理]
    C --> P[产品端口与系统集成]
    H[产品启动入口] -->|选择后端、注入服务| Host[桌面宿主]
    Host --> UI[MioUI 控件、布局、交互、帧调度]
    UI --> G[绘制指令与资源]
    G --> R[Direct2D、DirectWrite、D3D11]
    Host --> Contract[MioUI 扩展契约]
    C -->|归档拖出已准备的文件| Contract
    Contract -.实现.-> Ext[独立 Windows 扩展]
```

图中箭头表示调用或装配。页面只在一帧内借用受限接口。核心绘制与系统服务分别装配。声明业务意图后，控制器可在当前线程处理简短的状态变更，后台任务的准备与执行仍由业务层安排。

## 职责迁移

| 范围 | 本轮落实 | 证据 |
| --- | --- | --- |
| 主窗、任务、快捷窗口 | 隐藏宿主字段，页面不持有完整应用、任务句柄或工作线程通道。只读进度与作业标识不提供暂停、取消或写入接口。可编辑内容限于输入和展示状态 | [单帧接口](../packforge/src/app/boundary.rs)、[业务意图](../packforge/src/app/operations.rs) |
| 排队、失败、重试 | 展示摘要，队列按稳定标识重排或删除，过期标识无效。重试选项、密码、目标、选中文件留在控制器。失败列表直接按当前原因分类，避免逐行重复查找 | [队列](../packforge/src/services/queue.rs)、[列表](../packforge/src/app/view/queue_panel.rs) |
| 归档管理、拖放 | 归档会话、异步筛选、加载、应用更改、取消和临时目录由产品管理。列表仅编辑查询、选择与显示状态。拖入提示与放下共用类型规则，仅确认放下时访问文件系统 | [归档接口](../packforge/src/app/previewwin/access.rs)、[查询](../packforge/src/app/previewwin/filters/query.rs)、[拖出](../packforge/src/app/previewwin/transfer.rs)、[输入](../packforge/src/app/inputs.rs) |
| 密码库 | 未展开的列表只含临时标识、备注与使用次数。显式查看、编辑、填入和补输分别处理。记录刷新后旧标识失效。删除还会核对磁盘上的密码和备注。保留原有存储格式及未加密提示 | [凭据](../packforge/src/vault.rs)、[页面](../packforge/src/app/view/vault.rs) |
| 工具与自解压 | 工具控制器处理分卷识别、模式校验、执行与导出。自解压只给表单、只读状态和本帧操作，工作流在绘制外推进，关闭优先 | [工具](../packforge/src/app/tools.rs)、[自解压](../packforge/sfx/src/workflow.rs) |
| 权限及系统集成 | 每次启动提权任务独占临时目录，拒绝、失败或通道中断释放请求，成功后交接给运行会话。写权限探测使用唯一文件。注册表回归只使用隔离测试键 | [提权](../packforge/src/services/elevation.rs)、[关联](../packforge/src/assoc.rs)、[菜单](../packforge/src/menu.rs) |
| 平台能力 | 窗口动作、输入法、文件拖入拖出和回放策略由类型化接口接入。宿主保留事件循环、关闭决策、截图与帧调度。Windows 拖出改用类型化 COM 实现，修正手写回调顺序，区分复制、拒绝、取消和缺失 | [契约](../packforge/vendor/mioui/src/extensions.rs)、[Windows 实现](../packforge/vendor/mioui/extensions/windows/src/lib.rs)、[装配](../packforge/platform/src/lib.rs) |

这是一套进程内的类型与模块边界。产品页面和控制器仍处在同一 Rust 包，复用格式、状态等值类型。私有字段阻止页面通过现有接口取得运行对象。源码规则补查新增的直接依赖，无法充当进程沙箱或防御主动绕过检查的代码。

## 空闲唤醒的证据

此前 39、0、27 次更新的历史样本没有记录来源，不能逐次追溯。新探针把一次界面更新与一次绘制提交分开统计。分类覆盖指针移动、离开、键盘、拖放、焦点、位置和尺寸、遮挡、主题或缩放、系统重绘、定时及异步通知。多个来源可合并到同一轮，统计不记录输入内容。

1. **重复离开**。在已有离开状态下，向同一个测试窗口投递 39 次 `WM_MOUSELEAVE`。修复前发生 39 次指针更新，提交 0 次。修复后两项均为 0。根因是宿主对已离开的指针反复发送消失事件。每个窗口现在只在状态变化时发送，重新进入、失焦和缩放变化后重新判定。
2. **真实输入和回放**。交替坐标的 39 次移动在正常输入模式产生 39 轮指针更新。隔离回放中同组消息产生 0 次指针更新。自动回放只筛选物理输入，不拦截焦点、系统重绘、关闭、后台反馈或到期任务。正常发行版不安装回放策略。
3. **焦点**。和自解压截图同时运行时，主窗与 WARP 样本分别有 1 次和 8 次更新，全部带焦点变化标记，均未提交画面。单独复测恢复为 0。焦点变化需要维护输入法和指针状态，保留此类唤醒。
4. **内部调度**。已消费的通知不能重新创建过期工作。偏好快照与已保存内容一致时，不再安排 600 毫秒写入检查。静态探针遇到没有外部来源的更新会报错。更新次数不等于整个进程的系统中断数，未用这组数据折算功耗。

独立复测使用 160 Hz 显示器和 NVIDIA GeForce RTX 5090 D。每个场景先取活动帧样本，再稳定到约 2.8 秒，统计随后 1 秒，排除用于读取结果的最后一帧。更新耗时只涵盖 UI 更新，不含 GPU 执行和呈现。

| 场景 | 活动帧间隔中位数 ms | UI 更新中位数 / P95 µs | 静置更新 / 提交 |
| --- | ---: | ---: | ---: |
| 主窗口 | 6.238 | 100 / 170 | 0 / 0 |
| 60 帧限制 | 16.567 | 133 / 166 | 0 / 0 |
| WARP | 6.198 | 102 / 180 | 0 / 0 |
| 指定无效设备后回退 | 6.277 | 104 / 178 | 0 / 0 |
| 性能设置 | 6.226 | 109 / 127 | 0 / 0 |
| 5000 项归档 | 6.215 | 112 / 184 | 0 / 0 |
| 三窗口 | 6.241 | 131 / 171 | 0 / 0 |
| 活动任务 | 6.256 | 61 / 115 | 0 / 1 |

## 产品依赖和发行内容

[桌面输入清单](../packaging/mioui-desktop.inputs)选择 46 个构建输入，按上游相对路径、内容及规范化换行的摘要核对。相较全量同步的 59 项，归档了 13 个未选用输入。共享 Cargo 清单保留独立库的功能声明。其他平台的源码目录、图标路径集、绘制传输模块、Gallery 及测试资源没有复制进入桌面快照。

| 交付单元 | 实际启用的 MioUI 功能 | Windows 可选服务 | 裁剪前后字节数 |
| --- | --- | --- | ---: |
| 主程序，内含自解压桩 | desktop、windows-d2d、illustrations、reorder、sliders | backdrop、file-drop、file-drag | 34,937,344 → 34,639,360 |
| 独立自解压 | desktop、windows-d2d | 无额外服务，保留基础窗口、系统偏好、字体、输入法与剪贴板 | 1,822,208 → 1,524,736 |

两个入口分别构建，关闭隐式默认功能。自解压同时开启 Thin LTO，体积变化是组合结果，主程序与内嵌桩的节省不能相加。按模块裁剪，通用依赖内部未调用的函数由优化器和链接器处理。无法据此断言第三方库内每条指令都在运行时被调用。

使用 MSVC `dumpbin /imports` 核对，两者都导入 D3D11、Direct2D 与 DirectWrite。主程序导入 Shell 文件对象创建和拖出函数，系统导出表确认 Shell32 序号 88 对应 SHDoDragDrop。精简后的自解压不再导入这两项拖出实现。winit 的基础窗口消息支持仍在。内嵌自解压桩与独立发行版字节完全一致。

[打包检查](../packaging/check-ui-package.ps1)校验两个入口实际解析的功能、安装清单、测试探针和自解压桩。Inno Setup 7 复核包编译通过，压入 8 项，即主程序、7z.dll、许可证、菜单 DLL 和 4 个图标文件。未执行安装，未更换日常安装包或正式发布文件。

## 回归与复现

- 普通主程序 213 项、截图配置 214 项、自解压 8 项、共享平台包 2 项、菜单 1 项通过。不同构建含重复用例，不合计。普通发行版 `--version` 返回 1.0.0，`--selftest`、`--jobtest` 均退出 0。
- [源码边界检查](../packaging/check-boundaries.py)扫描页面组 58 个文件、控制器组 68 个、业务组 35 个。分组有重叠。[编译反例](../packaging/test-ui-isolation.py)先在临时副本正向编译，再逐行核对 16 个越权表达式的诊断代码。主程序 14 个、自解压 2 个均被拒绝。各产品包格式和 Clippy、快照校验及 Git 空白检查通过。
- 独立 MioUI 关闭默认功能 44 项、桌面 54 项、Windows 原生绘制及探针配置 61 项通过。独立 Windows 扩展默认配置 5 项、最小配置 3 项，Gallery 服务隔离 1 项通过。已验证跨进程剪贴板争用及释放恢复、临时 Shell 目标复制多目录中文名文件、源文件保留及取消回调。
- 主程序浅深色 242 张对照上一轮同版本结果，223 张 RGB 完全一致，19 张差异限于内存估算或任务速度和剩余时间区域。24 个底栏间距断言通过。凭据与输入收紧后另复拍 84 张，4 张仅有动态任务读数变化。按功能裁剪后又复拍 32 张主程序场景和 12 张真实自解压样包状态，均与对应参照一致。保留 R12 原图。
- 本地原始日志在 `dist/_archive/logs/arch-v2/`，其中 `leave-traced.log`、`leave-measured.log`、`idle-lean.log`、`suite-lean.log` 和 `suite-quiet.log` 分别记录前后对照、消息注入、并发窗口及安静复测。截图在 `docs/shots/_scratch/arch-v2/` 和 `docs/shots/_scratch/sfx/`。

从产品根目录运行。探针与截图分时执行，最后重建普通发行版。

```powershell
./packaging/sync-mioui.ps1 -Check
python packaging/check-boundaries.py
cargo check --locked --manifest-path packforge/Cargo.toml
python packaging/test-ui-isolation.py
cargo test --locked --manifest-path packforge/Cargo.toml --bins
cargo test --locked --manifest-path packforge/Cargo.toml --bins --features shot
cargo test --locked --manifest-path packforge/sfx/Cargo.toml --all-features
cargo test --locked --manifest-path packforge/platform/Cargo.toml --target-dir packforge/target
cargo test --locked --manifest-path menu/Cargo.toml
python docs/shots/matrix.py _scratch/arch-v2/repeat light dark
python docs/shots/sfx.py
cargo build --release --locked --manifest-path packforge/Cargo.toml --features shot,console
python docs/shots/render_probe.py --suite
python docs/shots/idle_input.py
cargo build --release --locked --manifest-path packforge/Cargo.toml
./packaging/check-ui-package.ps1 -Binaries
```

## 未覆盖的实机场景

本机仅检测到一台显示器，跨屏刷新率变化通过可控测试验证。没有实际批准 UAC、改动默认文件关联、安装或卸载右键菜单、手动拖到真实资源管理器窗口。分别覆盖了请求生命周期、临时注册表键、Shell 放置目标与回调。未运行远程 CI，未推送或发布。此次只验收 Windows 产品。
