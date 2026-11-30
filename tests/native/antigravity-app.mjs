import { readFile } from 'node:fs/promises'
import { dirname, join } from 'node:path'
import { CodexApp, alive, chooseHarness, jsonLines, until } from './codex-app.mjs'

/** The app with the scripted Antigravity peer registered beside the scripted Codex one. */
export class AntigravityApp extends CodexApp {
  constructor(service, binary, run, id, scenario) {
    super(service, binary, run, id, 'ordinary')
    this.result.scenario = scenario
    this.environment = {
      SPHYRNA_ANTIGRAVITY_EXECUTABLE: join(dirname(binary), 'sphyrna-scripted-antigravity'),
      SPHYRNA_ANTIGRAVITY_SCENARIO: scenario,
      SPHYRNA_ANTIGRAVITY_CONTROL_DIR: this.control
    }
  }
  async setup() {
    await chooseHarness(this.browser, 'Antigravity', 45000)
    const picker = this.browser.$('button[aria-label="Model and options, Antigravity"]')
    await until(
      async () =>
        (await picker.isExisting()) &&
        !(await this.browser.$('textarea[aria-label="Message"]').getProperty('readOnly')),
      'Antigravity workspace and catalog ready',
      45000
    )
    this.result.model = await picker.getText()
    await this.capture('setup')
  }
  /** The frames the peer received from the app, in order. */
  records() {
    return jsonLines(join(this.control, 'received'))
  }
  /** Waits until every `agy acp` process the peer recorded has exited. */
  async gone() {
    const recorded = await readFile(join(this.control, 'acp-pids'), 'utf8').catch(() => '')
    const pids = recorded.split('\n').filter(Boolean).map(Number)
    for (const pid of pids) await until(() => !alive(pid), `owned Antigravity process ${pid} gone`, 10000)
    this.result.ownedPids = pids
    this.result.processCleanup = pids.length ? 'verified' : 'none recorded'
  }
}
