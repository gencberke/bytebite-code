import assert from 'node:assert/strict'
import { execFileSync } from 'node:child_process'
import { chmod, copyFile, mkdir } from 'node:fs/promises'
import { dirname, join } from 'node:path'
import { CodexApp, until, jsonLines, alive, exists } from './codex-app.mjs'
import { inspect } from './durable-history.mjs'

export class ClaudeApp extends CodexApp {
  constructor(service, binary, run, id, scenario, live = false) {
    super(service, binary, run, id, scenario, live)
    const wrapper = join(this.output, 'claude-proxy')
    this.environment = {
      SPHYRNA_CODEX_EXECUTABLE: this.scriptedExecutable,
      SPHYRNA_CODEX_SCENARIO: 'ordinary',
      SPHYRNA_CLAUDE_EXECUTABLE: wrapper,
      SPHYRNA_CLAUDE_TARGET: live ? '/opt/homebrew/bin/claude' : join(dirname(binary), 'sphyrna-scripted-claude'),
      SPHYRNA_CLAUDE_TRACE: join(this.trace, 'claude.jsonl'),
      SPHYRNA_CLAUDE_CONTROL_DIR: this.control,
      SPHYRNA_CLAUDE_SCENARIO: scenario
    }
  }
  async open() {
    await mkdir(this.output, { recursive: true })
    await copyFile('tests/native/claude-proxy.py', this.environment.SPHYRNA_CLAUDE_EXECUTABLE)
    await chmod(this.environment.SPHYRNA_CLAUDE_EXECUTABLE, 0o755)
    await super.open()
    if (!(await exists(join(this.workspace, '.git')))) {
      const git = (...args) => execFileSync('git', ['-C', this.workspace, ...args], { stdio: 'pipe' })
      git('init')
      git('add', 'fixture.txt')
      git(
        '-c',
        'user.name=Sphyrna acceptance',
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
    const trigger = this.browser.$('button[aria-label="Provider"]')
    const option = this.browser.$(`[role="menuitemradio"]*=${name}`)
    await until(
      async () => {
        if ((await trigger.getAttribute('aria-expanded')) !== 'true') {
          await trigger.click()
          await this.browser.keys('ArrowDown')
        }
        return (await option.isExisting()) && (await option.getAttribute('aria-disabled')) !== 'true'
      },
      `${name} available in provider picker`,
      45000
    )
    await option.click()
    await until(
      async () => (await this.browser.$('button[aria-label="Provider"]').getText()).includes(name),
      `selected ${name}`
    )
  }
  async setup() {
    await this.selectProvider('Claude')
    await this.connectionDetails()
    await this.browser.$('input[aria-label="Workspace path"]').setValue(this.workspace)
    const check = this.browser.$('[data-slot="provider-setup"] label + button')
    await until(() => check.isEnabled(), 'provider check ready', 45000)
    await check.click()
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
    await this.browser.$('input[placeholder="Search models"]').setValue('Haiku')
    const option = await until(async () => {
      for (const item of await this.browser.$$('[role="option"]'))
        if ((await item.getText()).includes(model.displayName)) return item
    }, 'Haiku 5.5 model option')
    await option.click()
    const slider = this.browser.$('[role="slider"][aria-label="Effort"]')
    await slider.waitForDisplayed()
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
    this.result.processCleanup = 'verified'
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
    await this.gone()
    await this.capture(expected)
  }
}
