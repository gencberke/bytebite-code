import assert from 'node:assert/strict'
import { windowsProvider } from './windows-provider.mjs'
import { execFileSync } from 'node:child_process'
import { chmod, copyFile, mkdir, mkdtemp, writeFile } from 'node:fs/promises'
import { homedir } from 'node:os'
import { dirname, join } from 'node:path'
import { executableName } from '../../scripts/toolchain.mjs'
import { CodexApp, alive, chooseHarness, jsonLines, showModelList, until, waitForPopoverControl } from './codex-app.mjs'
import { inspect } from './durable-history.mjs'

/** The model and thinking level the owner approved for live Antigravity runs (GEN-287, 2026-11-30). */
export const LIVE_MODEL = {
  model: 'gemini-4-hydrogen',
  labels: ['Gemini Hydrogen', 'Gemini 4 Hydrogen'],
  effort: 'low'
}

function installedAntigravity() {
  if (process.platform === 'win32') return windowsProvider('agy')
  try {
    const found = execFileSync('which', ['agy'], { encoding: 'utf8', stdio: ['ignore', 'pipe', 'ignore'] }).trim()
    if (found) return found
  } catch {
    // Fall back to the default install folder when `agy` is not on PATH.
  }
  return join(homedir(), '.local', 'bin', 'agy')
}

/**
 * The app with Antigravity registered beside the scripted Codex peer. A wire
 * recorder stands in front of the scripted Antigravity peer or, when live, the
 * installed `agy`.
 */
export class AntigravityApp extends CodexApp {
  constructor(service, binary, run, id, scenario, live = false) {
    super(service, binary, run, id, scenario, live)
    this.environment = {
      BYTEBITE_CODE_CODEX_EXECUTABLE: this.scriptedExecutable,
      BYTEBITE_CODE_CODEX_SCENARIO: 'ordinary',
      BYTEBITE_CODE_ANTIGRAVITY_EXECUTABLE: join(this.output, executableName('antigravity-proxy')),
      BYTEBITE_CODE_ANTIGRAVITY_TARGET: live
        ? installedAntigravity()
        : join(dirname(binary), executableName('bytebite-code-scripted-antigravity')),
      BYTEBITE_CODE_ANTIGRAVITY_TRACE: join(this.trace, 'antigravity.jsonl'),
      BYTEBITE_CODE_ANTIGRAVITY_SCENARIO: scenario,
      BYTEBITE_CODE_ANTIGRAVITY_CONTROL_DIR: this.control
    }
  }
  async open() {
    await mkdir(this.output, { recursive: true })
    // The wire recorder: a Python script on macOS, its native twin where only
    // native executables start. The twin records Antigravity under this name.
    const recorder =
      process.platform === 'win32'
        ? join(dirname(this.binary), executableName('bytebite-code-wire-recorder'))
        : 'tests/native/antigravity-proxy.py'
    await copyFile(recorder, this.environment.BYTEBITE_CODE_ANTIGRAVITY_EXECUTABLE)
    await chmod(this.environment.BYTEBITE_CODE_ANTIGRAVITY_EXECUTABLE, 0o755)
    if (this.live && !this.workspace) {
      // The runner's temporary directory is also the app's: the installed CLI may
      // treat files there differently from a project folder, so a live workspace
      // sits outside it.
      const folder = process.platform === 'win32' ? join(process.env.LOCALAPPDATA, 'Temp') : '/private/tmp'
      this.workspace = await mkdtemp(join(folder, `bytebite-code-antigravity-${this.id}-`))
      await writeFile(join(this.workspace, 'fixture.txt'), 'BYTEBITE_CODE fixture 42\n')
    }
    await super.open()
  }
  async setup() {
    await chooseHarness(this.browser, 'Antigravity', 45000)
    const picker = this.browser.$('button[aria-label="Model and options, Antigravity"]')
    const composer = this.browser.$('textarea[aria-label="Message"]')
    await until(
      async () => (await picker.isExisting()) && !(await composer.getProperty('readOnly')),
      'Antigravity workspace and catalog ready',
      45000
    )
    if (this.live) {
      await picker.click()
      const search = await showModelList(this.browser)
      await search.setValue('Hydrogen')
      const option = await until(async () => {
        for (const item of await this.browser.$$('[role="option"]')) {
          const text = await item.getText()
          if (LIVE_MODEL.labels.some((label) => text.includes(label))) return item
        }
      }, `${LIVE_MODEL.labels[0]} model option; no substitution`)
      await option.click()
      const slider = this.browser.$('[role="slider"][aria-label="Effort"]')
      await waitForPopoverControl(this.browser, slider)
      await slider.click()
      await this.browser.keys('Home')
      await until(
        async () => (await slider.getAttribute('aria-valuetext')).toLowerCase() === LIVE_MODEL.effort,
        `${LIVE_MODEL.effort} thinking level selected`
      )
      await this.browser.keys('Escape')
      await until(
        async () => {
          const text = await picker.getText()
          return (
            LIVE_MODEL.labels.some((label) => text.includes(label)) &&
            /low/i.test(text) &&
            !(await composer.getProperty('readOnly'))
          )
        },
        'approved live model shown in the picker',
        45000
      )
      this.result.requestedModel = { model: LIVE_MODEL.model, effort: LIVE_MODEL.effort }
    }
    this.result.model = await picker.getText()
    await this.capture('setup')
  }
  async state() {
    const turns = await this.browser.$$('[data-turn-status]')
    return turns.at(-1)?.getAttribute('data-turn-status')
  }
  /** The recorded wire between the app and Antigravity, in order. */
  records() {
    return jsonLines(join(this.trace, 'antigravity.jsonl'))
  }
  async gone() {
    const pids = [
      ...new Set(
        (await this.records())
          .filter((r) => r.direction === 'spawn')
          .flatMap((r) => [r.message.pid, r.message.wrapperPid])
      )
    ]
    for (const pid of pids) await until(() => !alive(pid), `owned Antigravity process ${pid} gone`, 10000)
    this.result.ownedPids = pids
    this.result.processCleanup = pids.length ? 'verified' : 'none recorded'
  }
  async terminal(expected) {
    await until(
      async () => ['completed', 'failed', 'interrupted'].includes(await this.state()),
      'Antigravity terminal state',
      this.live ? 180000 : 15000
    )
    assert.equal(await this.state(), expected, await this.browser.$('body').getText())
    await this.expandWork()
    this.result.finalText = await this.text()
    this.result.history = inspect(this).history
    await this.capture(expected)
  }
}
