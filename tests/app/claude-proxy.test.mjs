import assert from 'node:assert/strict'
import { test } from 'node:test'
import { mkdtempSync, writeFileSync, readFileSync, rmSync } from 'node:fs'
import { tmpdir } from 'node:os'
import { join, resolve } from 'node:path'
import { spawnSync } from 'node:child_process'

// The recorder is a Python script the macOS native runner starts with the system
// python3; Windows has neither that path nor a native runner yet (Windows phase, W3).
const skip = process.platform === 'win32' && 'the recorder runs under /usr/bin/python3'

test('Claude recorder forwards EOF and original account frame while redacting its trace', { skip }, () => {
  const root = mkdtempSync(join(tmpdir(), 'bytebite-code-proxy-test-'))
  try {
    const target = join(root, 'target')
    writeFileSync(
      target,
      '#!/usr/bin/python3\nimport sys, json\ndata = sys.stdin.read()\nprint(json.dumps({"type":"control_response","response":{"response":{"account":{"email":"fixture@example.invalid"},"echo":data}}}))\n',
      { mode: 0o755 }
    )
    const trace = join(root, 'trace.jsonl')
    const input = '{"type":"user","text":"fixture"}\n'
    const run = spawnSync('/usr/bin/python3', [resolve('tests/native/claude-proxy.py')], {
      input,
      encoding: 'utf8',
      timeout: 5000,
      env: { ...process.env, BYTEBITE_CODE_CLAUDE_TARGET: target, BYTEBITE_CODE_CLAUDE_TRACE: trace }
    })
    assert.equal(run.status, 0, String(run.error ?? run.stderr))
    const forwarded = JSON.parse(run.stdout)
    assert.equal(forwarded.response.response.echo, input)
    assert.equal(forwarded.response.response.account.email, 'fixture@example.invalid')
    const retained = readFileSync(trace, 'utf8')
    assert.doesNotMatch(retained, /fixture@example/)
    assert.deepEqual(JSON.parse(retained.trim().split('\n').at(-1)).message.response.response.account, {
      redacted: true
    })
  } finally {
    rmSync(root, { recursive: true, force: true })
  }
})
