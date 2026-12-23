import assert from 'node:assert/strict'
import { spawn } from 'node:child_process'
import { once } from 'node:events'
import { chmod, readFile, mkdir, mkdtemp, rm, writeFile } from 'node:fs/promises'
import { tmpdir } from 'node:os'
import { join } from 'node:path'
import { until } from './codex-app.mjs'

// Windows chmod toggles the read-only bit. Hold a non-sharing handle to
// make the transcript genuinely unreadable until the fixture is released.
async function denyRead(file) {
  if (process.platform !== 'win32') {
    await chmod(file, 0o000)
    return () => chmod(file, 0o600)
  }
  const lock = spawn(
    'powershell.exe',
    [
      '-NoProfile',
      '-NonInteractive',
      '-Command',
      "$ErrorActionPreference='Stop'; $file=[IO.File]::Open($env:LOCK_FIXTURE,'Open','Read','None'); " +
        "try { [Console]::WriteLine('locked'); [Console]::ReadLine() | Out-Null } finally { $file.Dispose() }"
    ],
    { windowsHide: true, env: { ...process.env, LOCK_FIXTURE: file }, stdio: ['pipe', 'pipe', 'inherit'] }
  )
  const ended = once(lock, 'exit')
  const release = async () => {
    lock.stdin.end()
    await ended
  }
  try {
    const [ready] = await Promise.race([once(lock.stdout, 'data'), ended])
    assert.equal(String(ready).trim(), 'locked')
    await assert.rejects(readFile(file), { code: 'EBUSY' })
    return release
  } catch (error) {
    await release()
    throw error
  }
}

/**
 * A Codex home of known history, so the case never reads the machine's own (GEN-210 review): one
 * session an hour ago with a priced turn (gpt-6.2-sol: 30,000 uncached and 20,000 cached input,
 * 10,000 output, $0.162 at list price) and an unpriced one (1,100 tokens), beside a file that
 * cannot be read, which makes the source partial. Dashboard adds one priced Claude reply for a second chart series.
 */
export async function seedUsageHome(app, { includeClaude = false } = {}) {
  const root = await mkdtemp(join(tmpdir(), 'bytebite-code-usage-home-'))
  const at = new Date(Date.now() - 3_600_000).toISOString()
  const usage = (input, cached, output) => ({
    input_tokens: input,
    cached_input_tokens: cached,
    output_tokens: output,
    total_tokens: input + output
  })
  const tokenCount = (total, last) => ({
    timestamp: at,
    type: 'event_msg',
    payload: { type: 'token_count', info: { total_token_usage: total, last_token_usage: last } }
  })
  const lines = [
    { timestamp: at, type: 'session_meta', payload: { id: 'usage-page-session' } },
    { timestamp: at, type: 'turn_context', payload: { model: 'gpt-6.2-sol' } },
    tokenCount(usage(50_000, 20_000, 10_000), usage(50_000, 20_000, 10_000)),
    { timestamp: at, type: 'turn_context', payload: { model: 'gpt-bytebite-code-unpriced' } },
    tokenCount(usage(51_000, 20_000, 10_100), usage(1_000, 0, 100))
  ]
  const day = join(root, 'codex', 'sessions', '2026', '11', '22')
  await mkdir(day, { recursive: true })
  await writeFile(join(day, 'rollout-usage-page.jsonl'), lines.map((line) => JSON.stringify(line)).join('\n'))
  const locked = join(day, 'rollout-locked.jsonl')
  await writeFile(locked, '')
  await mkdir(join(root, 'claude'), { recursive: true })
  if (includeClaude) {
    const project = join(root, 'claude', 'projects', '-work')
    await mkdir(project, { recursive: true })
    const record = {
      type: 'assistant',
      sessionId: 'claude-dashboard',
      requestId: 'req',
      timestamp: at,
      message: { id: 'msg', model: 'claude-sonnet-4-5', usage: { input_tokens: 30000, output_tokens: 10000 } }
    }
    await writeFile(join(project, 'session.jsonl'), JSON.stringify(record))
  }
  const release = await denyRead(locked)
  app.environment = { ...app.environment, CODEX_HOME: join(root, 'codex'), CLAUDE_CONFIG_DIR: join(root, 'claude') }
  return async () => {
    await release()
    await rm(root, { recursive: true, force: true })
  }
}

/**
 * Settings → Usage over the engine's real reads of a seeded home (GEN-210): the scripted Codex
 * reports its plan limits (Session 58% left) and `seedUsageHome` its history, so the figures are
 * known exactly.
 */
export async function usagePage(app, { shot }) {
  const { browser } = app
  await browser.execute(() => {
    const target = window.__TAURI_INTERNALS__.convertFileSrc('read_usage_history', 'ipc')
    const fetch = window.fetch
    window.__usageHistoryReads = 0
    window.fetch = function (...args) {
      if (String(args[0]) === target) window.__usageHistoryReads++
      return fetch.apply(this, args)
    }
  })
  await browser.$('button[aria-label="Settings"]').click()
  await browser.$('aside[aria-label="Settings pages"]').$('button=Usage').click()
  await browser.$('h1=Usage').waitForDisplayed()
  const tabs = browser.$('[aria-label="Usage view"]')
  await tabs.waitForDisplayed()
  assert.deepEqual(
    await browser.execute(() =>
      [...document.querySelectorAll('[aria-label="Usage view"] button')].map((button) => button.textContent)
    ),
    ['Cost', 'Tokens', 'Limits']
  )

  // Limits opens first, as in T3 Code: the same cards as the status bar's popover.
  const codex = browser.$('[data-slot="usage-page"] section[aria-label="Codex"]')
  await until(async () => (await codex.isExisting()) && /58%/.test(await codex.getText()), 'Codex limits shown', 30000)
  app.result.usageLimitsText = await browser.execute(
    () => document.querySelector('[data-slot="usage-page"] section[aria-label="Codex"]')?.textContent ?? ''
  )
  assert.match(app.result.usageLimitsText, /Session58%left/, `the session card: ${app.result.usageLimitsText}`)
  await shot(app, 'usage-page-limits')

  assert.equal(await browser.execute(() => window.__usageHistoryReads), 0, 'Limits does not scan transcripts')
  await tabs.$('button=Cost').click()
  const settled = () =>
    browser.execute(() => {
      const page = document.querySelector('[data-slot="usage-page"]')
      const text = page?.textContent ?? ''
      if (text.includes('Reading usage')) return undefined
      return {
        total: page?.querySelector('[data-slot="usage-total"]')?.textContent ?? null,
        failed: text.includes('Usage history could not be read'),
        empty: text.includes('No provider session history in this period.'),
        sources: [...(page?.querySelectorAll('[data-source-state]') ?? [])].map((item) =>
          item.getAttribute('data-source-state')
        ),
        period: document.querySelector('[aria-label="Usage period"] [data-state="on"]')?.textContent ?? null
      }
    })
  await until(async () => Boolean(await settled()), 'the history read finished', 60000)
  const cost = await settled()
  app.result.usageHistory = cost
  assert.equal(await browser.execute(() => window.__usageHistoryReads), 1, 'Cost reads history when first displayed')
  assert.equal(cost.failed, false, 'the history read did not fail')
  assert.equal(cost.period, '30 days')
  assert.equal(cost.total, '$0.16', 'the priced turn at list price; the unpriced one adds nothing')
  assert.ok(cost.sources.includes('partial'), `the unreadable file makes Codex partial: ${cost.sources}`)
  const page = () => browser.execute(() => document.querySelector('[data-slot="usage-page"]')?.textContent ?? '')
  const costText = await page()
  assert.match(costText, /1 session/, 'one session')
  assert.match(costText, /1 file could not be read/, 'the partial source is named')
  assert.match(costText, /gpt-6\.2-sol/, 'the priced model is in the breakdown')
  assert.match(costText, /gpt-bytebite-code-unpriced.*Unpriced/, 'the unpriced model says so')
  // Under a dollar the segments' grow factors once summed below 1 and left the bar part-filled.
  const bar = await browser.execute(() => {
    const element = document.querySelector('[data-slot="usage-page"] [role="img"][aria-label^="Cost by type"]')
    if (!element) return null
    const box = element.getBoundingClientRect()
    const last = element.lastElementChild?.getBoundingClientRect()
    return { left: box.left, right: box.right, filledTo: last?.right ?? box.left }
  })
  assert.ok(bar && bar.right - bar.filledTo < 1, `the cost-by-type bar fills its width: ${JSON.stringify(bar)}`)
  await shot(app, 'usage-page-cost')

  await browser.$('[aria-label="Usage period"]').$('button=7 days').click()
  await until(async () => (await settled())?.period === '7 days', 'the 7-day period was read')
  await tabs.$('button=Tokens').click()
  await until(async () => /^\d/.test((await settled())?.total ?? ''), 'the token total shown')
  app.result.usageTokens = (await settled()).total
  assert.equal(app.result.usageTokens, '61.1K', 'priced and unpriced turns, input and output')
  await browser.$('button[aria-label="Refresh usage"]').click()
  await until(async () => Boolean(await settled()), 'Refresh read again', 60000)
  await shot(app, 'usage-page-tokens')
  await browser.$('button[aria-label="Close settings"]').click()
  app.result.assertions.push(
    'Settings → Usage shows Cost, Tokens and Limits over a seeded Codex home; Limits holds the Codex card (Session 58% left); Cost reads $0.16 for 1 session with gpt-6.2-sol priced, gpt-bytebite-code-unpriced Unpriced and the partial source named; Tokens reads 61.1K at 7 days; Refresh reads again.'
  )
}
