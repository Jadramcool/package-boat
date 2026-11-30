import { computed, onUnmounted, readonly, shallowRef } from 'vue'
import { type UnlistenFn } from '@tauri-apps/api/event'
import { getCurrentWebview } from '@tauri-apps/api/webview'
import { ProgressBarStatus, getCurrentWindow } from '@tauri-apps/api/window'
import { writeText } from '@tauri-apps/plugin-clipboard-manager'
import { openUrl } from '@tauri-apps/plugin-opener'
import {
  addLinkedFiles,
  cancelTransfer as cancelTransferCommand,
  clearSharedFiles as clearSharedFilesCommand,
  clearTransferHistory as clearTransferHistoryCommand,
  chooseLinkedFiles,
  chooseReceiveDirectory as chooseReceiveDirectoryCommand,
  createNote as createNoteCommand,
  events,
  getDesktopSnapshot,
  getNoteContent,
  getState,
  pauseTransfer as pauseTransferCommand,
  readClipboardContent,
  refreshAccessCode as refreshAccessCodeCommand,
  rescanReceiveDir as rescanReceiveDirCommand,
  resumeTransfer as resumeTransferCommand,
  revealItem as revealItemCommand,
  setHistoryRetention as setHistoryRetentionCommand,
  setLowMemoryTrayMinutes as setLowMemoryTrayMinutesCommand,
  setRequirePairing as setRequirePairingCommand,
  setShareReceiveDir as setShareReceiveDirCommand,
  toggleServer as toggleServerCommand,
  unshare as unshareCommand,
} from '@/api'
import type { DesktopDevice, DesktopHistoryEntry, DesktopState, DesktopTransfer, LocalAddress, TransferProgress } from '@/types'

const autoPairPreferenceKey = 'packetboat:auto-pair-by-qr'
const alwaysOnTopPreferenceKey = 'packetboat:always-on-top'
const snapshotPollMs = 2_000
const historyPollMs = 2_000

/** 地址列表兜底：老版本后端只给 `urls`，没有 `addresses` 元信息。 */
function addressMetaOf(state: DesktopState | null): readonly LocalAddress[] {
  const host = state?.host
  if (!host) return []
  if (host.addresses.length > 0) return host.addresses
  return host.urls.map(url => {
    const ip = url.replace(/^https?:\/\//, '').replace(/:\d+$/, '')
    return {
      url,
      interface: '',
      ip,
      prefix_len: null,
      virtual_link: false,
      tier: 0,
    } satisfies LocalAddress
  })
}

export function useDesktopHost() {
  const state = shallowRef<DesktopState | null>(null)
  /** 已连接设备：随统一运行时快照刷新，保证关闭网页后能及时从列表消失。 */
  const devices = shallowRef<readonly DesktopDevice[]>([])
  /** 活跃传输任务：有传输时 500ms 刷新，空闲时随快照降到 2s。 */
  const transfers = shallowRef<readonly DesktopTransfer[]>([])
  /** 主机侧传输历史（新到旧）。 */
  const history = shallowRef<readonly DesktopHistoryEntry[]>([])
  const loading = shallowRef(true)
  const busy = shallowRef('')
  const errorMessage = shallowRef('')
  const noticeMessage = shallowRef('')
  const copied = shallowRef('')
  const selectedAccessURL = shallowRef('')
  const autoPairByQR = shallowRef(loadAutoPairPreference())
  const alwaysOnTop = shallowRef(loadAlwaysOnTopPreference())
  const dragActive = shallowRef(false)
  let cancelStateEvent: UnlistenFn | undefined
  let cancelErrorEvent: UnlistenFn | undefined
  let cancelNoticeEvent: UnlistenFn | undefined
  let cancelWindowVisibilityEvent: UnlistenFn | undefined
  let cancelTransfersEvent: UnlistenFn | undefined
  let cancelDragDrop: UnlistenFn | undefined
  let visibilityChangeHandler: (() => void) | undefined
  let copyTimer = 0
  let noticeTimer = 0
  let snapshotTimer = 0
  let snapshotInFlight = false
  let stateRefreshInFlight = false
  let stateRefreshQueued = false
  let pollingActive = false
  let nativeWindowVisible = true
  let documentVisible = typeof document === 'undefined' || document.visibilityState !== 'hidden'
  let refreshPending = false
  let taskbarProgressSet = false
  let lastHistorySyncAt = 0
  let lastCatalogRevision = -1

  async function syncRuntimeSnapshot(includeHistory = false) {
    if (snapshotInFlight)
      return
    snapshotInFlight = true
    try {
      const snapshot = await getDesktopSnapshot(includeHistory)
      devices.value = snapshot.devices
      transfers.value = snapshot.transfers
      if (snapshot.history) {
        history.value = snapshot.history
        lastHistorySyncAt = Date.now()
      }
      if (snapshot.catalog_revision !== lastCatalogRevision)
        void refresh().catch(() => {})
      await syncTaskbarProgress(snapshot.progress)
    }
    catch {
      // 服务未运行或瞬时失败时保留上一次快照
    }
    finally {
      snapshotInFlight = false
    }
  }

  async function syncTaskbarProgress(progress: TransferProgress) {
    try {
      if (!progress.active) {
        if (!taskbarProgressSet)
          return
        await getCurrentWindow().setProgressBar({ status: ProgressBarStatus.None })
        taskbarProgressSet = false
        return
      }
      if (progress.total && progress.total > 0) {
        // Windows 任务栏进度值范围为 0-100（SetProgressValue 的 nCompleted）
        const percent = Math.min(100, Math.round((progress.done / progress.total) * 100))
        await getCurrentWindow().setProgressBar({
          status: ProgressBarStatus.Normal,
          progress: percent,
        })
      }
      else {
        await getCurrentWindow().setProgressBar({ status: ProgressBarStatus.Indeterminate })
      }
      taskbarProgressSet = true
    }
    catch {
      // 窗口隐藏或关闭过程中可能失败，下一轮快照会重试
    }
  }

  /** 停止一个传输任务（下载流中止并从列表移除）。 */
  async function cancelTransfer(id: string) {
    // 乐观更新：先从列表拿掉，避免命令返回前看起来“没停掉”
    transfers.value = transfers.value.filter(item => item.id !== id)
    try {
      await cancelTransferCommand(id)
    }
    catch (error) {
      errorMessage.value = messageFrom(error)
    }
    finally {
      await syncRuntimeSnapshot(true)
    }
  }

  async function pauseTransfer(id: string) {
    try {
      await pauseTransferCommand(id)
    }
    catch (error) {
      errorMessage.value = messageFrom(error)
    }
    finally {
      await syncRuntimeSnapshot(true)
    }
  }

  async function resumeTransfer(id: string) {
    try {
      await resumeTransferCommand(id)
    }
    catch (error) {
      errorMessage.value = messageFrom(error)
    }
    finally {
      await syncRuntimeSnapshot(true)
    }
  }

  async function refresh() {
    if (stateRefreshInFlight) {
      stateRefreshQueued = true
      return
    }
    stateRefreshInFlight = true
    try {
      do {
        stateRefreshQueued = false
        const next = await getState()
        state.value = next
        lastCatalogRevision = next.catalog_revision
      } while (stateRefreshQueued)
    }
    finally {
      stateRefreshInFlight = false
    }
  }

  function clearPollingTimers() {
    window.clearTimeout(snapshotTimer)
    snapshotTimer = 0
  }

  function scheduleSnapshot(delay: number) {
    window.clearTimeout(snapshotTimer)
    snapshotTimer = 0
    if (!pollingActive)
      return
    snapshotTimer = window.setTimeout(() => {
      snapshotTimer = 0
      if (!pollingActive)
        return
      const includeHistory = Date.now() - lastHistorySyncAt >= historyPollMs
      void syncRuntimeSnapshot(includeHistory).finally(() => {
        if (pollingActive)
          scheduleSnapshot(snapshotPollMs)
      })
    }, delay)
  }

  function refreshRuntimeNow() {
    refreshPending = false
    void refresh().catch(() => {})
    void syncRuntimeSnapshot(true)
  }

  function updatePollingState(refreshImmediately = false) {
    const nextActive = !loading.value && nativeWindowVisible && documentVisible
    if (nextActive === pollingActive)
      return

    pollingActive = nextActive
    clearPollingTimers()
    if (!pollingActive) {
      refreshPending = true
      return
    }

    if (refreshImmediately || refreshPending) {
      refreshPending = false
      void refresh().catch(() => {})
      scheduleSnapshot(0)
    }
    else {
      scheduleSnapshot(snapshotPollMs)
    }
  }

  function requestRuntimeRefresh() {
    if (!pollingActive) {
      refreshPending = true
      return
    }
    refreshRuntimeNow()
  }

  const linkedCount = computed(() => state.value?.items.filter(item => item.source_type === 'linked').length ?? 0)
  const receivedCount = computed(() => state.value?.items.filter(item => item.source_type === 'received').length ?? 0)
  const inboxCount = computed(() => state.value?.items.filter(item => item.source_type === 'inbox').length ?? 0)
  /** 候选地址（带可达性元信息），已由后端按可达性排序。 */
  const addresses = computed<readonly LocalAddress[]>(() => addressMetaOf(state.value))
  /** 首选地址：可达性最高的一条（tier 最小，后端已排好序）。 */
  const primaryAddress = computed(() => addresses.value[0] ?? null)
  /** 当前选中的地址元信息；选中项失效时回落到首选地址。 */
  const activeAddress = computed(() =>
    addresses.value.find(a => a.url === accessURL.value) ?? primaryAddress.value,
  )
  /**
   * 明确不可达（虚拟网卡 / 点对点链路）：需要给用户黄色警示。
   * 仅在存在更优候选时告警，避免全机只有虚拟网卡时满屏红字。
   */
  const addressUnreachable = computed(() => {
    const active = activeAddress.value
    if (!active || addresses.value.length < 2) return false
    return active.tier >= 2
  })
  /** 除当前地址外还有别的候选（决定是否显示地址切换器）。 */
  const hasAlternateAddresses = computed(() =>
    addresses.value.filter(a => a.tier < 2).length > 1 || addresses.value.length > 1,
  )

  const accessURL = computed(() => {
    const urls = state.value?.host.urls ?? []
    return urls.includes(selectedAccessURL.value) ? selectedAccessURL.value : (urls[0] ?? '')
  })
  const accessURLIndex = computed(() => Math.max(0, state.value?.host.urls.indexOf(accessURL.value) ?? 0))
  /** 是否需要配对码访问（服务端设置）；旧后端无此字段时按开启处理。 */
  const requirePairing = computed(() => state.value?.settings.require_pairing ?? true)
  /** 是否把接收目录既有文件列入共享清单。 */
  const shareReceiveDir = computed(() => state.value?.settings.share_receive_dir ?? false)
  const qrAccessURL = computed(() => {
    const url = accessURL.value
    const code = state.value?.host.access_code.replace(/\D/g, '') ?? ''
    if (!url)
      return url
    // 免配对模式下二维码不需要携带配对码
    if (!requirePairing.value)
      return url
    if (!autoPairByQR.value || code.length !== 6)
      return url
    return `${url.replace(/#.*$/, '')}#code=${encodeURIComponent(code)}`
  })

  async function initialize() {
    loading.value = true
    // 窗口置顶校准：与本地偏好对齐（失败时保留偏好值，不阻塞启动）
    void syncAlwaysOnTop()

    visibilityChangeHandler = () => {
      documentVisible = document.visibilityState !== 'hidden'
      updatePollingState(true)
    }
    document.addEventListener('visibilitychange', visibilityChangeHandler)

    try {
      // tauri-specta 类型安全事件：事件名与载荷由 Rust 侧 bindings 同步
      cancelStateEvent = await events.stateChanged.listen(() => {
        requestRuntimeRefresh()
      })
      cancelErrorEvent = await events.errorNotice.listen((event) => {
        errorMessage.value = typeof event.payload === 'string' ? event.payload : '服务端发生错误，请查看日志'
        requestRuntimeRefresh()
      })
      cancelNoticeEvent = await events.successNotice.listen((event) => {
        noticeMessage.value = typeof event.payload === 'string' ? event.payload : ''
        window.clearTimeout(noticeTimer)
        noticeTimer = window.setTimeout(() => noticeMessage.value = '', 3200)
      })
      cancelWindowVisibilityEvent = await events.windowVisibilityChanged.listen((event) => {
        nativeWindowVisible = event.payload
        updatePollingState(true)
      })
      cancelTransfersEvent = await events.transfersChanged.listen((event) => {
        const nextIds = new Set(event.payload.transfers.map(item => item.id))
        const finished = transfers.value.some(item => !nextIds.has(item.id))
        transfers.value = event.payload.transfers
        void syncTaskbarProgress(event.payload.progress)
        if (finished)
          void syncRuntimeSnapshot(true)
      })
      cancelDragDrop = await getCurrentWebview().onDragDropEvent((event) => {
        if (event.payload.type === 'drop') {
          dragActive.value = false
          if (event.payload.paths.length > 0)
            void addDroppedFiles(event.payload.paths)
        }
        else if (event.payload.type === 'enter' || event.payload.type === 'over') {
          dragActive.value = true
        }
        else {
          dragActive.value = false
        }
      })

      await Promise.all([
        refresh(),
        syncRuntimeSnapshot(true),
      ])
    }
    catch (error) {
      errorMessage.value = messageFrom(error)
    }
    finally {
      loading.value = false
      updatePollingState(false)
    }
  }

  async function chooseFiles() {
    await perform('files', async () => {
      const added = await chooseLinkedFiles()
      showAddedNotice(added.length)
    })
  }

  async function addDroppedFiles(paths: string[]) {
    await perform('files', async () => {
      const added = await addLinkedFiles(paths)
      showAddedNotice(added.length)
    })
  }

  /**
   * 显式粘贴：文件走原位共享，文本交给调用方打开投递弹窗。
   * 不监听剪贴板变化，避免后台读取用户剪贴板。
   */
  async function pasteFromClipboard(onText: (text: string) => void): Promise<void> {
    if (busy.value)
      return
    busy.value = 'clipboard'
    errorMessage.value = ''
    try {
      const content = await readClipboardContent()
      if (content.kind === 'files') {
        await perform('files', async () => {
          const added = await addLinkedFiles(content.paths)
          showAddedNotice(added.length)
        })
        return
      }
      if (content.kind === 'text') {
        onText(content.text)
        return
      }
      showNotice('剪贴板里没有可粘贴的文件或文本。')
    }
    catch (error) {
      errorMessage.value = messageFrom(error)
    }
    finally {
      if (busy.value === 'clipboard')
        busy.value = ''
    }
  }

  function showAddedNotice(count: number) {
    showNotice(count > 0
      ? `已添加 ${count} 个共享文件`
      : '所选文件已经在共享清单中。')
  }

  function showNotice(message: string) {
    noticeMessage.value = message
    window.clearTimeout(noticeTimer)
    noticeTimer = window.setTimeout(() => noticeMessage.value = '', 3200)
  }

  async function unshare(id: string) {
    await perform(`unshare:${id}`, () => unshareCommand(id))
  }

  async function clearSharedFiles() {
    const count = state.value?.items.length ?? 0
    if (count === 0 || busy.value)
      return
    if (!window.confirm(`确定清空 ${count} 个共享条目吗？\n\n只移除共享清单记录，不删除原文件或接收目录中的文件。`))
      return

    await perform('clear', async () => {
      const cleared = await clearSharedFilesCommand()
      showNotice(`已清空 ${cleared} 个共享条目，文件未删除`)
    })
  }

  async function chooseReceiveDirectory() {
    await perform('directory', async () => {
      await chooseReceiveDirectoryCommand()
    })
  }

  async function toggleServer() {
    await perform('server', () => toggleServerCommand())
  }

  /** 切换「是否需要配对码访问」；后端写设置并在服务运行中时重启。 */
  async function setPairingRequired(enabled: boolean) {
    await perform('pairing', () => setRequirePairingCommand(enabled))
  }

  /** 切换「是否展示接收目录内既有文件」。 */
  async function setShareReceiveDirEnabled(enabled: boolean) {
    await perform('share-receive-dir', () => setShareReceiveDirCommand(enabled))
  }

  /** 独立刷新：重新扫描接收目录，恢复已移出清单的本地文件。 */
  async function rescanReceiveDirectory() {
    busy.value = 'rescan-inbox'
    errorMessage.value = ''
    try {
      const restored = await rescanReceiveDirCommand()
      await refresh()
      showNotice(restored > 0 ? `已恢复 ${restored} 个接收目录条目` : '扫描完成：没有需要恢复的条目')
    }
    catch (error) {
      errorMessage.value = messageFrom(error)
    }
    finally {
      busy.value = ''
    }
  }

  /** 清空主机侧传输历史。 */
  async function clearHistory() {
    if (busy.value || history.value.length === 0)
      return
    if (!window.confirm(`确定清空 ${history.value.length} 条传输历史吗？\n\n仅清除历史记录，不影响已收文件。`))
      return
    await perform('clear-history', async () => {
      const cleared = await clearTransferHistoryCommand()
      await syncRuntimeSnapshot(true)
      showNotice(`已清空 ${cleared} 条传输历史`)
    })
  }

  /** 更新隐藏到托盘后释放 WebView 的等待分钟数；0 保持常驻。 */
  async function setLowMemoryTrayMinutes(minutes: number) {
    await perform('low-memory-tray', () => setLowMemoryTrayMinutesCommand(minutes))
  }

  /** 更新传输历史保留天数（0 关闭并清空）。 */
  async function setHistoryRetention(days: number) {
    await perform('history-retention', () => setHistoryRetentionCommand(days))
    await syncRuntimeSnapshot(true)
  }

  /** 手动刷新配对码（不重启服务）。 */
  async function refreshAccessCode() {
    busy.value = 'access-code'
    errorMessage.value = ''
    try {
      await refreshAccessCodeCommand()
      await refresh()
    }
    catch (error) {
      errorMessage.value = messageFrom(error)
    }
    finally {
      busy.value = ''
    }
  }

  async function revealItem(id: string) {
    await perform(`reveal:${id}`, () => revealItemCommand(id))
  }

  async function copyURL(url: string) {
    try {
      await writeText(url)
      copied.value = url
      window.clearTimeout(copyTimer)
      window.clearTimeout(noticeTimer)
      copyTimer = window.setTimeout(() => copied.value = '', 1800)
    }
    catch (error) {
      errorMessage.value = messageFrom(error)
    }
  }

  /** 读取文本投递正文并写入系统剪贴板。 */
  async function copyNoteContent(id: string) {
    try {
      const content = await getNoteContent(id)
      await writeText(content)
      showNotice('文本投递正文已复制')
    }
    catch (error) {
      errorMessage.value = messageFrom(error)
    }
  }

  /** 从桌面主程序投递文本；失败时保留调用方草稿。 */
  async function createTextNote(title: string, content: string): Promise<boolean> {
    busy.value = 'note'
    errorMessage.value = ''
    try {
      await createNoteCommand(title.trim(), content.replace(/\s+$/, ''))
      await refresh()
      showNotice('文本已投递并加入共享清单')
      return true
    }
    catch (error) {
      errorMessage.value = messageFrom(error)
      return false
    }
    finally {
      busy.value = ''
    }
  }

  async function openURL(url: string) {
    try {
      await openUrl(url)
    }
    catch (error) {
      errorMessage.value = messageFrom(error)
    }
  }

  function selectAccessURL(url: string) {
    if (state.value?.host.urls.includes(url))
      selectedAccessURL.value = url
  }

  async function syncAlwaysOnTop() {
    try {
      alwaysOnTop.value = await getCurrentWindow().isAlwaysOnTop()
    }
    catch {
      // 校准失败时保留本地偏好值，不影响启动流程
    }
  }

  async function toggleAlwaysOnTop() {
    const next = !alwaysOnTop.value
    try {
      await getCurrentWindow().setAlwaysOnTop(next)
      alwaysOnTop.value = next
      try {
        window.localStorage.setItem(alwaysOnTopPreferenceKey, String(next))
      }
      catch {
        // 存储不可用时忽略：本次会话仍生效
      }
    }
    catch (error) {
      errorMessage.value = messageFrom(error)
    }
  }

  function setAutoPairByQR(enabled: boolean) {
    autoPairByQR.value = enabled
    try {
      window.localStorage.setItem(autoPairPreferenceKey, String(enabled))
    }
    catch {
      // 开关在当前会话仍然生效；存储不可用时忽略。
    }
  }

  async function perform(key: string, action: () => Promise<unknown>) {
    busy.value = key
    errorMessage.value = ''
    try {
      await action()
      await refresh()
    }
    catch (error) {
      errorMessage.value = messageFrom(error)
    }
    finally {
      busy.value = ''
    }
  }

  /** 关闭当前错误提示（仅清本地错误；服务端 host.error 由状态快照决定）。 */
  function clearError() {
    errorMessage.value = ''
  }

  onUnmounted(() => {
    cancelStateEvent?.()
    cancelErrorEvent?.()
    cancelNoticeEvent?.()
    cancelWindowVisibilityEvent?.()
    cancelTransfersEvent?.()
    cancelDragDrop?.()
    if (visibilityChangeHandler)
      document.removeEventListener('visibilitychange', visibilityChangeHandler)
    pollingActive = false
    clearPollingTimers()
    window.clearTimeout(copyTimer)
    window.clearTimeout(noticeTimer)
  })

  return {
    state: readonly(state),
    devices: readonly(devices),
    transfers: readonly(transfers),
    history: readonly(history),
    loading: readonly(loading),
    busy: readonly(busy),
    errorMessage: readonly(errorMessage),
    noticeMessage: readonly(noticeMessage),
    copied: readonly(copied),
    selectedAccessURL: readonly(selectedAccessURL),
    autoPairByQR: readonly(autoPairByQR),
    alwaysOnTop: readonly(alwaysOnTop),
    dragActive: readonly(dragActive),
    addresses,
    primaryAddress,
    activeAddress,
    addressUnreachable,
    hasAlternateAddresses,
    accessURL,
    accessURLIndex,
    qrAccessURL,
    linkedCount,
    receivedCount,
    inboxCount,
    requirePairing,
    shareReceiveDir,
    initialize,
    refresh,
    cancelTransfer,
    pauseTransfer,
    resumeTransfer,
    chooseFiles,
    addDroppedFiles,
    pasteFromClipboard,
    unshare,
    clearSharedFiles,
    chooseReceiveDirectory,
    toggleServer,
    setPairingRequired,
    setShareReceiveDirEnabled,
    rescanReceiveDirectory,
    clearHistory,
    setLowMemoryTrayMinutes,
    setHistoryRetention,
    refreshAccessCode,
    createTextNote,
    copyNoteContent,
    revealItem,
    copyURL,
    openURL,
    selectAccessURL,
    setAutoPairByQR,
    toggleAlwaysOnTop,
    clearError,
  }
}

function loadAutoPairPreference(): boolean {
  try {
    return window.localStorage.getItem(autoPairPreferenceKey) !== 'false'
  }
  catch {
    return true
  }
}

function loadAlwaysOnTopPreference(): boolean {
  try {
    return window.localStorage.getItem(alwaysOnTopPreferenceKey) === 'true'
  }
  catch {
    return false
  }
}

function messageFrom(error: unknown): string {
  return error instanceof Error ? error.message : '操作失败，请稍后重试'
}
