// Tauri 命令桥：封装 tauri-specta 生成的 commands，前端组件不直接接触 tauri API。
// 命令签名与 Rust `commands.rs` 由 bindings.ts 同步，新增命令需在 Rust 侧
// `collect_commands!` 注册后重跑 `cargo test -p packetboat-desktop` 重新导出。
import { commands, events, type ActiveTransfer, type AppError, type ClipboardContent, type ConnectedDevice, type DesktopSnapshot, type HistoryEntry, type Item, type TransferProgress } from './bindings'
import type { DesktopSettings, DesktopState } from './types'

/** 旧命名别名（组件层仍使用 DesktopItem）。 */
export type { DesktopState } from './types'
export type DesktopItem = Item

/** 把 tauri-specta 的 typedError 结果解包为旧式「成功返回值 / 失败抛错」语义。 */
async function unwrap<T>(result: Promise<{ status: 'ok'; data: T } | { status: 'error'; error: AppError }>): Promise<T> {
  const resolved = await result
  if (resolved.status === 'ok')
    return resolved.data
  const message = typeof resolved.error === 'string' ? resolved.error : '操作失败，请稍后重试'
  throw new Error(message)
}

export async function getState(): Promise<DesktopState> {
  return commands.getState()
}

/** 一次 IPC 获取桌面端运行时快照；历史列表可按需附带。 */
export async function getDesktopSnapshot(includeHistory = true): Promise<DesktopSnapshot> {
  return commands.getDesktopSnapshot(includeHistory)
}

/** 当前已连接设备（服务未运行时返回空列表）。 */
export async function getConnectedDevices(): Promise<ConnectedDevice[]> {
  return commands.getConnectedDevices()
}

/** 当前活跃传输任务。 */
export async function getActiveTransfers(): Promise<ActiveTransfer[]> {
  return commands.getActiveTransfers()
}

/** 主机侧传输历史（新到旧）。 */
export async function getTransferHistory(): Promise<HistoryEntry[]> {
  return commands.getTransferHistory()
}

/** 读取文本投递正文，供一键复制。 */
export async function getNoteContent(id: string): Promise<string> {
  return unwrap(commands.getNoteContent(id))
}

/** 桌面主程序直接投递文本。 */
export async function createNote(title: string, content: string): Promise<DesktopItem> {
  return unwrap(commands.createNote(title, content))
}

/** 清空传输历史，返回删除条数。 */
export async function clearTransferHistory(): Promise<number> {
  return unwrap(commands.clearTransferHistory())
}

/** 更新隐藏到托盘后释放 WebView 的等待分钟数；0 关闭。 */
export async function setLowMemoryTrayMinutes(minutes: number): Promise<DesktopSettings> {
  return unwrap(commands.setLowMemoryTrayMinutes(minutes))
}

/** 更新传输历史保留天数（0 关闭并清空）。 */
export async function setHistoryRetention(days: number): Promise<DesktopSettings> {
  return unwrap(commands.setHistoryRetention(days))
}

/** 主动停止传输任务。 */
export async function cancelTransfer(id: string): Promise<boolean> {
  return unwrap(commands.cancelTransfer(id))
}

/** 暂停传输任务。 */
export async function pauseTransfer(id: string): Promise<boolean> {
  return unwrap(commands.pauseTransfer(id))
}

/** 继续传输任务。 */
export async function resumeTransfer(id: string): Promise<boolean> {
  return unwrap(commands.resumeTransfer(id))
}

export async function addLinkedFiles(paths: string[]): Promise<DesktopItem[]> {
  return unwrap(commands.addLinkedFiles(paths))
}

/** 读取系统剪贴板中的文件/文本；仅响应用户显式粘贴，不后台轮询。 */
export async function readClipboardContent(): Promise<ClipboardContent> {
  return unwrap(commands.readClipboardContent())
}

export async function chooseLinkedFiles(): Promise<DesktopItem[]> {
  return unwrap(commands.chooseLinkedFiles())
}

export async function unshare(id: string): Promise<void> {
  await unwrap(commands.unshare(id))
}

export async function clearSharedFiles(): Promise<number> {
  return unwrap(commands.clearSharedFiles())
}

export async function chooseReceiveDirectory(): Promise<string> {
  return unwrap(commands.chooseReceiveDirectory())
}

export async function toggleServer(): Promise<void> {
  await unwrap(commands.toggleServer())
}

/** 更新「是否需要配对码访问」；后端写设置并在服务运行中时重启。 */
export async function setRequirePairing(enabled: boolean): Promise<DesktopSettings> {
  return unwrap(commands.setRequirePairing(enabled))
}

/** 更新「是否展示接收目录内既有文件」；便于把接收目录当共享文件夹用。 */
export async function setShareReceiveDir(enabled: boolean): Promise<DesktopSettings> {
  return unwrap(commands.setShareReceiveDir(enabled))
}

/** 重新扫描接收目录：把已移出清单的本地文件加回来（不删磁盘）。 */
export async function rescanReceiveDir(): Promise<number> {
  return unwrap(commands.rescanReceiveDir())
}

/** 手动刷新配对码（不重启服务）；返回新的六位码。 */
export async function refreshAccessCode(): Promise<string> {
  return unwrap(commands.refreshAccessCode())
}

export async function revealItem(id: string): Promise<void> {
  await unwrap(commands.revealItem(id))
}

export async function getTransferProgress(): Promise<TransferProgress> {
  return commands.getTransferProgress()
}

export { events }
