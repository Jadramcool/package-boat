# Architecture

PacketBoat 将传输能力集中在 `packetboat-core`，桌面端只负责生命周期与交互。

```text
Vue browser UI ── HTTP/SSE ──> packetboat-core
                                  ↑
                                  └────── packetboat-desktop (Tauri commands)
                                                   ↑
                                             Vue desktop UI
```

两个 Vue 界面位于同一个 pnpm/Vite 包。根组件根据 Tauri 运行时选择桌面入口，否则加载浏览器入口；浏览器侧的配对、文件架、投递队列等组件集中在 `apps/desktop/src/web`。生产构建完成后，脚本会把 Vite 产物及 gzip 变体同步到 `packetboat-core/assets/dist`，由 `rust-embed` 编入 CLI 和桌面服务。

## 核心模块

- `server.rs`：Axum 路由、认证中间件、上传、Range 下载、SSE、文本投递与安全响应头。
- `files.rs`：文件名净化、临时文件落盘、唯一命名、文本投递（`save_note`）和文件夹 ZIP。
- `uploads.rs`：分块上传会话、块摘要校验、缺块查询、取消和原子提交。
- `catalog.rs`：共享条目持久化。`linked` 只引用用户明确选择的原文件，`received` 只指向本次服务明确接收的上传文件；`inbox` 为可选开启的接收目录顶层扫描项。`list()` 带短 TTL 缓存；文件系统事件通过 `apply_path_event` 增量刷新命中条目。
- `auth.rs`：随机配对码、IP 尝试限制和内存会话。
- `host.rs`：服务启动、停止、端口回退和状态管理。
- `hub.rs`：非阻塞 SSE 广播；慢消费者不会阻塞文件操作。
- `watch.rs`：非递归监听条目父目录，事件去抖后增量刷新目录表并广播。

## 传输路径

浏览器先创建上传会话，再按服务端协商的块大小写入接收目录中的随机 `.part` 文件。每块都携带 SHA-256，服务端验证、定点写入并同步后才记录为已接收；客户端重新连接时查询会话，只补传缺失块。全部块完成后，服务在短临界区内选择唯一文件名并原子重命名，随后更新 catalog。传统 multipart 端点继续保留供兼容客户端使用。空间不足返回 HTTP 507，其他失败也会清理临时文件。

服务启动时默认不会扫描或共享接收目录中的既有普通文件，只回收接收目录和系统临时目录中严格匹配 PacketBoat 命名规则且超过 24 小时的残留 `.part` 文件；普通文件、符号链接和仍然较新的传输文件不会被删除。开启「共享目录内全部文件」后，接收目录顶层的文件/文件夹会以 `inbox` 来源出现在列表中，便于整夹共享。

单文件下载使用 256 KiB 流缓冲，并在 Reader 层严格限制 Range 长度。文件夹下载在内存管道中边遍历边用 Deflate 压缩并流式发送（data descriptor），不再先把完整临时 ZIP 落到磁盘；客户端断开时打包任务随管道关闭而中止。

桌面端文件粘贴由 `read_clipboard_content` 在用户显式操作时读取系统剪贴板：优先读取文件管理器提供的本地文件路径，回退到普通文本，再交给既有 `add_linked_files` 或文本投递链路。应用不会监听剪贴板变化。

文本 / 剪贴板投递可从桌面主程序的 Tauri 命令 `create_note` 或浏览器 `POST /api/notes` 发起：正文上限 64KB（按 UTF-8 字节计算），服务端写入接收目录唯一命名的 `.txt`，再以 `is_note=true` 的 `received` 条目登记 catalog；与上传共用移出清单「只改记录、不删盘」的安全边界。`GET /api/files/{id}/text` 和桌面命令 `get_note_content` 只读取已登记、可用且不超过 64KB 的文本条目，供预览与复制，不计下载次数。

传输结束后由 `TransferRegistry` 写入主机侧历史（`history.rs` → 数据目录 `history.json`）：状态为 `complete` / `cancelled` / `incomplete`。每个实际传输事件生成独立历史 ID；并发 Range 共用一个任务，后续重新下载则生成新记录。条目同时保存实际 `transferred_bytes` 与 `total_bytes`，按 `settings.history_retention_days`（默认 7 天，0 关闭并清空）和 500 条硬上限裁剪。桌面通过 Tauri 命令、浏览器通过 `GET/DELETE /api/history` 读取与清空。

## 主机入口

同一 `packetboat-core` 由两个宿主复用：

- `packetboat-desktop`：Windows / Linux Tauri 图形宿主；macOS 已提供平台配置并通过 CI 编译检查，暂未做运行时验证。
- `packetboat-cli`：跨平台 headless 宿主，Linux 通过 systemd user service 或直接运行 `packetboat-host`。

CLI 和桌面端共享同一 Catalog、设置、传输历史与 HTTP 服务；Linux 路径键使用大小写敏感的 `/` 语义，Windows 使用大小写不敏感的 `\` 语义，macOS 按默认 APFS 行为使用大小写不敏感的 `/` 语义。

## 桌面资源边界

桌面端通过单个运行时快照获取设备、活跃传输、任务栏进度和按需历史。Catalog 使用单调 revision：只有真实条目/下载次数变化时才重新拉取完整清单，避免大目录每 5 秒重复序列化。

传输进度由核心层 `watch` 版本通道合并为 Tauri 事件，窗口隐藏或销毁时不向前端推送。关闭到托盘后默认保留窗口 10 分钟；超时销毁 WebView，只保留 Rust 服务与托盘，再次打开时重建窗口并从快照恢复界面。Linux/WebKitGTK 会在销毁隐藏窗口前显式终止 WebProcess，并在显式退出/更新重启时等待内容进程结束，避免重复恢复累积进程或留下孤儿进程。显式退出和更新重启不受“最后窗口关闭”保护影响。

## 持久化

设置、catalog 与传输历史使用“同目录临时文件 → 同步 → 原子替换”写入。catalog 只在用户明确共享文件或上传完成时登记条目；接收目录中的既有文件仅在开启 inbox 扫描时出现在列表，且不会写入 catalog.json。

## 安全边界

- 浏览器 API 除设备信息和配对接口外均要求有效会话。
- 配对失败按来源 IP 限速；会话仅保存在内存并通过 HttpOnly、SameSite Cookie 传递。
- 共享目标拒绝符号链接；下载只解析 catalog 条目或开启后的 inbox 顶层扫描项。
- 默认无 TLS，因此部署边界是可信局域网。
