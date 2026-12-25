import assert from 'node:assert/strict'
import test from 'node:test'
import { readableJson, terminalText } from '../src/components/session-timeline/readable-output'

test('output reads as a terminal leaves it', () => {
  assert.equal(terminalText('\u001b[1m\u001b[32mPASS\u001b[0m tests\n'), 'PASS tests\n')
  assert.equal(terminalText('10%\r50%\r100%\ndone'), '100%\ndone')
  assert.equal(terminalText('\u001b]0;title\u0007ready\u001b[3'), 'ready')
  assert.equal(terminalText('wait \u001b]0;half a title'), 'wait ')
  assert.equal(terminalText('\u001b]0;never closed\nerror: failed'), ']0;never closed\nerror: failed')
  assert.equal(terminalText('ab\b\bcd'), 'cd')
  assert.equal(terminalText('a\n\bb'), 'a\nb')
  assert.equal(terminalText('ok😀\b!'), 'ok!')
  assert.equal(terminalText('line1\rline2\rline3', { collapseCarriageReturns: false }), 'line1\rline2\rline3')
})

test('Windows line endings and plain text stay exactly as they came', () => {
  for (const text of ['a\r\nb\r\n', 'a\r\nb\r', 'plain\n\ttext', '']) assert.equal(terminalText(text), text)
})

test('compact JSON is laid out without changing a value', () => {
  const source = '{"id":12345678901234567890,"rows":[{"a":"x,{y}: \\"z\\""},[]],"empty":{},"ok":true}'
  const shown = readableJson(source)
  assert.ok(shown.startsWith('{\n  "id": 12345678901234567890,\n  "rows": [\n    {\n      "a": "x,{y}: \\"z\\""'))
  assert.deepEqual(JSON.parse(shown), JSON.parse(source))
  const deep = '['.repeat(20_000) + '1' + ']'.repeat(20_000)
  for (const text of [deep, '[not json]', '{"cut": ', 'text', '{\n"a": 1\n}']) assert.equal(readableJson(text), text)
})
