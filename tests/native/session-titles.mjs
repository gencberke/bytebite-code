import assert from 'node:assert/strict'
import { execFileSync } from 'node:child_process'
import { chmod, copyFile, mkdir, rm, writeFile } from 'node:fs/promises'
import { join } from 'node:path'
import { ClaudeApp } from './claude-app.mjs'
import { CodexApp, jsonLines, modelPickerSelector, until } from './codex-app.mjs'

const modelLabel = 'Title model'
const effortLabel = 'Title reasoning effort'
const endpointReason = /Codex uses a custom endpoint/
const picker = (app, label) => app.browser.$(`select[aria-label="${label}"]`)
const titleRow = (app, id) => app.browser.$(`[data-session-row-id="${id}"] [role="button"]`)
const title = (app, id) => titleRow(app, id).getAttribute('aria-label')
const expectTitle = (app, id, expected) =>
  until(async () => (await title(app, id)) === expected, `visible title: ${expected}`)
const closeSettings = (app) => app.browser.$('button[aria-label="Close settings"]').click()
const saveState = (app) => app.browser.$('[data-slot="settings-save-status"]')
const waitSave = (app, state) =>
  until(async () => (await saveState(app).getAttribute('data-save-status')) === state, `title setting ${state}`)

async function page(app, name) {
  if (!(await app.browser.$('[data-slot="settings-page"]').isExisting()))
    await app.browser.$('button[aria-label="Settings"]').click()
  await app.browser.$('aside[aria-label="Settings pages"]').$(`button=${name}`).click()
  if (name === 'Sessions') await picker(app, modelLabel).waitForDisplayed()
}

async function choose(app, label, value) {
  await until(
    () =>
      app.browser.execute(
        (label, value) => {
          const select = document.querySelector(`select[aria-label="${label}"]`)
          if (!select || ![...select.options].some((option) => option.value === value)) return false
          // Drive the shared NativeSelect's change event in WebKit; the macOS select popup is external.
          select.value = value
          select.dispatchEvent(new Event('change', { bubbles: true }))
          return true
        },
        label,
        value
      ),
    `${label} has the required option`,
    45000
  )
}

async function chosenTitle(app) {
  const [snapshot] = await app.browser.execute(async () => [await window.__TAURI_INTERNALS__.invoke('read_settings')])
  return snapshot.settings.find((setting) => setting.key === 'titleModel')?.value
}

async function settingsNotice(app, reason) {
  await until(
    async () => reason.test(await app.browser.$('section[aria-label="Session titles"]').getText()),
    'title setting explains the saved choice'
  )
}

async function recheck(app) {
  await page(app, 'Providers')
  await app.browser.$('section[aria-label="Providers"] header').$('button=Check all').click()
  await until(
    async () =>
      (await app.browser.$('section[aria-label="Providers"] header').$('button=Check all').isEnabled()) &&
      (await app.browser.$('[data-provider-instance="default"]').getAttribute('data-provider-status')) === 'ready',
    'default provider check completes',
    45000
  )
  await page(app, 'Sessions')
}

const userMcp = { fixture: { command: 'fixture-user-mcp' } }
const config = (app, value) =>
  writeFile(
    join(app.control, 'title-config.json'),
    JSON.stringify({ config: value, layers: [{ name: { type: 'user' }, config: value }], origins: {} })
  )
const scriptedCalls = async (app) =>
  (await jsonLines(join(app.control, 'peer.jsonl'))).filter((entry) => entry.stage === 'title-exec')

export async function prepareScriptedTitles(app) {
  await mkdir(app.control, { recursive: true })
  await app.gate('extended-model-catalog')
  await config(app, { mcp_servers: userMcp })
}

/** Settings → Sessions is taller than the window; the pictures crop this section. */
const titlesSection = (app) => app.browser.$('section[aria-label="Session titles"]')

export async function scriptedTitles(app, capture) {
  const pick = { providerInstance: 'default', model: 'alternate', effort: 'high' }
  const option = JSON.stringify([pick.providerInstance, pick.model])
  await app.setup()
  await page(app, 'Sessions')
  await waitSave(app, 'saved')
  assert.equal(await picker(app, modelLabel).getValue(), '')
  assert.equal(await chosenTitle(app), undefined)
  await titlesSection(app).scrollIntoView()
  await capture('title-not-selected')
  await closeSettings(app)

  const fallback = 'Explain the transaction boundaries'
  const first = async (text) => {
    await app.send(text)
    return (await app.identity()).session
  }
  const complete = async () => {
    await app.gate('continue')
    await app.terminal('completed', { expand: false })
    await rm(join(app.control, 'continue'))
  }
  const without = await first(fallback)
  await complete()
  await expectTitle(app, without, fallback)
  assert.deepEqual(await scriptedCalls(app), [])
  await app.newSession()

  await config(app, { model_provider: 'acceptance_custom_endpoint' })
  await recheck(app)
  assert.equal(await picker(app, modelLabel).$(`option[value='${option}']`).isExisting(), false)
  assert.equal(await chosenTitle(app), undefined)
  await config(app, { mcp_servers: userMcp })
  await recheck(app)
  await choose(app, modelLabel, option)
  await waitSave(app, 'saved')
  await choose(app, effortLabel, 'high')
  await waitSave(app, 'saved')
  assert.deepEqual(await chosenTitle(app), pick)
  await titlesSection(app).scrollIntoView()
  await capture('title-selected')
  await closeSettings(app)

  const generated = await first('Organize the draft invoices by owner')
  await expectTitle(app, generated, 'Generated Codex title')
  await complete()
  const observed = (await scriptedCalls(app))[0].value
  assert.ok(observed.arguments.some((value, i, args) => value === '--model' && args[i + 1] === 'alternate'))
  assert.ok(observed.arguments.includes('model_reasoning_effort="high"'))
  assert.notEqual(observed.workspace, app.workspace)
  const coding = (await app.records()).filter(
    (entry) => entry.direction === 'out' && entry.message.method === 'turn/start'
  )
  assert.equal(coding.at(-1).message.params.model, 'scripted-model')

  await app.newSession()
  await app.gate('invalid-title')
  const invalid = await first('Keep this fallback if a title output is invalid')
  await complete()
  await until(
    async () =>
      app.browser.execute(async () =>
        (await window.__TAURI_INTERNALS__.invoke('read_local_error_log')).content.includes('provider.title')
      ),
    'invalid title job settles and writes privacy-safe category'
  )
  await expectTitle(app, invalid, 'Keep this fallback if a title output is invalid')
  await rm(join(app.control, 'invalid-title'))

  await app.newSession()
  await app.gate('hold-title')
  const manual = await first('Review the billing rules')
  await until(async () => (await scriptedCalls(app)).length === 3, 'title process started and held')
  await complete()
  await app.browser.$(`[data-tab-id="${manual}"] button[aria-label^="Session actions: "]`).click()
  await app.browser.keys('ArrowDown')
  await app.browser.$('[role="menuitem"]=Rename').waitForDisplayed()
  await app.browser.keys('Home')
  await app.browser.keys('Enter')
  const editor = app.browser.$('input[aria-label="Session title"]')
  await editor.waitForDisplayed()
  await editor.setValue('Billing review notes')
  await app.browser.keys('Enter')
  await expectTitle(app, manual, 'Billing review notes')
  await rm(join(app.control, 'hold-title'))

  await app.newSession()
  await config(app, { model_provider: 'acceptance_custom_endpoint' })
  await recheck(app)
  assert.deepEqual(await chosenTitle(app), pick)
  await settingsNotice(app, endpointReason)
  await titlesSection(app).scrollIntoView()
  await capture('title-endpoint-unavailable')
  await closeSettings(app)
  await app.close()
  await app.open()
  await expectTitle(app, generated, 'Generated Codex title')
  await expectTitle(app, manual, 'Billing review notes')
  await app.selectSession(manual)
  assert.equal((await scriptedCalls(app)).length, 3, 'relaunch and opening history do not request another title')
  await page(app, 'Sessions')
  assert.deepEqual(await chosenTitle(app), pick)
  assert.equal(await picker(app, modelLabel).getValue(), option)
  assert.equal(await picker(app, modelLabel).$('option:checked').isEnabled(), false)
  assert.equal(await picker(app, effortLabel).isExisting(), false)
  await settingsNotice(app, endpointReason)
  await choose(app, modelLabel, '')
  await waitSave(app, 'saved')
  assert.equal(await chosenTitle(app), undefined)
  assert.equal(await picker(app, effortLabel).isExisting(), false)
  await closeSettings(app)
  app.result.assertions.push(
    'Title generation is opt-in, saves and clears via real Settings, uses its own model and workspace, and leaves a fallback on invalid output. Blocked models cannot be selected. A saved choice keeps its reason across relaunch and can be cleared. Generated and manual titles survive Quit and relaunch without another title request.'
  )
}

async function installedExecutable(provider) {
  const override = process.env[`BYTEBITE_CODE_INSTALLED_${provider.toUpperCase()}`]
  if (override) return override
  return execFileSync('/usr/bin/which', [provider], {
    encoding: 'utf8',
    env: { ...process.env, PATH: `${process.env.PATH ?? ''}:/opt/homebrew/bin:/usr/local/bin` }
  }).trim()
}

/** One authorized installed title request. The coding Turn uses the other scripted provider. */
export async function runInstalledTitles({ service, binary, run, only }) {
  assert.ok(only === 'codex' || only === 'claude', 'Choose exactly one installed title provider')
  const codex = only === 'codex'
  const app = codex
    ? new ClaudeApp(service, binary, run, 'title-codex-live', 'text')
    : new CodexApp(service, binary, run, 'title-claude-live', 'ordinary')
  if (codex) app.traceCodex = false
  app.result.live = true
  const wrapper = join(app.output, 'title-provider-proxy')
  const evidence = join(app.output, 'title-provider.jsonl')
  const installed = await installedExecutable(only)
  await mkdir(app.output, { recursive: true })
  await copyFile('tests/native/title-provider-proxy.py', wrapper)
  await chmod(wrapper, 0o755)
  app.environment = {
    ...app.environment,
    [codex ? 'BYTEBITE_CODE_CODEX_EXECUTABLE' : 'BYTEBITE_CODE_CLAUDE_EXECUTABLE']: wrapper,
    BYTEBITE_CODE_TITLE_PROVIDER: only,
    BYTEBITE_CODE_TITLE_TARGET: installed,
    BYTEBITE_CODE_TITLE_EVIDENCE: evidence
  }
  try {
    await app.run(async () => {
      await app.setup()
      assert.equal(
        await app.browser.$(modelPickerSelector).getAttribute('aria-label'),
        codex ? 'Model and options, Claude' : 'Model and options, Codex',
        'the coding provider is scripted'
      )
      await recheck(app)
      const choice = {
        providerInstance: codex ? 'default' : 'claude',
        model: codex ? 'gpt-6-luna' : 'haiku',
        effort: 'medium'
      }
      if (!codex) {
        assert.ok(
          (await jsonLines(evidence)).some(
            (entry) => entry.event === 'catalog' && entry.resolved === 'claude-haiku-5-5' && entry.medium
          ),
          'installed Claude resolves the haiku selector to Haiku 5.5 with medium effort'
        )
      }
      const option = JSON.stringify([choice.providerInstance, choice.model])
      await choose(app, modelLabel, option)
      await waitSave(app, 'saved')
      await choose(app, effortLabel, 'medium')
      await waitSave(app, 'saved')
      assert.deepEqual(await chosenTitle(app), choice)
      await app.capture('saved-title-model')
      await closeSettings(app)
      const prompt = 'Summarize why the duplicate billing entries should be consolidated into one weekly invoice.'
      await app.send(prompt)
      const { session } = await app.identity()
      if (!codex) await app.gate('continue')
      await app.terminal('completed', { expand: false })
      const end = await until(
        async () => (await jsonLines(evidence)).find((entry) => entry.event === 'title-end'),
        'installed title request settles',
        30000
      )
      const journal = await jsonLines(evidence)
      assert.deepEqual(
        journal.filter((entry) => entry.event === 'title-start'),
        [{ event: 'title-start', model: choice.model, effort: 'medium' }]
      )
      assert.equal(end.exit, 0)
      assert.ok(end.title && end.title.trim() !== prompt.slice(0, 64), 'provider output differs from the fallback')
      if (!codex && end.models.length)
        assert.ok(end.models.some((model) => model === 'claude-haiku-5-5' || model.startsWith('claude-haiku-5-5-')))
      assert.ok(!journal.some((entry) => entry.event === 'blocked-live-work'))
      await expectTitle(app, session, end.title.trim())
      await app.capture('generated-title')
      const version = journal.findLast((entry) => entry.event === 'version')?.version
      assert.ok(version, 'the installed provider reports its version')
      app.result.titleWork = { provider: only, version, ...choice, title: end.title.trim(), calls: 1 }
      app.result.assertions.push(
        'Real Settings saved the authorized installed title model and effort. The single title response became the visible Session title while the other scripted provider completed the coding Turn.'
      )
    })
  } finally {
    await writeFile(join(run, 'results.json'), JSON.stringify([app.result], null, 2))
  }
}
