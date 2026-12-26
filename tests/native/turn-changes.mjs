import assert from 'node:assert/strict'
import { readFile, writeFile } from 'node:fs/promises'
import { join } from 'node:path'
import { commitWorkspaceBaseline } from './workspace-changes.mjs'

export async function turnChanges(app, capture) {
  const { browser, workspace } = app
  const original = '-- count\nkeep\nfiller 3\nfiller 4\nfiller 5\nfiller 6\nfiller 7\nold last\n'
  await writeFile(join(workspace, 'updated.txt'), original)
  await writeFile(join(workspace, 'deleted.txt'), '+++ old content\n')
  commitWorkspaceBaseline(workspace)
  await app.setup()
  await app.send('Create, edit and delete the disposable workspace files')
  await app.approval()
  // The file exists before the Turn ends, so its measurement names it.
  await writeFile(join(workspace, 'summary.csv'), 'Quarter,Total\nQ1,42\n')
  await app.choose('Allow once')
  await app.gate('resolution')
  await app.terminal('completed', { expand: false })

  assert.equal(await readFile(join(workspace, 'approved.txt'), 'utf8'), 'approved\n')
  assert.notEqual(await readFile(join(workspace, 'updated.txt'), 'utf8'), original)
  await assert.rejects(readFile(join(workspace, 'deleted.txt')), { code: 'ENOENT' })
  const line = browser.$('[data-slot="turn-changes-line"]')
  await line.waitForDisplayed()
  const summary = await line.getText()
  assert.match(summary, /Edited 3 files/)
  assert.match(summary, /\+3\b/)
  assert.match(summary, /−3\b/)
  assert.equal(
    await browser.execute(() => {
      const line = document.querySelector('[data-slot="turn-changes-line"]')
      const reply = line?.closest('[data-slot="session-turn"]')?.querySelector('[data-slot="assistant-message"]')
      return !!reply && reply.getBoundingClientRect().bottom <= line.getBoundingClientRect().top
    }),
    true,
    'change summary is below the final reply'
  )
  await capture('turn-changes-line')

  const card = browser.$('[data-slot="turn-files"] button')
  assert.match(await card.getText(), /summary\.csv\s*Table · \d+ B/)
  await card.click()
  await browser.waitUntil(async () => (await browser.$('body').getText()).includes('Quarter'), {
    timeoutMsg: 'the card opens the table in the side panel'
  })
  await capture('turn-files-opened')

  await line.click()
  const changes = browser.$('[data-slot="changes-panel"]')
  await changes.waitForDisplayed()
  for (const path of ['approved.txt', 'updated.txt', 'deleted.txt']) {
    await changes.$(`[data-change-path="${path}"]`).waitForDisplayed()
  }
  await capture('turn-changes-opened')
  await app.expandWork()
  // A long subject folds in the saved receipt.
  await browser.$('[data-slot="request-receipt"]').$('button=Show full details').click()
  assert.ok(
    await browser.execute(() => {
      const receipt = document.querySelector('[data-slot="request-receipt"]')
      const detail = [...(receipt?.children ?? [])].find((child) => child.textContent.includes('deleted.txt'))
      return !!detail && detail.clientHeight > 0 && detail.scrollHeight <= detail.clientHeight
    }),
    'the opened approval receipt displays the entire file list including deleted.txt'
  )
  app.result.assertions.push(
    'The approved Turn created, edited and deleted real files. Its folded reply shows three files, +3 and −3, and opens Changes with all three paths. The table it also made has its own card, which opens in the side panel.'
  )
}
