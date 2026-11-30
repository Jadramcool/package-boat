/** 将剪贴板文本追加到现有草稿，保留正文原始内容。 */
export function appendClipboardText(current: string, pasted: string): string {
  if (!pasted)
    return current
  const base = current.replace(/\n+$/, '')
  return base ? `${base}\n${pasted}` : pasted
}