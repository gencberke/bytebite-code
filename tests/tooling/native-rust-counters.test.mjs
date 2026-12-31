import assert from 'node:assert/strict'
import { execFileSync, spawn } from 'node:child_process'
import { once } from 'node:events'
import { copyFile, mkdir, mkdtemp, realpath, rm } from 'node:fs/promises'
import { tmpdir } from 'node:os'
import { join } from 'node:path'
import { test } from 'node:test'
import { compileCounters } from '../native-rust/measurement-counters.mjs'

test(
  'macOS footprint includes a host with exactly one direct helper',
  {
    skip: process.platform !== 'darwin',
    timeout: 30000
  },
  async (t) => {
    const scratch = await mkdtemp(join(tmpdir(), 'native-counter-'))
    t.after(() => rm(scratch, { recursive: true, force: true }))
    const sample = await compileCounters(scratch)
    await sample.prepareHold()
    // The sampler is a sibling of this disposable host, never a counted child.
    const binary = await realpath(process.execPath)
    const host = spawn(
      binary,
      [
        '-e',
        `
    const child = require('node:child_process').spawn('/bin/cat')
    child.once('spawn', () => process.stdout.write(String(child.pid)))
    process.stdin.on('end', () => child.stdin.end())
    process.stdin.resume()
  `
      ],
      { stdio: ['pipe', 'pipe', 'inherit'] }
    )
    const exit = once(host, 'close')
    t.after(async () => {
      host.stdin.end()
      await exit
    })
    const [pid] = await once(host.stdout, 'data')
    const { rows } = await sample(host.pid, binary)
    assert.ok(rows.some((r) => r.pid === host.pid && r.role === 'host'))
    const helper = rows.find((r) => r.pid === Number(pid))
    assert.equal(helper?.role, 'helper')
    assert.ok(helper.startUs > 0 && helper.footprintBytes > 0)
    assert.equal(helper.name, 'cat')
    const row = rows.find((r) => r.pid === host.pid)
    assert.ok(row.instructions > 0 && row.cycles > 0 && row.logicalWriteBytes >= 0)
  }
)

test(
  'a detached peer belongs only to its matching private stage',
  {
    skip: process.platform !== 'darwin',
    timeout: 30000
  },
  async (t) => {
    const scratch = await realpath(await mkdtemp(join(tmpdir(), 'native-detached-')))
    t.after(() => rm(scratch, { recursive: true, force: true }))
    const sample = await compileCounters(scratch)
    await mkdir(join(scratch, 'other'))
    // macOS kills a copied system binary, so build one that waits for its input.
    const waiting = join(scratch, 'waiting')
    execFileSync('/usr/bin/xcrun', ['clang', '-x', 'c', '-', '-o', waiting], {
      input: '#include <stdio.h>\nint main(void) { while (getchar() != EOF); }\n'
    })
    async function disposable(name) {
      const binary = join(scratch, name)
      await copyFile(waiting, binary)
      const child = spawn(binary, [], { stdio: ['pipe', 'ignore', 'inherit'] })
      const exit = once(child, 'close')
      t.after(async () => {
        child.stdin.end()
        await exit
      })
      await once(child, 'spawn')
      return { pid: child.pid, binary }
    }
    const host = await disposable('bytebite-code-native')
    const peer = await disposable('bytebite-code-scripted-codex')
    const other = await disposable('other/bytebite-code-scripted-codex')
    const { rows } = await sample(host.pid, host.binary)
    assert.ok(rows.some((r) => r.pid === peer.pid && r.role === 'provider'))
    assert.equal(
      rows.some((r) => r.pid === other.pid),
      false
    )
  }
)
