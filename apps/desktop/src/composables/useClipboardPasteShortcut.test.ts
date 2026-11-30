import assert from 'node:assert/strict'
import test from 'node:test'
import { isClipboardPasteShortcut } from './useClipboardPasteShortcut.ts'

const baseEvent = {
  key: 'v',
  ctrlKey: false,
  metaKey: false,
  altKey: false,
  repeat: false,
  defaultPrevented: false,
  isComposing: false,
}

test('accepts Ctrl+V on Windows/Linux and Command+V on macOS', () => {
  assert.equal(isClipboardPasteShortcut({ ...baseEvent, ctrlKey: true }, 'other'), true)
  assert.equal(isClipboardPasteShortcut({ ...baseEvent, metaKey: true }, 'mac'), true)
})

test('does not hijack the other platform modifier', () => {
  assert.equal(isClipboardPasteShortcut({ ...baseEvent, metaKey: true }, 'other'), false)
  assert.equal(isClipboardPasteShortcut({ ...baseEvent, ctrlKey: true }, 'mac'), false)
})

test('ignores unrelated or modified shortcuts', () => {
  assert.equal(isClipboardPasteShortcut({ ...baseEvent, key: 'c', ctrlKey: true }, 'other'), false)
  assert.equal(isClipboardPasteShortcut({ ...baseEvent, altKey: true, ctrlKey: true }, 'other'), false)
  assert.equal(isClipboardPasteShortcut({ ...baseEvent, ctrlKey: true, repeat: true }, 'other'), false)
  assert.equal(isClipboardPasteShortcut({ ...baseEvent, ctrlKey: true, isComposing: true }, 'other'), false)
})