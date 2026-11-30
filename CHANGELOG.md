# Changelog

本项目遵循 [Semantic Versioning](https://semver.org/)。

## [0.6.0] - 2026-11-30

### Added

- 桌面端支持直接粘贴系统文件剪贴板：在文件管理器中复制文件或文件夹后按 `Ctrl/⌘+V`，即可按原位共享加入清单；普通文本会自动打开文本投递弹窗并预填正文。

## [0.5.4] - 2026-11-30

### Added

- 新增 `packetboat-cli` / `packetboat-host` Linux headless 主机，复用配对、HTTP、上传下载、历史、文件监听和浏览器接收页。
- CLI 支持 XDG 数据目录、自定义接收目录、原位共享路径、配对开关、历史保留和 systemd user service。
- Tauri Linux 桌面端在 Ubuntu 26.04 / GNOME Wayland 实机验证：托盘、关闭到托盘、单实例、配对、上传下载、历史、文件选择、剪贴板、文件夹定位、置顶和接收目录扫描。
- Linux 发布包新增 `.deb`、AppImage、AppImage 自动更新元数据与 headless 主机压缩包；AppImage 自动启用 WebKitGTK 兼容绘制模式，deb 则继续使用系统 WebKit。CI 增加 Ubuntu 主机/桌面检查和 macOS 编译检查。
- macOS Tauri 平台配置、`.icns` 图标、本地网络用途说明与默认 APFS 大小写不敏感路径语义已补齐（仅代码级支持）。

### Changed

- Catalog 路径键改为平台语义：Windows/macOS 默认大小写不敏感，Linux 使用大小写敏感的 `/` 路径，避免错误合并不同文件。
- 应用数据目录支持 Windows LocalAppData、macOS Application Support 和 Linux XDG data home；接收目录跟随系统 Downloads 位置。
- 默认设备名改用跨平台主机名解析。

### Fixed

- 修复 Linux/WebKitGTK 隐藏托盘后旧 `WebKitWebProcess` 不退出、重复打开持续累积进程的问题；显式退出也会先清理内容进程，避免孤儿进程和崩溃报告。
- 端到端测试和传输基准的 loopback HTTP 客户端显式绕过系统代理，消除代理环境下偶发 502。

## [0.5.3] - 2026-11-29

### Added

- **低内存托盘模式**：隐藏后默认等待 10 分钟释放 WebView（可在 0/1/5/10/30 分钟间配置），保留 Rust 服务与托盘；再次打开自动重建窗口。未提交的文本草稿会持久化，避免 WebView 重建导致丢失。
- 新增桌面端资源审计脚本 `pnpm run audit:desktop`，支持多轮隐藏/恢复验证和长时间 soak 模式。
- 新增 5000 条目目录规模测试、Catalog 版本测试与传输事件通道测试。

### Changed

- 桌面端运行时轮询合并为单个快照命令，历史数据按需附带；空闲设备/历史刷新降为 2s，完整 Catalog 仅在版本变化或状态事件时拉取。
- 活跃传输改为 Rust 版本通道推送合并事件，前端不再以 500ms 轮询进度；窗口隐藏或销毁时不推送。
- 主窗口隐藏到托盘或最小化后暂停前端轮询，恢复显示后立即刷新状态、设备和传输快照。
- 文件监听 tick 从 100ms 放宽到 200ms，在保持同等去抖延迟的同时减少空闲唤醒。
- 启动更新检查延后到首屏完成 5 秒后，避免与初始化争抢网络和 CPU。

## [0.5.2] - 2026-11-26

### Added

- **桌面端文本投递**：主程序共享文件区新增「投递文本」入口，可直接填写标题和正文、读取系统剪贴板，写入接收目录并加入共享清单；失败时保留草稿。

## [0.5.1] - 2026-11-25

### Security

- 升级 `rustls`、`rustls-webpki`、`url`、`tokio`、`cookie` 与 `clipboard-win`，修复 2026-11-25 新披露的依赖安全公告。
- 关闭 Tauri Updater 未使用的 ZIP 解包特性，移除 updater 带入的可达提取攻击面；集成测试改用项目已有的 `async-zip` 只读解析。
- 对 `chrono` 的“停止维护”公告做有理由的临时忽略：该依赖由 Tauri/Specta 工具链强制引入，公告不含已知漏洞。

## [0.5.0] - 2026-11-25

### Added

- **主机侧传输历史**：上传/下载结束后写入数据目录 `history.json`（完成 / 取消 / 中断，新到旧）。桌面端侧栏与浏览器接收页共用同一份历史；`GET /api/history`、`DELETE /api/history` 与 Tauri 命令 `get_transfer_history` / `clear_transfer_history` / `set_history_retention` 提供读取、清空与保留天数配置。默认保留 **7 天**（`settings.history_retention_days`，0–365，0 关闭并清空），最多保留 500 条；不删除已收磁盘文件。
- **文本 / 剪贴板投递**：接收页新增文本投递卡，可粘贴剪贴板正文后一键投递（按 UTF-8 字节上限 64KB）。服务端 `POST /api/notes` 把短文本写入接收目录 `.txt` 并以 `is_note` 登记共享清单；桌面端与网页文件架展示「文本投递」徽标，移出清单仍不删除磁盘文件。
- **文本预览与复制**：新增 `GET /api/files/{id}/text` 与 Tauri 命令 `get_note_content`。浏览器可打开纯文本预览并一键复制，桌面端文件行可直接复制正文；预览不会产生下载历史或增加下载次数。

### Changed

- 传输历史条目改为 `transferred_bytes` / `total_bytes` 两个字段，中断时能准确展示已传字节与文件总大小；旧版 `size` 字段在读取时自动兼容。
- 每次实际传输使用独立历史事件 ID；同一文件的并发 Range 仍合并为一个进行中任务，但下一轮重新下载会生成新的历史条目。
- 文本投递失败时保留标题和正文草稿，前端按 UTF-8 字节实时显示额度，超限时直接禁止提交。

### Fixed

- 修复同一文件重复下载只保留最后一条历史的问题。
- 修复 Range 续传成功后被误判为中断、且无法累计下载次数的问题。
- 修复浏览器关闭或断网后上传任务静默消失、不记录中断历史的问题；暂停任务不再因 60 秒无活动被误删。
- 修复零字节文件完整下载不写历史的问题。
- 修复文本投递出错后草稿立即被清空的数据丢失问题。
- 修复中文标题生成本地文件名时按字节截断可能导致服务端崩溃的问题。
- 修复包含大量 JSON 转义字符的合法 64KB 文本被请求体上限误拒的问题。
- 修复自动生成的 `bindings.ts` 尾随空格导致 `git diff --check` 失败的问题。

### Removed

- **浏览器本地传输历史**：原先基于 `localStorage` 的接收页历史已移除，改为上述主机侧历史。

## [0.4.0] - 2026-09-20

### Added

- **文件列表多维排序**：桌面端共享清单与浏览器接收页文件架均可按文件名、大小、类型、来源、修改时间、下载次数排序；桌面列头可点切换升降序，网页端提供排序下拉与方向切换。
- **已连接设备监控**：配对会话与免配对访问登记 IP、User-Agent、最近活动与长连接状态；设备名优先从 UA 提取 Android 机型（如 `PJZ110`），否则显示「系统 + 浏览器」；SSE 打开算「连接中」，页面关闭后自动从列表移除。
- **下载次数**：仅在**完整下载完成后**累计并写入 `catalog.json`（路径键，含 inbox 本地扫描条目）；同一传输会话内并发 Range / 重复结束回调只计 **1 次**；中断、取消、HEAD、304 不计；列表展示「下载 N 次」，可按次数排序。
- **桌面端实时传输监控**：侧栏「传输中」两行布局（标题 + 状态/操作），展示文件名、方向、进度、速度、设备名/IP；支持**暂停 / 继续 / 停止**；约 1 秒轮询 `get_active_transfers`。
- **传输注册表 `TransferRegistry`**：多任务并行不互相覆盖；任务栏总进度仍由 `get_transfer_progress` 提供。
- **下载并发保护（同端口）**：恢复 HTTP Range（可续传）；同一 IP 并发下载流上限（默认 3），超出返回 429；停止传输后约 20 秒冷却，避免浏览器 Range 重试把任务“复活”。
- **API / 命令**：`GET /api/devices`、`GET /api/transfers`；Tauri 命令 `get_connected_devices`、`get_active_transfers`、`pause_transfer`、`resume_transfer`、`cancel_transfer`。

### Changed

- 接收页下载链接与页面**同源同端口**（不使用下载专用端口），浏览器连接池策略更简单，防火墙只需放行主端口。
- 「检查更新」失败改为 **toast** 提示，不再占用内容区横幅；约 4 秒自动消失。
- 桌面布局：窗口非全屏时**禁止整页滚动**；顶栏与页脚固定，左侧清单与右侧设置栏各自内部滚动。
- 传输中 / 已连接设备等长文案自动换行，不再被省略号截断。
- 「一键清空」按钮固定最小宽度，避免文案折行。
- 浏览器接收页对瞬时网络失败更宽容：中文提示、自动重连，降低大文件下载时的「Failed to fetch」干扰。
- 设备列表与传输列表由桌面端低频轮询刷新，无需手动刷新网页。

### Fixed

- 大文件并行 Range 挤占同源连接导致接收页断线/报错的问题（限并发 + 同端口策略）。
- 同一次下载被重复计入下载次数的问题。
- 桌面端停止传输首次可能无效的问题（取消冷却 + 流内 `finished` 标志）。
- 窗口缩小后整页连同页眉页脚一起滚动的问题。

## [0.3.0] - 2026-09-18

### Added

- 品牌标 **PB-05 私域航迹**：共享 `BrandMark` 组件、应用图标（Tauri/托盘/favicon）与 `docs/images` 品牌资产；README 配图已同步重拍。
- 桌面命令条配对码旁支持手动刷新：热更新六位码、不重启服务；已配对设备会话保持有效，新设备需使用新码。

### Changed

- 桌面端与浏览器接收页的品牌字标由旧 “L” 占位替换为私域航迹图标。
- 桌面端内容区不再整页滚动：提示条常驻上方，左侧共享清单与右侧设置栏各自独立滚动。
- **安全边界**：移出共享清单 / 取消共享 / HTTP DELETE 一律不再删除磁盘文件。本地文件（inbox）与远程接收文件只从清单隐藏或移除记录，接收目录中的实体文件始终保留。
- 接收设置新增独立「重新扫描接收目录」按钮：把此前移出清单的本地文件加回来；与「共享目录内全部文件」开关键解耦，重启应用不会自动恢复。

## [0.2.0] - 2026-09-18

### Added

- 桌面端「共享目录内全部文件」开关：开启后接收目录顶层文件与文件夹会出现在共享清单，便于整夹共享；默认关闭。
- 真实 HTTP 场景与压力测试套件（`scenario_stress`）：覆盖鉴权、上传下载、并发、Range、流式 ZIP、inbox、分块续传等。
- 可配置上传并发数、传输历史记录、单任务暂停/继续（浏览器接收页）。

### Changed

- 文件夹下载改为真正的流式 ZIP：边读源目录边压缩发送，不再先完整落地临时压缩包。
- 目录表列表增加短 TTL 缓存，并用文件系统监听做增量刷新，降低大目录反复 stat 的成本。
- 桌面头部方案 A：标题栏只保留系统 chrome，品牌标只出现在命令条；页脚文案左成组、操作在列表宽度右端。
- 网页端接收页改为双栏工作区；手机端隐藏扫码卡、会话信息置顶。

## [0.1.0] - 2026-09-11

首次公开发布。此前的 0.2.0 / 0.3.0 为内部迭代版本，从未公开发布，历史条目已并入本版本。

### Added

- 局域网浏览器文件分享：发送端无需安装客户端，输入六位配对码即可上传/下载。
- 浏览器分块上传、连接中断后的缺块续传、失败重试和逐块 SHA-256 完整性校验。
- 受认证保护的上传会话 API，支持进度查询、幂等块重试、完成提交和取消清理。
- 上传队列实时速度与预计剩余时间，弱网停滞时会清除过期估算。
- 浏览器接收页完整 Vue/TypeScript 源码，以及桌面/浏览器统一构建入口。
- 根级 pnpm workspace 和嵌入资源同步脚本，CI 会校验浏览器构建产物未过期。
- 端到端传输基准，覆盖大文件、带宽/延迟/抖动弱网、并发上传、并行 Range 下载和中断恢复。
- 手动及每周 GitHub Benchmark 工作流，输出 Markdown 和 JSON 报告。
- 服务启动时回收超过 24 小时的残留上传和文件夹 ZIP 临时文件。
- 上传前检查接收目录可用空间，空间不足时返回 HTTP 507。
- 识别上传过程中发生的磁盘写满错误，并返回明确错误信息。
- 应用内自动更新：接入 `tauri-plugin-updater`，启动时静默检查、发现新版本后一键安装重启；Release 工作流自动生成 `latest.json` 清单并对更新包签名。
- 桌面端一键清空共享清单，清空操作只移除记录，不删除磁盘文件。
- 基于 Node.js 内置测试运行器的前端传输指标单元测试，并接入 CI。

### Changed

- 原位共享文件与文件夹，只记录路径，不复制也不移动源文件；接收目录不再被自动扫描为共享文件。
- 中断恢复基准改为验证实际的分块续传路径和恢复阶段传输量。
- 按 Tauri 2 官方规范对齐桌面端工程：启用 CSP（`csp`/`devCsp`），`devUrl` 改用 `127.0.0.1`，显式声明窗口 `label`；`lib.rs` 拆分为 commands/state/events/error/tray/window 模块并以 `thiserror` 统一错误类型；接入 `tauri-specta` 从 Rust 生成 `bindings.ts`（命令、事件与数据类型全量类型安全）。
- 桌面端配置去重与安全收紧：`tauri.conf.json` 省略 `version` 字段改为自动继承 Cargo 包版本；CSP 移除未使用的 `asset:`/`customprotocol:` 来源；CI 集成版本一致性校验、`tauri build --no-bundle` 构建验证与 `cargo-deny` 依赖审计。
- 升级传递依赖 `h2` 至 0.4.19，消除 RUSTSEC-2026-0258（无界空 DATA 帧队列）安全公告。
- 前端接入 ESLint 10（`eslint-plugin-vue` essential + TypeScript recommended），CI 新增 lint 门禁。

### Fixed

- 修复分块上传在目录表登记失败时丢失已上传数据的问题：现在会回滚到临时文件，客户端重试提交即可恢复。
- 修复桌面端冷启动时界面可能停留在「服务已停止」状态的问题：自动开服完成后主动广播状态变更。
- 修复浏览器接收页 SSE 断线重连后文件列表不补拉的问题，断线窗口内的变更现在会自动同步。
- 修复一次 multipart 上传超过 50 个文件时被静默截断的问题，现在返回明确错误。
- 修复并发打包文件夹下载时 ZIP 临时文件名可能冲突、下载内容被污染的问题，改用密码学随机命名。
- 目录表列表的磁盘元数据读取移出锁外，避免大目录或慢速盘阻塞并发的列表、下载与上传操作。
- 配对失败后清空输入并进入短暂冷却；桌面端新增手动「检查更新」入口与更新失败重试。

### Removed

- 移除独立命令行服务端（`packetboat` CLI），仅保留 Windows 桌面端。

[Unreleased]: https://github.com/Jadramcool/package-boat/compare/v0.6.0...HEAD
[0.6.0]: https://github.com/Jadramcool/package-boat/compare/v0.5.4...v0.6.0
[0.5.4]: https://github.com/Jadramcool/package-boat/compare/v0.5.3...v0.5.4
[0.5.3]: https://github.com/Jadramcool/package-boat/compare/v0.5.2...v0.5.3
[0.5.2]: https://github.com/Jadramcool/package-boat/compare/v0.5.1...v0.5.2
[0.5.1]: https://github.com/Jadramcool/package-boat/compare/v0.5.0...v0.5.1
[0.5.0]: https://github.com/Jadramcool/package-boat/compare/v0.4.0...v0.5.0
[0.4.0]: https://github.com/Jadramcool/package-boat/compare/v0.3.0...v0.4.0
[0.3.0]: https://github.com/Jadramcool/package-boat/compare/v0.2.0...v0.3.0
[0.2.0]: https://github.com/Jadramcool/package-boat/compare/v0.1.0...v0.2.0
[0.1.0]: https://github.com/Jadramcool/package-boat/releases/tag/v0.1.0
