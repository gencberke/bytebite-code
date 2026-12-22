import assert from 'node:assert/strict'
import { windowsProvider } from './windows-provider.mjs'
import { executableName } from '../../scripts/toolchain.mjs'
import { execFileSync } from 'node:child_process'
import { chmod, copyFile, mkdir } from 'node:fs/promises'
import { dirname, join } from 'node:path'
import {
  showModelList,
  CodexApp,
  until,
  jsonLines,
  alive,
  exists,
  chooseHarness,
  waitForPopoverControl
} from './codex-app.mjs'
import { inspect } from './durable-history.mjs'

export class ClaudeApp extends CodexApp {
  constructor(service, binary, run, id, scenario, live = false) {
    super(service, binary, run, id, scenario, live)
    const wrapper = join(this.output, executableName('claude-proxy'))
    this.environment = {
      BYTEBITE_CODE_CODEX_EXECUTABLE: this.scriptedExecutable,
      BYTEBITE_CODE_CODEX_SCENARIO: 'ordinary',
      BYTEBITE_CODE_CLAUDE_EXECUTABLE: wrapper,
      BYTEBITE_CODE_CLAUDE_TARGET: live
        ? process.platform === 'win32'
          ? windowsProvider('claude')
          : '/opt/homebrew/bin/claude'
        : join(dirname(binary), executableName('bytebite-code-scripted-claude')),
      BYTEBITE_CODE_CLAUDE_TRACE: join(this.trace, 'claude.jsonl'),
      BYTEBITE_CODE_CLAUDE_CONTROL_DIR: this.control,
      BYTEBITE_CODE_CLAUDE_SCENARIO: scenario
    }
  }
  async open() {
    await mkdir(this.output, { recursive: true })
    // The wire recorder: a Python script on macOS, its native twin where only
    // native executables start.
    const recorder =
      process.platform === 'win32'
        ? join(dirname(this.binary), executableName('bytebite-code-wire-recorder'))
        : 'tests/native/claude-proxy.py'
    await copyFile(recorder, this.environment.BYTEBITE_CODE_CLAUDE_EXECUTABLE)
    await chmod(this.environment.BYTEBITE_CODE_CLAUDE_EXECUTABLE, 0o755)
    await super.open()
    if (!(await exists(join(this.workspace, '.git')))) {
      const git = (...args) => execFileSync('git', ['-C', this.workspace, ...args], { stdio: 'pipe' })
      git('init')
      git('add', 'fixture.txt')
      git(
        '-c',
        'user.name=ByteBite Code acceptance',
        '-c',
        'user.email=acceptance@example.invalid',
        '-c',
        'commit.gpgsign=false',
        'commit',
        '-m',
        'Seed disposable Claude fixture'
      )
    }
  }
  async selectProvider(name) {
    await chooseHarness(this.browser, name, 45000)
  }
  async setup() {
    await this.selectProvider('Claude')
    const picker = this.browser.$('button[aria-label="Model and options, Claude"]')
    await until(
      async () =>
        (await picker.isExisting()) &&
        !(await this.browser.$('textarea[aria-label="Message"]').getProperty('readOnly')),
      'Claude workspace and catalog ready',
      45000
    )
    const init = (await this.records()).findLast(
      (r) => r.direction === 'in' && r.message.type === 'control_response' && r.message.response?.response?.models
    )?.message.response.response
    const model = init?.models.find((m) => m.value === 'haiku')
    assert.equal(model?.resolvedModel, 'claude-haiku-5-5', 'Required Haiku 5.5, no model substitution')
    assert.ok(model.supportedEffortLevels.includes('medium'))
    await picker.click()
    const search = await showModelList(this.browser)
    await search.setValue('Haiku')
    const option = await until(async () => {
      for (const item of await this.browser.$$('[role="option"]'))
        if ((await item.getText()).includes(model.displayName)) return item
    }, 'Haiku 5.5 model option')
    await option.click()
    const slider = this.browser.$('[role="slider"][aria-label="Effort"]')
    await waitForPopoverControl(this.browser, slider)
    await slider.click()
    await this.browser.keys('Home')
    for (let i = 0; i < model.supportedEffortLevels.indexOf('medium'); i++) await this.browser.keys('ArrowRight')
    await until(
      async () => (await slider.getAttribute('aria-valuetext')).toLowerCase() === 'medium',
      'medium effort selected'
    )
    await this.browser.keys('Escape')
    await until(
      async () => !(await this.browser.$('textarea[aria-label="Message"]').getProperty('readOnly')),
      'selected Claude model ready',
      45000
    )
    this.result.requestedModel = { model: 'haiku', resolvedModel: model.resolvedModel, effort: 'medium' }
    this.result.permissionMode = init.current_permission_mode
    await this.capture('setup')
  }
  async state() {
    const turns = await this.browser.$$('[data-turn-status]')
    return turns.at(-1)?.getAttribute('data-turn-status')
  }
  records() {
    return jsonLines(join(this.trace, 'claude.jsonl'))
  }
  async gone() {
    const pids = [
      ...new Set(
        (await this.records())
          .filter((r) => r.direction === 'spawn')
          .flatMap((r) => [r.message.pid, r.message.wrapperPid])
      )
    ]
    for (const pid of pids) await until(() => !alive(pid), `owned Claude process ${pid} gone`, 10000)
    this.result.ownedPids = pids
    this.result.processCleanup = pids.length ? 'verified' : 'none recorded'
  }
  async terminal(expected) {
    await until(
      async () => ['completed', 'failed', 'interrupted'].includes(await this.state()),
      'Claude terminal state',
      this.live ? 180000 : 15000
    )
    assert.equal(await this.state(), expected, await this.browser.$('body').getText())
    await this.expandWork()
    this.result.finalText = await this.text()
    this.result.history = inspect(this).history
    await this.capture(expected)
  }
}
