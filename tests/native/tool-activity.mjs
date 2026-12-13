import assert from 'node:assert/strict'
import { until, waitForHistoryContent } from './codex-app.mjs'
import { inspect } from './durable-history.mjs'

const run = '[data-slot="tool-run"]'

async function openToolDetails(app) {
  await app.expandWork()
  for (const toggle of await app.browser.$$(`${run} [data-slot="tool-line"] button[aria-expanded="false"]`))
    await toggle.click()
  await waitForHistoryContent(app.browser)
}

/** UI, Tauri and store stay real. The scripted peer emits only provider protocol frames. */
export async function externalToolActivity(app, shot) {
  const { browser } = app
  await app.setup()
  await app.send('Look up documentation with tools.')
  await until(
    async () => (await browser.$$(`${run} [data-work-status="running"]`)).length === 3,
    'three running tool calls'
  )
  await openToolDetails(app)
  const active = await browser.$(run).getText()
  for (const input of [
    'docs.lookup',
    '{"section":"History"}',
    'docs.read_page',
    '{"path":"/missing"}',
    'release notes'
  ])
    assert.ok(active.includes(input), `running tool shows ${input}`)
  assert.equal(await browser.$$(`${run} [data-slot="tool-line"][aria-busy="true"]`).length, 3)
  await shot(app, 'external-tools-running')
  await app.gate('finish-external-tools')
  await app.terminal('completed', { expand: false })
  await openToolDetails(app)
  const finished = await browser.$(run).getText()
  for (const result of ['History reference found', 'Page not found', 'https://example.invalid/manual'])
    assert.ok(finished.includes(result), `settled tool shows ${result}`)
  assert.doesNotMatch(finished, /protocol metadata|Codex activity:/)
  assert.equal(await browser.$$(`${run} [data-work-status="succeeded"]`).length, 2)
  assert.equal(await browser.$$(`${run} [data-work-status="failed"]`).length, 1)
  const saved = inspect(app).history.sessions[0].items.filter((item) => item.work)
  assert.deepEqual(
    saved.map(({ kind, work }) => [kind, work.status]),
    [
      ['mcpToolCall', 'succeeded'],
      ['mcpToolCall', 'failed'],
      ['webSearch', 'succeeded']
    ]
  )
  await shot(app, 'external-tools-settled')
  app.result.assertions.push(
    'MCP and web search inputs are visible during work, and provider results and the explicit MCP failure are saved and shown after completion'
  )
}
