import assert from 'node:assert/strict'
import { link, mkdir, realpath, rm, writeFile } from 'node:fs/promises'
import { join } from 'node:path'
import { test } from 'node:test'
import { createPrivateRoot, privateDirectory, privateFile } from '../remote/private-exchange.mjs'

test('only an owned, bounded, single-link driver message is read', async (t) => {
  const root = createPrivateRoot()
  t.after(async () => {
    assert.equal(await realpath(root), root)
    await rm(root, { recursive: true })
  })
  await privateDirectory(root)
  const driver = join(root, 'driver')
  await mkdir(driver, { mode: 0o700 })
  await privateDirectory(driver)
  const file = join(driver, 'message')
  await writeFile(file, '{"ok":true}', { mode: 0o600 })
  assert.deepEqual(await privateFile(file), { ok: true })
  await link(file, join(driver, 'linked'))
  await assert.rejects(privateFile(file))
  const large = join(driver, 'large')
  await writeFile(large, ' '.repeat(65536) + '{}', { mode: 0o600 })
  await assert.rejects(privateFile(large))
})
