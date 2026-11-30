import { onMounted, onUnmounted } from 'vue'

interface ClipboardPasteShortcutOptions {
  canPaste: () => boolean
  paste: () => void
}

/**
 * 拦截桌面窗口内的 Ctrl/⌘+V。
 *
 * 输入框、文本域和 contenteditable 保持系统原生粘贴，不抢用户输入。
 */
export function useClipboardPasteShortcut(options: ClipboardPasteShortcutOptions): void {
  function handleKeydown(event: KeyboardEvent): void {
    if (!isClipboardPasteShortcut(event) || isEditableTarget(event.target))
      return
    if (!options.canPaste())
      return
    event.preventDefault()
    options.paste()
  }

  onMounted(() => window.addEventListener('keydown', handleKeydown))
  onUnmounted(() => window.removeEventListener('keydown', handleKeydown))
}

export function isClipboardPasteShortcut(
  event: Pick<KeyboardEvent, 'key' | 'ctrlKey' | 'metaKey' | 'altKey' | 'repeat' | 'defaultPrevented' | 'isComposing'>,
  platform: 'mac' | 'other' = currentClipboardPlatform(),
): boolean {
  const modifier = platform === 'mac' ? event.metaKey : event.ctrlKey
  return modifier
    && !event.altKey
    && !event.repeat
    && !event.defaultPrevented
    && !event.isComposing
    && event.key.toLowerCase() === 'v'
}

function isEditableTarget(target: EventTarget | null): boolean {
  if (!(target instanceof HTMLElement))
    return false
  if (target.isContentEditable)
    return true
  return Boolean(target.closest('input, textarea, select, [contenteditable]:not([contenteditable="false"]), [role="textbox"]'))
}
function currentClipboardPlatform(): 'mac' | 'other' {
  const platform = navigator.platform || navigator.userAgent
  return /Mac|iPhone|iPad|iPod/.test(platform) ? 'mac' : 'other'
}