import assert from 'node:assert/strict'
import { mkdir, rm, writeFile } from 'node:fs/promises'
import { DatabaseSync } from 'node:sqlite'
import { dirname, join } from 'node:path'
import { executableName } from '../../scripts/toolchain.mjs'
import { chooseHarness, CodexApp, until } from './codex-app.mjs'
import { passiveStartup } from './durable-history.mjs'

export const usageProvidersComparison = {
  fixtures: ['mixedCost', 'mixedTokens', 'subagentTokens'].map((state) => ['usage/usage-page', state]),
  pairs: [
    ...['Cost', 'Tokens'].map((tab) => ({
      id: 'usage-providers-' + tab.toLowerCase(),
      design: ['usage_usage-page-mixed' + tab, 'usageSummary'],
      app: ['usage-providers-' + tab.toLowerCase(), 'usageSummary'],
      labels: ['Provisional fixture', 'Test app']
    })),
    {
      id: 'usage-providers-subagents',
      design: ['usage_usage-page-subagentTokens', 'usageSubagents'],
      app: ['usage-providers-subagents', 'usageSubagents'],
      labels: ['Provisional fixture', 'Test app']
    }
  ]
}

const states = ['beforeRefill', 'afterRefill']
export const usageComparison = {
  fixtures: states.map((state) => ['status-bar/status-bar', state]),
  pairs: states.map((state) => ({
    id: `usage-${state}`,
    design: [`status-bar_status-bar-${state}`, 'statusPopover'],
    app: [`usage-${state}`, 'statusPopover'],
    labels: ['Fixture', 'Test app']
  }))
}

/**
 * The status bar's Usage popover over the engine's real usage read (GEN-113). Only the Codex
 * executable is scripted: it reports a 5-hour window at 42% used and a weekly one at 7%.
 */
export async function usageLimits(app, { shot }) {
  const { browser } = app
  const icon = browser.$('[data-slot="status-bar"] button[aria-label="Usage"]')
  await icon.waitForDisplayed({ timeout: 30000 })
  const reads = async () =>
    (await app.records()).filter(
      (record) => record.direction === 'out' && record.message.method === 'account/rateLimits/read'
    ).length
  await passiveStartup(app, [])
  assert.equal(await reads(), 1)
  await icon.click()
  const codex = browser.$('section[aria-label="Codex"]')
  await until(async () => (await codex.isExisting()) && /58%/.test(await codex.getText()), 'Codex limits shown', 30000)
  const disclosure = codex.$('button[aria-expanded]')
  assert.equal(await disclosure.getAttribute('aria-expanded'), 'false')
  assert.match(await disclosure.getText(), /58% left/)
  const header = await disclosure.getText()
  await disclosure.click()
  const card = (label) => codex.$(`section[aria-label="${label}"]`).getProperty('textContent')
  app.result.usageText = { header, session: await card('Session'), weekly: await card('Weekly') }
  assert.match(header, /Plus/, `the plan is worded: ${header}`)
  assert.match(
    app.result.usageText.session,
    /^Session.*58% left/,
    `the session window shows what is left: ${app.result.usageText.session}`
  )
  assert.match(
    app.result.usageText.weekly,
    /^Weekly.*93% left/,
    `the weekly window shows what is left: ${app.result.usageText.weekly}`
  )
  assert.equal(await reads(), 1, 'opening shares the successful startup read')
  await shot(app, 'usage-limits', { keepFocus: true })
  const refresh = browser.$('button[aria-label="Refresh usage limits"]')
  await app.gate('usage-reset')
  await refresh.click()
  await until(async () => /^SessionRefills in.*1% left1m/.test(await card('Session')), 'nearly spent window')
  await rm(join(app.control, 'usage-reset'))
  assert.equal(await reads(), 2)
  assert.match(await icon.getAttribute('class'), /text-destructive/)
  await disclosure.click()
  assert.match(await disclosure.getText(), /1% left/)
  await shot(app, 'usage-beforeRefill', { keepFocus: true })
  const planVisible = await browser.execute(() => {
    const plan = document.querySelector('section[aria-label="Codex"] [data-slot="usage-plan"]')
    const rect = plan.getBoundingClientRect()
    return (
      plan.textContent === 'Plus' &&
      plan.contains(document.elementFromPoint(rect.right - 2, rect.top + rect.height / 2))
    )
  })
  assert.ok(planVisible, 'the Refresh tooltip must leave the plan name readable')
  await until(async () => /93% left/.test(await disclosure.getText()), 'Weekly becomes lowest after reset', 15000)
  await shot(app, 'usage-afterRefill', { keepFocus: true })
  await disclosure.click()
  assert.match(await card('Session'), /^Session.*100% left/)
  assert.doesNotMatch(await card('Session'), /Refills in/)
  assert.doesNotMatch(await icon.getAttribute('class'), /text-destructive/)
  assert.match(await card('Weekly'), /^WeeklyRefills in.*93% left/)
  assert.equal(await reads(), 2, 'the local reset must not contact the provider')
  await refresh.click()
  await until(async () => /^Session.*58% left/.test(await card('Session')), 'a new read replaces the reset estimate')
  assert.equal(await reads(), 3)
  app.result.assertions.push(
    'Opening reuses the startup read of Codex Plus. Refresh shows Session 1%, then the reset clears the warning and shows 100% without a read. Weekly stays at 93%. A fresh read restores Session 58%.'
  )
}

/** The app with the scripted Antigravity and OpenCode peers registered beside the scripted Codex peer. */
export class UsageProvidersApp extends CodexApp {
  constructor(service, binary, run, id) {
    super(service, binary, run, id, 'ordinary')
    this.environment = {
      OPENCODE_DATA_DIR: join(this.control, 'open-history'),
      ANTIGRAVITY_DATA_DIR: join(this.control, 'agy-history'),
      BYTEBITE_CODE_CLAUDE_EXECUTABLE: join(dirname(binary), executableName('bytebite-code-scripted-claude')),
      BYTEBITE_CODE_CLAUDE_SCENARIO: 'text',
      BYTEBITE_CODE_CLAUDE_CONTROL_DIR: this.control,
      BYTEBITE_CODE_ANTIGRAVITY_EXECUTABLE: join(dirname(binary), executableName('bytebite-code-scripted-antigravity')),
      BYTEBITE_CODE_ANTIGRAVITY_SCENARIO: 'text',
      BYTEBITE_CODE_ANTIGRAVITY_CONTROL_DIR: this.control,
      BYTEBITE_CODE_OPENCODE_EXECUTABLE: join(dirname(binary), executableName('bytebite-code-scripted-opencode')),
      BYTEBITE_CODE_OPENCODE_SCENARIO: 'text',
      BYTEBITE_CODE_OPENCODE_CONTROL_DIR: this.control
    }
  }
}

/**
 * Antigravity's quota groups and OpenCode's Go allowance in the Usage popover and on Settings →
 * Usage, over each adapter's real usage read (GEN-318). All four CLIs are scripted.
 * Antigravity reports Gemini at 60% of its five hours and 25% of its week with an untouched Claude
 * and GPT group, OpenCode 12%, 30% and 55% of its session, week and month.
 */
export async function usageProviders(app, { shot }) {
  const { browser } = app
  const icon = browser.$('[data-slot="status-bar"] button[aria-label="Usage"]')
  await icon.waitForDisplayed({ timeout: 30000 })
  await icon.click()
  const popover = browser.$('[role="dialog"][aria-label="Usage limits"]')
  const provider = (name) => popover.$(`section[aria-label="${name}"]`)
  const shown = async (name, pattern) =>
    until(
      async () => (await provider(name).isExisting()) && pattern.test(await provider(name).getText()),
      `${name} limits shown`,
      30000
    )
  await shown('Antigravity', /40% left/)
  await shown('OpenCode', /45% left/)
  const collapsed = async (name) => provider(name).$('button[aria-expanded]').getProperty('textContent')
  const observed = { antigravity: await collapsed('Antigravity'), openCode: await collapsed('OpenCode') }
  app.result.usageText = observed
  // Each provider leads with the limit closest to running out.
  assert.match(observed.antigravity, /Antigravity40% left.*Session · Gemini.*Refills in/, observed.antigravity)
  assert.match(observed.openCode, /OpenCodeGo45% left.*Monthly.*Refills in/, observed.openCode)
  await shot(app, 'usage-providers', { keepFocus: true })

  const expand = async (name) => {
    await provider(name).$('button[aria-expanded]').click()
    const card = (label) => provider(name).$(`section[aria-label="${label}"]`).getProperty('textContent')
    return { session: await card('Session'), weekly: await card('Weekly'), card }
  }
  const antigravity = await expand('Antigravity')
  Object.assign(observed, { antigravitySession: antigravity.session, antigravityWeekly: antigravity.weekly })
  // An untouched group names no refill time; each family keeps its own meter.
  assert.match(antigravity.session, /Claude and GPT100% left—/, antigravity.session)
  assert.match(antigravity.session, /Gemini Argon100% left—/, antigravity.session)
  assert.match(antigravity.session, /Gemini40% left\d/, antigravity.session)
  assert.match(antigravity.weekly, /Claude and GPT100% left—/, antigravity.weekly)
  assert.match(antigravity.weekly, /Gemini75% left\d/, antigravity.weekly)
  const openCode = await expand('OpenCode')
  observed.openCodeWindows = [openCode.session, openCode.weekly, await openCode.card('Monthly')]
  assert.match(observed.openCodeWindows[0], /^Session.*88% left/, observed.openCodeWindows[0])
  assert.match(observed.openCodeWindows[1], /^Weekly.*70% left/, observed.openCodeWindows[1])
  assert.match(observed.openCodeWindows[2], /^Monthly.*45% left/, observed.openCodeWindows[2])
  await shot(app, 'usage-providers-expanded', { keepFocus: true })
  await browser.keys('Escape')

  // Settings → Usage shows the same limits as cards. A card's figure is the family with the least
  // left, never the average of two separately metered families.
  await browser.$('button[aria-label="Settings"]').click()
  await browser.$('aside[aria-label="Settings pages"]').$('button=Usage').click()
  const page = (name) => browser.$(`[data-slot="usage-page"] section[aria-label="${name}"]`)
  await until(
    async () => (await page('Antigravity').isExisting()) && (await page('OpenCode').isExisting()),
    'both providers on the Usage page',
    30000
  )
  observed.page = {
    antigravity: await page('Antigravity').getProperty('textContent'),
    openCode: await page('OpenCode').getProperty('textContent')
  }
  assert.match(observed.page.antigravity, /Session40%left/, observed.page.antigravity)
  assert.match(observed.page.antigravity, /Gemini Argon100%/, observed.page.antigravity)
  assert.match(observed.page.antigravity, /Weekly75%left/, observed.page.antigravity)
  assert.match(
    observed.page.openCode,
    /OpenCodeGoSession88%left.*Weekly70%left.*Monthly45%left/,
    observed.page.openCode
  )
  assert.match(await page('Codex').getProperty('textContent'), /Session58%left/)
  assert.match(await page('Claude').getProperty('textContent'), /Session80%left/)
  await shot(app, 'usage-providers-page')
  // Only Codex has records in the seeded history. A missing report is not a zero-dollar bill.
  const tabs = browser.$('[aria-label="Usage view"]')
  for (const tab of ['Cost', 'Tokens']) {
    await tabs.$('button=' + tab).click()
    const total = browser.$('[data-slot="usage-total"]')
    await until(async () => (await total.getText()) === (tab === 'Cost' ? '$0.16' : '61.1K'), tab + ' total')
    const summary = await browser.$('[data-slot="usage-page"]').getText()
    for (const provider of ['Antigravity', 'OpenCode', 'Claude']) {
      assert.match(summary, new RegExp(provider + '\\s*No usage reported in this period'), summary)
    }
    await shot(app, 'usage-providers-' + tab.toLowerCase())
  }
  await browser.$('button[aria-label="Close settings"]').click()
  for (const provider of ['Antigravity', 'OpenCode']) {
    if (provider === 'OpenCode') await app.newSession()
    await chooseHarness(browser, provider)
    await until(
      async () => !(await browser.$('textarea[aria-label="Message"]').getProperty('readOnly')),
      provider + ' ready'
    )
    await app.send('Report usage for this prompt.')
    await until(async () => (await app.state()) === 'completed', provider + ' completed')
  }
  await browser.$('button[aria-label="Settings"]').click()
  await browser.$('aside[aria-label="Settings pages"]').$('button=Usage').click()
  const history = browser.$('[aria-label="Usage view"]')
  await history.$('button=Tokens').click()
  const summary = browser.$('section:has(> div [data-slot="usage-total"])')
  await until(async () => (await summary.getText()).includes('62.3K'), 'both prompt reports added to 61.1K')
  assert.match(await summary.getText(), /Antigravity\s*570/)
  assert.match(await summary.getText(), /OpenCode\s*620/)
  await shot(app, 'usage-providers-reported')
  await history.$('button=Cost').click()
  assert.match(await summary.getText(), /Antigravity\s*Unpriced/)
  assert.match(await summary.getText(), /OpenCode\s*Unpriced/)
  assert.equal(await browser.$('[data-slot="usage-total"]').getText(), '$0.16')
  const cost = await summary.getText()
  assert.match(cost, /Partial API estimate/)
  assert.match(cost, /96% of tokens priced · 2.29K unpriced/)
  assert.match(cost, /Codex[\s\S]*1.1K unpriced/)
  await shot(app, 'usage-providers-unpriced')
  // The two saved Turn reports now also exist in native history. A second
  // OpenCode conversation has only a provider-reported price.
  await seedRequestHistory(app.environment)
  await browser.$('button[aria-label="Refresh usage"]').click()
  await until(async () => (await summary.getText()).includes('$0.41'), 'reported cost and API estimates')
  assert.match(await summary.getText(), /OpenCode\s*\$0\.25/)
  assert.match(await summary.getText(), /Antigravity\s*<\$0\.01/)
  assert.match(await summary.getText(), /\$0\.25 reported/)
  await shot(app, 'usage-providers-native-cost')
  await history.$('button=Tokens').click()
  assert.match(await summary.getText(), /Antigravity\s*570/)
  assert.match(await summary.getText(), /OpenCode\s*720/)
  assert.match(await summary.getText(), /\$0\.25 reported \+ <\$0\.01 estimated/)
  await shot(app, 'usage-providers-native-tokens')
  // Add two replies to the isolated Claude home after capturing the existing baselines.
  const folder = join(app.environment.CLAUDE_CONFIG_DIR, 'projects', '-work', 'parent', 'subagents')
  await mkdir(folder, { recursive: true })
  const now = Date.now()
  const replies = [2000, 8000].map((written, i) =>
    JSON.stringify({
      type: 'assistant',
      sessionId: 'parent',
      agentId: 'child',
      isSidechain: true,
      requestId: 'req-' + i,
      timestamp: new Date(now - (2 - i) * 360000).toISOString(),
      message: { id: 'msg-' + i, model: 'claude-opus-5-5', usage: { cache_creation_input_tokens: written } }
    })
  )
  await writeFile(join(folder, 'agent-child.jsonl'), replies.join('\n'))
  await browser.$('button[aria-label="Refresh usage"]').click()
  const note = browser.$('section[aria-label="Totals"] > p')
  await until(async () => await note.isExisting(), 'Claude native subagent usage')
  assert.match(
    await note.getText(),
    /10K tokens from Claude native subagents across 2 replies.*1 reply accounted for 8K of those tokens \(80%\)/s
  )
  assert.equal(await browser.$('[data-slot="usage-total"]').getText(), '72.4K')
  await browser.execute(() =>
    document.querySelector('section[aria-label="Totals"] > p').scrollIntoView({ block: 'center' })
  )
  await shot(app, 'usage-providers-subagents')
  app.result.assertions.push(
    'Native requests replace matching saved totals. Another local Session adds 100 tokens and $0.25 exactly once.',
    'Antigravity and OpenCode stay visible before their first report, then add 570 and 620 tokens without inventing prices.',
    'Antigravity shows Gemini and Claude and GPT apart in Session and Weekly, leading with Gemini Session 40%. OpenCode shows its Go allowance, leading with Monthly 45%. Settings → Usage shows the same figures.'
  )
}

async function seedRequestHistory({ OPENCODE_DATA_DIR, ANTIGRAVITY_DATA_DIR }) {
  const now = Date.now() - 120000
  await mkdir(OPENCODE_DATA_DIR, { recursive: true })
  const db = new DatabaseSync(join(OPENCODE_DATA_DIR, 'opencode.db'))
  try {
    db.exec(`CREATE TABLE session_v2(id TEXT, fork_session_id TEXT, fork_boundary TEXT, time_created INTEGER);
      CREATE TABLE session_message(id TEXT, session_id TEXT, seq INTEGER, type TEXT, time_created INTEGER, data TEXT)`)
    const insert = db.prepare("INSERT INTO session_message VALUES (?, ?, 1, 'assistant', ?, ?)")
    insert.run(
      'a',
      'ses_scripted1',
      now,
      JSON.stringify({
        model: { providerID: 'opencode-go', id: 'hy4-flash' },
        cost: 0,
        tokens: { input: 100, output: 20, reasoning: 50, cache: { read: 450 } }
      })
    )
    insert.run(
      'b',
      'other',
      now,
      JSON.stringify({ model: { id: 'unknown' }, cost: 0.25, tokens: { input: 90, output: 10 } })
    )
  } finally {
    db.close()
  }
  const directory = join(ANTIGRAVITY_DATA_DIR, 'conversations')
  await mkdir(directory, { recursive: true })
  const agy = new DatabaseSync(join(directory, 'scripted-session-1.db'))
  try {
    agy.exec('CREATE TABLE gen_metadata(data BLOB); CREATE TABLE steps(metadata BLOB)')
    // Small protobuf fields for input 100, cached 400, output 70 including 50 thoughts.
    const field = (tag, bytes) => [tag, bytes.length, ...bytes]
    const usage = [16, 100, 40, 144, 3, 24, 70, 72, 50, 80, 20, 90, 1, 97]
    const generation = [154, ...field(1, Buffer.from('gemini-4-neon')), ...field(34, usage)]
    agy.prepare('INSERT INTO gen_metadata VALUES (?)').run(Buffer.from(field(10, generation)))
    const time = [8]
    for (let s = Math.floor(now / 1000); s; s = Math.floor(s / 128)) time.push((s % 128) + (s >= 128 ? 128 : 0))
    agy.prepare('INSERT INTO steps VALUES (?)').run(Buffer.from([...field(66, time), ...field(74, usage)]))
  } finally {
    agy.close()
  }
}
