import assert from 'node:assert/strict'
import test from 'node:test'
import { appendClipboardText } from './clipboardText.ts'

test('uses pasted text when the draft is empty', () => {
  assert.equal(appendClipboardText('', 'hello'), 'hello')
})

test('appends pasted text after existing content with one newline', () => {
  assert.equal(appendClipboardText('first\n\n', 'second'), 'first\nsecond')
})

test('preserves an empty clipboard without changing the draft', () => {
  assert.equal(appendClipboardText('draft', ''), 'draft')
})