import assert from 'node:assert/strict'
import { executableName } from '../../scripts/toolchain.mjs'
import { randomUUID } from 'node:crypto'
import { mkdir, mkdtemp, readFile, writeFile, access } from 'node:fs/promises'
import { dirname, join } from 'node:path'
import { tmpdir } from 'node:os'
import { setTimeout } from 'node:timers/promises'
import { hostPid, requestNativeQuit, requestTeardown } from './app-quit.mjs'
import { hostWindow, pageWindow, restoreVisibility } from './window-visibility.mjs'
import { reportStaleElements } from './webview2-stale-elements.mjs'

export async function until(check, description, timeout = 15000) {
  const end = Date.now() + timeout
  let last
  while (Date.now() < end) {
    try {
      const value = await check()
      if (value) return value
    } catch (error) {
      last = error
    }
    await setTimeout(30)
  }
  throw new Error(`Timed out: ${description}${last ? ` (${last})` : ''}`)
}
/** Reloads the page and waits until the new document, not the replaced one, is connected. */
export async function reloadDocument(browser) {
  await browser.execute(() => {
    window.__bytebiteCodeReplacedDocument = true
  })
  await browser.refresh()
  await until(
    async () =>
      (await browser.execute(() => window.__bytebiteCodeReplacedDocument !== true)) &&
      (await browser.$('[data-engine-ready="true"]').isExisting()),
    'reloaded document connected'
  )
}
/**
 * Projects and Recents list five Sessions before Show more (GEN-290). A case that needs every
 * saved Session as a sidebar row reveals each group first; Show more adds up to 25 rows per press.
 */
export async function revealSessions(browser) {
  for (let pass = 0; pass < 40; pass++) {
    const more = await browser.$$('button[data-slot="show-more-sessions"]')
    if (!more.length) return
    for (const button of more) await button.click()
  }
  throw new Error('Show more kept offering rows after 40 passes')
}
// Hidden WebKit can pause an open picker at zero opacity until its window is shown.
export async function waitForPopoverControl(browser, control) {
  await control.waitForExist()
  await browser.execute(() => {
    if (!document.hidden) return
    const surface = document.querySelector('[role="menu"][data-state="open"], [role="dialog"][data-state="open"]')
    for (const animation of surface?.getAnimations({ subtree: true }) ?? [])
      if (animation.effect?.getTiming().iterations !== Infinity) animation.finish()
  })
  await control.waitForDisplayed({ timeout: 5000 })
}

/** The composer's model picker trigger; its label names the harness, e.g. "Model and options, Claude". */
export const modelPickerSelector = '[data-slot="composer"] button[aria-label^="Model and options"]'

/** Open model search from either the current model's options or a catalog with no settings. */
export async function showModelList(browser) {
  const search = browser.$('input[placeholder="Search models"]')
  const change = browser.$('button[aria-label^="Change model, "]')
  // The picker may still be opening; wait for whichever view it opens on before choosing.
  await until(async () => (await search.isExisting()) || (await change.isExisting()), 'model picker opened')
  if (!(await search.isExisting())) await change.click()
  // A hidden window does not run the popover's opening motion; finish it before judging display.
  await waitForPopoverControl(browser, search)
  return search
}

/**
 * Picks a harness on New session from the strip in the model picker (GEN-192), waiting until it
 * is offered and available, then closes the picker.
 */
export async function chooseHarness(browser, name, timeout = 15000) {
  const trigger = browser.$(modelPickerSelector)
  const option = browser.$(`[role="group"][aria-label="Harness"] button[aria-label*="${name}"]`)
  await until(
    async () => {
      if ((await trigger.getAttribute('aria-expanded')) !== 'true') await trigger.click()
      return (await option.isExisting()) && (await option.getAttribute('aria-disabled')) !== 'true'
    },
    `${name} available in the harness rail`,
    timeout
  )
  if ((await option.getAttribute('aria-pressed')) !== 'true') await option.click()
  await until(async () => (await trigger.getAttribute('aria-label')).includes(name), `selected harness ${name}`)
  // The chosen mark's tooltip takes the first Escape; the next one closes the picker.
  await until(async () => {
    if ((await trigger.getAttribute('aria-expanded')) !== 'true') return true
    await browser.keys('Escape')
    return false
  }, 'model picker closed')
}
/** Wait for visible lazy history reads; an error is evidence, not a settled capture. */
/**
 * Opens Changes in the side panel: the panel button, then Changes when the panel opens on its
 * Open page. Panels survive a restart, so a reopened Session may already show either.
 */
export async function showChanges(browser) {
  const tools = browser.$('[data-slot="panel-open-page"]')
  const changes = browser.$('[data-slot="changes-panel"]')
  if (await changes.isExisting()) return
  if (!(await tools.isExisting())) await browser.$('button[aria-label="Show side panel"]').click()
  await until(async () => (await tools.isExisting()) || (await changes.isExisting()), 'side panel')
  if (await tools.isExisting()) await tools.$('button*=Changes').click()
}

export async function waitForHistoryContent(browser) {
  // Native windows may be occluded while tests run. Drain the current task;
  // readiness below is based on visible content, not foreground animation frames.
  await browser.executeAsync((done) => queueMicrotask(done))
  const state = await until(async () => {
    const pending = []
    const errors = []
    for (const item of await browser.$$('[data-slot="history-content"]')) {
      if (!(await item.isDisplayed())) continue
      const text = await item.getText()
      if (text.includes('Loading content…')) pending.push(text)
      else errors.push(text)
    }
    if (errors.length) return { errors }
    return pending.length ? false : { errors: [] }
  }, 'visible history content hydrated')
  assert.deepEqual(state.errors, [], 'history content failed to load')
}
export const exists = async (path) =>
  access(path).then(
    () => true,
    () => false
  )
export async function jsonLines(path) {
  try {
    const contents = await readFile(path, 'utf8')
    // A peer may still be appending the final record while the app is observed.
    return contents
      .slice(0, contents.lastIndexOf('\n') + 1)
      .split('\n')
      .filter(Boolean)
      .map((line) => JSON.parse(line))
  } catch (error) {
    if (error.code === 'ENOENT') return []
    throw error
  }
}
export function alive(pid) {
  try {
    process.kill(pid, 0)
    return true
  } catch (error) {
    if (error.code === 'ESRCH') return false
    throw error
  }
}

// Steer while a Turn is running with the platform's command modifier.
export const steerKeys = [process.platform === 'darwin' ? 'Meta' : 'Control', 'Enter']

export class CodexApp {
  constructor(service, binary, root, id, scenario, live = false) {
    Object.assign(this, { service, binary, id, scenario, live })
    this.scriptedExecutable = join(dirname(binary), executableName('bytebite-code-scripted-codex'))
    this.output = join(root, id)
    this.control = join(this.output, 'peer')
    this.trace = join(this.output, 'trace')
    this.dataDir = join(this.output, 'store')
    this.result = { id, scenario, live, status: 'unverified', assertions: [] }
  }
  async open() {
    await mkdir(this.control, { recursive: true })
    await mkdir(this.trace, { recursive: true })
    if (!this.workspace && !this.managedWorkspace) {
      this.workspace = await mkdtemp(join(tmpdir(), `bytebite-code-${this.id}-`))
      await mkdir(join(this.workspace, '.codex'), { recursive: true })
      await writeFile(join(this.workspace, 'fixture.txt'), 'BYTEBITE_CODE fixture 42\n')
    }
    const env = {
      BYTEBITE_CODE_CODEX_TRACE_DIR: this.trace,
      BYTEBITE_CODE_DATA_DIR: this.dataDir,
      BYTEBITE_CODE_CONTROL_DIR: this.control
    }
    if (this.traceCodex === false) delete env.BYTEBITE_CODE_CODEX_TRACE_DIR
    if (!this.live) {
      Object.assign(env, {
        BYTEBITE_CODE_CODEX_EXECUTABLE: this.executable ?? this.scriptedExecutable,
        BYTEBITE_CODE_CODEX_SCENARIO: this.scenario,
        BYTEBITE_CODE_CODEX_CONTROL_DIR: this.control
      })
      // Keep the same home across missing/restored peer launches. Live cases retain their installed home.
      if (!this.result.live && !this.environment?.BYTEBITE_CODE_CODEX_EXECUTABLE) {
        const codexHome = join(this.output, 'codex-home')
        await mkdir(codexHome, { recursive: true })
        env.CODEX_HOME = codexHome
      }
    }
    if (this.discoveryRoot) {
      delete env.BYTEBITE_CODE_CODEX_EXECUTABLE
      env.BYTEBITE_CODE_CODEX_DISCOVERY_ROOT = this.discoveryRoot
      await mkdir(join(this.discoveryRoot, 'path'), { recursive: true })
      await mkdir(join(this.discoveryRoot, 'system'), { recursive: true })
      await mkdir(join(this.discoveryRoot, 'home', '.local', 'bin'), { recursive: true })
    }
    Object.assign(env, this.environment)
    if (this.managedWorkspace) {
      assert.ok(
        !Object.hasOwn(process.env, 'BYTEBITE_CODE_WORKSPACE') && !Object.hasOwn(env, 'BYTEBITE_CODE_WORKSPACE'),
        'Managed launch requires the host workspace override to be absent'
      )
    } else {
      env.BYTEBITE_CODE_WORKSPACE ??= this.workspace
    }
    this.browser = await this.service.startWdioSession(
      this.service.createTauriCapabilities(this.binary, {
        driverProvider: 'embedded',
        embeddedPort: this.port ?? 4445,
        startTimeout: 30000
      }),
      { env, embeddedPort: this.port ?? 4445, captureBackendLogs: true, logDir: this.output }
    )
    this.browser.options.connectionRetryCount = 0
    this.browser.options.connectionRetryTimeout = 5000
    reportStaleElements(this.browser)
    this.result.origin = await this.browser.getUrl()
    assert.match(this.result.origin, /^tauri:\/\/localhost|^https?:\/\/tauri\.localhost/)
    this.result.capabilities = this.browser.capabilities
    await this.browser.$('[data-engine-ready="true"]').waitForExist({ timeout: 15000 })
    // Restore a visible run after relaunch, while respecting a deliberately hidden host.
    this.result.windowAtOpen ??= []
    const background =
      (env.BYTEBITE_CODE_ACCEPTANCE_BACKGROUND ?? process.env.BYTEBITE_CODE_ACCEPTANCE_BACKGROUND) === '1'
    this.result.windowAtOpen.push(
      background
        ? { restored: false, page: await pageWindow(this.browser) }
        : await restoreVisibility(this.browser, this.control)
    )
  }
  // The embedded WebKit driver answers refresh before the new document loads, so a lookup
  // right after it can find, and click, the page being replaced (GEN-285 CS10).
  async reload() {
    await reloadDocument(this.browser)
  }
  async selectSession(id, { expand = true } = {}) {
    const row = this.browser.$(
      id ? `[data-session-row-id="${id}"] [role="button"]` : '[data-session-row-id] [role="button"]'
    )
    await row.waitForExist({ timeout: 15000 })
    await row.click()
    // With another Session shown, its Turn is already there; wait for the selected one's Turn,
    // which a slower renderer can still be replacing when the click returns.
    await this.browser
      .$(id ? `[data-session-id="${id}"][data-turn-status]` : '[data-turn-status]')
      .waitForExist({ timeout: 15000 })
    if (id) assert.equal((await this.identity()).session, id)
    if (expand) await this.expandWork()
  }
  async newSession() {
    await this.browser.$('nav[aria-label="Sidebar"]').$('button*=New session').click()
    await until(async () => !(await this.browser.$('[data-turn-status]').isExisting()), 'new-session view')
  }
  async seedProject(folder) {
    // Prepare a disposable Project before exercising actual selection in the picker.
    // The physical Projects cases exercise Add project through the native chooser.
    const [receipt] = await this.browser.execute(
      async (command) => [await window.__TAURI_INTERNALS__.invoke('dispatch', { command })],
      { kind: 'addProject', commandId: randomUUID(), folder }
    )
    assert.equal(receipt.accepted, true, receipt.error)
  }
  async chooseProject(name) {
    const picker = this.browser.$('[data-slot="headline-project"]')
    await picker.click()
    const option = await until(async () => {
      for (const row of await this.browser.$$('[role="option"]:has([data-slot="project-icon"])')) {
        if ((await row.$('span.truncate').getText()) === name) return row
      }
      return false
    }, `Project option ${name}`)
    await option.click()
    await until(async () => (await picker.getText()) === name, `selected Project ${name}`)
  }
  async retryProviderSetup(provider = 'Codex') {
    const check = this.browser.$('[data-slot="provider-setup"]').$(`button=Check ${provider}`)
    await check.waitForEnabled({ timeout: 45000 })
    await check.click()
  }
  async expandWork() {
    // A background command that ended keeps its own row inside the run.
    const call = '[data-slot="tool-line"], [data-slot="background-task-row"]'
    for (const bar of await this.browser.$$('[data-slot="turn-line"][aria-expanded="false"]')) await bar.click()
    await waitForHistoryContent(this.browser)
    for (const run of await this.browser.$$('[data-slot="tool-run"]')) {
      const disclosure = run.$(':scope > span > button[aria-expanded]')
      await disclosure.waitForExist({ timeout: 10000 })
      if ((await disclosure.getAttribute('aria-expanded')) === 'false') await disclosure.click()
      await until(async () => (await disclosure.getAttribute('aria-expanded')) === 'true', 'tool run expanded')
      await until(
        async () => (await run.$(call).isExisting()) || (await run.$('[data-slot="history-content"]').isExisting()),
        'tool run content appears'
      )
      await waitForHistoryContent(this.browser)
      assert.ok(await run.$(call).isExisting(), 'expanded tool run shows its calls')
    }
  }
  async setup() {
    const picker = this.browser.$('button[aria-label="Model and options, Codex"]')
    await until(
      async () =>
        (await picker.isExisting()) &&
        !(await this.browser.$('textarea[aria-label="Message"]').getProperty('readOnly')) &&
        // The box accepts text while the provider check still runs; Send and Check all wait for it.
        !(await this.browser.$('[data-slot="provider-setup"] [data-slot="plain-notice"]').isExisting()),
      'ready provider/workspace/model setup',
      45000
    )
    if (this.live) {
      const wanted = { model: 'gpt-6-luna', effort: 'medium' }
      const catalog = await until(
        async () => {
          const pages = (await this.records()).filter(
            (r) => r.direction === 'in' && r.message.id?.toString().startsWith('bytebite-code:models:')
          )
          const last = pages.at(-1)?.message
          if (last?.error) throw new Error('Codex could not read the model catalog')
          if (!last?.result || last.result.nextCursor != null) return false
          return pages.flatMap((r) => r.message.result.data)
        },
        'live Codex model catalog received',
        45000
      )
      const model = catalog.find((entry) => entry.model === wanted.model)
      assert.ok(model, `Required live model ${wanted.model} is unavailable; no substitution`)
      assert.ok(model.supportedReasoningEfforts.some((entry) => entry.reasoningEffort === wanted.effort))
      await picker.click()
      const search = await showModelList(this.browser)
      await search.setValue(wanted.model)
      const option = await until(async () => {
        for (const item of await this.browser.$$('[role="option"]'))
          if ((await item.getText()).includes(model.displayName)) return item
      }, 'required live model option')
      await option.click()
      await until(
        async () => !(await this.browser.$('textarea[aria-label="Message"]').getProperty('readOnly')),
        'selected model configuration ready',
        45000
      )
      const slider = this.browser.$('[role="slider"][aria-label="Effort"]')
      await waitForPopoverControl(this.browser, slider)
      await slider.click()
      await this.browser.keys('Home')
      const effortIndex = model.supportedReasoningEfforts.findIndex((entry) => entry.reasoningEffort === wanted.effort)
      for (let i = 0; i < effortIndex; i++) await this.browser.keys('ArrowRight')
      await until(
        async () => (await slider.getAttribute('aria-valuetext')).toLowerCase() === wanted.effort,
        'selected live effort'
      )
      await this.browser.keys('Escape')
      await until(
        async () =>
          (await picker.getText()).includes(model.displayName) &&
          !(await this.browser.$('textarea[aria-label="Message"]').getProperty('readOnly')),
        'selected live model'
      )
      this.result.requestedModel = wanted
    }
    this.result.model = await picker.getText()
    this.result.effort = await picker.getText()
    await this.capture('setup')
  }
  async send(prompt = `Read fixture.txt and finish the ${this.id} fixture.`) {
    await this.browser.$('textarea[aria-label="Message"]').setValue(prompt)
    const send = this.browser.$('button[aria-label="Send"]')
    await send.waitForEnabled()
    await send.click()
    await until(async () => await this.browser.$('[data-turn-status]').isExisting(), 'first Turn created')
  }
  state() {
    return this.browser.$('[data-turn-status]').getAttribute('data-turn-status')
  }
  text() {
    return this.browser
      .$$('[data-slot="assistant-message"] p')
      .map((element) => element.getText())
      .then((values) => values.join('\n'))
  }
  async partial() {
    await until(
      async () => (await this.text()).includes('Codex peer is working.') && (await this.state()) === 'working',
      'visible streamed partial text'
    )
    this.result.initialIdentity = await this.identity()
    await this.capture('partial')
  }
  async identity() {
    // Read one DOM snapshot. A streamed update can replace a row between WebDriver element reads.
    return this.browser.execute(() => ({
      session: document.querySelector('[data-session-id]')?.getAttribute('data-session-id'),
      turn: document.querySelector('[data-turn-id]')?.getAttribute('data-turn-id'),
      items: Array.from(document.querySelectorAll('[data-item-id]'), (node) => node.getAttribute('data-item-id')),
      requests: Array.from(document.querySelectorAll('[data-request-id]'), (node) =>
        node.getAttribute('data-request-id')
      )
    }))
  }
  async approval() {
    const ready = await until(
      async () => {
        if (await this.browser.$('[aria-label="Approval request"]').isDisplayed()) return 'approval'
        if (['completed', 'interrupted', 'failed'].includes(await this.state())) return 'terminal'
        return false
      },
      'genuine visible provider approval',
      this.live ? 180000 : 15000
    )
    assert.equal(
      ready,
      'approval',
      `Provider ended without a genuine approval: ${await this.browser.$('[data-turn-status]').getText()}`
    )
    const card = await this.browser.$('[aria-label="Approval request"]').getText()
    this.result.approval = card
    await this.capture('approval')
    return card
  }
  async choose(label) {
    await this.browser.$(`button[aria-label=${JSON.stringify(label)}]`).click()
  }
  async terminal(expected, { expand = true } = {}) {
    await until(
      async () => ['completed', 'interrupted', 'failed'].includes(await this.state()),
      'terminal state',
      this.live ? 180000 : 15000
    )
    assert.equal(
      await this.state(),
      expected,
      `Unexpected terminal outcome: ${await this.browser.$('[data-turn-status]').getText()}`
    )
    const bar = this.browser.$('[data-slot="turn-line"]')
    await bar.waitForDisplayed({ timeout: 10000 })
    assert.match(
      await bar.getText(),
      { completed: /^Worked for\b/, interrupted: /^Interrupted after\b/, failed: /^Failed after\b/ }[expected]
    )
    this.result.visibleOutcome = await bar.getText()
    if (expand) await this.expandWork()
    this.result.finalText = await this.text()
    if (expected === 'failed') {
      const alert = this.browser.$('[role="alert"]')
      await alert.waitForDisplayed({ timeout: 10000 })
      this.result.error = await alert.getText()
    }
    await this.capture(expected)
  }
  async gate(name) {
    await writeFile(join(this.control, name), 'release\n')
  }
  async capture(name) {
    await this.browser.saveScreenshot(join(this.output, `${name}.png`))
  }
  async appearance(name) {
    for (const theme of ['light', 'dark'])
      for (const motion of ['full', 'reduced']) {
        await this.browser.execute(
          (theme, motion) => {
            document.documentElement.classList.toggle('dark', theme === 'dark')
            document.documentElement.dataset.motion = motion
          },
          theme,
          motion
        )
        await this.browser.executeAsync((done) => {
          document.body.getBoundingClientRect()
          const animations = document
            .getAnimations()
            .filter((animation) => animation.effect?.getTiming().iterations !== Infinity)
          if (document.hidden) {
            // Occluded WebKit pauses transitions. Capture their settled state;
            // this is visual evidence, not proof of physical animation timing.
            for (const animation of animations) {
              try {
                animation.finish()
              } catch {
                /* Detached animation. */
              }
            }
            done()
          } else {
            Promise.all(animations.map((animation) => animation.finished.catch(() => {}))).then(() =>
              requestAnimationFrame(() => requestAnimationFrame(done))
            )
          }
        })
        await this.capture(`${name}-${theme}-${motion}`)
      }
  }
  async records() {
    return jsonLines(join(this.trace, 'codex.jsonl'))
  }
  /**
   * Waits until every owned provider process the trace recorded has exited. With `required`,
   * an empty trace fails: a case that asserts a child is gone must first see it recorded.
   */
  async gone({ required = false } = {}) {
    const records = await this.records()
    const pids = [
      ...new Set(
        records.filter((r) => r.direction === 'spawn' || r.direction === 'owned-child').map((r) => r.message.pid)
      )
    ]
    if (required) assert.ok(pids.length > 0, 'no owned Codex process was recorded, so none can be shown gone')
    for (const pid of pids) await until(() => !alive(pid), `owned Codex process ${pid} gone`, 10000)
    this.result.ownedPids = pids
    this.result.processCleanup = pids.length ? 'verified' : 'none recorded'
  }
  async close() {
    if (!this.browser) return
    await this.beforeWindowClose?.()
    const pid = await hostPid(this.control)
    await requestTeardown(this.browser).catch((error) => {
      this.result.quitResponse = String(error)
    })
    await this.gone()
    await until(() => !alive(pid), 'host completed shutdown before driver teardown', 10000)
    await this.service.cleanupWdioSession(this.browser)
    this.browser = undefined
  }
  /** Quits through Quit ByteBite Code in the macOS application menu, then waits for owned processes and the host. */
  async quitFromMenu() {
    const pid = await requestNativeQuit(this.control, 'app-menu', until)
    await this.gone()
    await until(() => !alive(pid), 'host exits after application-menu Quit', 10000)
    await this.service.cleanupWdioSession(this.browser)
    this.browser = undefined
  }
  /** Quits the way the Dock's Quit does (AppKit terminate), then waits for owned processes and the host. */
  async quitFromDock() {
    const pid = await requestNativeQuit(this.control, 'terminate', until)
    await this.gone()
    await until(() => !alive(pid), 'host exits after Dock Quit', 10000)
    await this.service.cleanupWdioSession(this.browser)
    this.browser = undefined
  }
  async run(body) {
    try {
      await this.open()
      await body(this)
      await this.close()
      this.result.status = 'passed'
    } catch (error) {
      this.result.status = 'failed'
      this.result.error = error.stack ?? String(error)
      if (this.browser) {
        // A hidden or covered window delivers no animation frames; this tells
        // an environment failure from a defect when reading the result.
        this.result.windowAtFailure = {
          ...(await this.browser
            .execute(() => ({ visibility: document.visibilityState, focused: document.hasFocus() }))
            .catch(() => ({ visibility: 'unavailable' }))),
          host: await hostWindow(this.control).catch((error) => String(error))
        }
        await this.capture('failure').catch(() => {})
        await writeFile(
          join(this.output, 'failure-dom.html'),
          await this.browser.getPageSource().catch(() => 'unavailable')
        )
      }
      throw error
    } finally {
      if (this.browser)
        await this.close().catch(async (error) => {
          this.result.cleanupError = String(error)
          this.result.status = 'failed'
          await this.service.cleanupWdioSession(this.browser).catch(() => {})
          this.browser = undefined
        })
      this.result.workspace = this.workspace
      await writeFile(join(this.output, 'result.json'), JSON.stringify(this.result, null, 2))
    }
  }
}
