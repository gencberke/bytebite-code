import assert from 'node:assert/strict'
import { executableName } from '../../scripts/toolchain.mjs'
import { chmod, copyFile, mkdir, readFile, realpath, rm, symlink, writeFile } from 'node:fs/promises'
import { dirname, join } from 'node:path'
import { setTimeout } from 'node:timers/promises'
import { alive, chooseHarness, exists, jsonLines, until } from './codex-app.mjs'
import { requestNativeQuit } from './app-quit.mjs'
import { execFileSync } from 'node:child_process'
import { bringToFront, hostWindow } from './window-visibility.mjs'

const windows = process.platform === 'win32'

// Use the production npm discovery path with an isolated CLI and no real registry or global installs.
async function prepareNpm(app, prefix, control, { both, claudeManual }) {
  const script = join(prefix, 'node_modules', 'npm', 'bin', 'npm-cli.js')
  await mkdir(dirname(script), { recursive: true })
  await copyFile(process.execPath, join(prefix, 'node.exe'))
  await writeFile(script, "import('../../../control/installer.mjs')\n")
  await writeFile(join(prefix, 'npm.cmd'), '@"%~dp0node.exe" "%~dp0node_modules\\npm\\bin\\npm-cli.js" %*\r\n')
  async function install(root, name, pkg, peer) {
    const relative = join('node_modules', pkg, 'bin', name + '.exe')
    const exe = join(root, relative)
    await mkdir(dirname(exe), { recursive: true })
    await copyFile(peer, exe)
    await writeFile(join(root, name + '.cmd'), '@"%~dp0\\' + relative + '" %*\r\n')
    return exe
  }
  app.executable = await install(prefix, 'codex', '@openai/codex', app.scriptedExecutable)
  app.environment = { ...app.environment, PATH: prefix, BYTEBITE_CODE_TEST_NPM: control }
  if (!claudeManual && !both) return
  const root = both ? prefix : join(prefix, 'manual')
  const peer = join(dirname(app.binary), executableName('bytebite-code-scripted-claude'))
  app.environment.BYTEBITE_CODE_CLAUDE_EXECUTABLE = await install(root, 'claude', '@anthropic-ai/claude-code', peer)
  app.environment.BYTEBITE_CODE_CLAUDE_CONTROL_DIR = join(app.output, 'claude-peer')
  app.environment.BYTEBITE_CODE_CLAUDE_SCENARIO = 'resume'
  await mkdir(app.environment.BYTEBITE_CODE_CLAUDE_CONTROL_DIR)
  if (both) return
  // Deny file creation only on the disposable prefix itself, without inheritance.
  const acl = (...args) => execFileSync(join(process.env.SystemRoot, 'System32', 'icacls.exe'), [root, ...args])
  acl('/deny', '*S-1-1-0:(WD)')
  return () => acl('/remove:d', '*S-1-1-0')
}

const quote = (value) => `'${value.replaceAll("'", "'\\''")}'`
const codex = { executable: 'codex', installed: '0.167.0', latest: '0.170.0' }
const claude = { executable: 'claude', installed: '2.1.311', latest: '2.1.320' }
const row = (app, id = 'default') => app.browser.$(`[data-provider-instance="${id}"]`)
const entry = (app) => app.browser.$('button[aria-label^="Provider updates,"]')
const popover = (app) => app.browser.$('[role="dialog"][aria-label="Provider updates"]')
const refresh = (app) => popover(app).$('button[aria-label="Refresh provider updates"]')
const updateDot = (app) => entry(app).$('[data-slot="provider-update-dot"]')
const draft = (app) => app.browser.$('textarea[aria-label="Message"]')
const updateNotice = (app) => app.browser.$('[data-slot="provider-updating-notice"]')
const modes = new WeakMap()

async function prepare(app, { initial = 'fail', claudeManual = true, both = false } = {}) {
  await mkdir(app.output, { recursive: true })
  const prefix = join(await realpath(app.output), windows ? 'test-npm' : 'test-brew')
  const control = join(prefix, 'control')
  await mkdir(control, { recursive: true })
  modes.set(app, control)
  await setMode(app, initial)
  const packages = {
    codex,
    ...(both ? { 'claude-code@latest': claude } : claudeManual ? { 'claude-code': claude } : {})
  }
  await writeFile(join(control, 'releases.json'), JSON.stringify(packages))
  const installer = join(control, 'installer.mjs')
  await copyFile(new URL('./provider-update-installer.mjs', import.meta.url), installer)
  if (windows) return prepareNpm(app, prefix, control, { both, claudeManual })
  await mkdir(join(prefix, 'bin'))
  // The fixture's bin contains the only brew the selected executables can prove they belong to.
  await writeFile(
    join(prefix, 'bin', 'brew'),
    `#!/bin/sh\nexec ${quote(process.execPath)} ${quote(installer)} ${quote(prefix)} "$@"\n`,
    { mode: 0o755 }
  )
  for (const [cask, versions] of Object.entries(packages)) {
    const codexCask = cask === 'codex'
    const binary = codexCask
      ? app.scriptedExecutable
      : join(dirname(app.binary), executableName('bytebite-code-scripted-claude'))
    for (const version of codexCask || both ? [versions.installed, versions.latest] : [versions.installed]) {
      const dir = join(prefix, 'Caskroom', cask, version)
      const release = codexCask ? `codex-cli ${version}` : `${version} (Claude Code)`
      const versionUnavailable = quote(join(control, 'version-unavailable'))
      await mkdir(dir, { recursive: true })
      await writeFile(
        join(dir, versions.executable),
        `#!/bin/sh\nif [ "$1" = '--version' ]; then\n  if [ -f ${versionUnavailable} ]; then exit 1; fi\n  printf '%s\\n' ${quote(release)}\n  exit 0\nfi\nprintf '%s %s\\n' "$$" ${quote(version)} >> ${quote(join(control, `${cask}-processes`))}\nexec ${quote(binary)} "$@"\n`,
        { mode: 0o755 }
      )
    }
    await symlink(
      join(prefix, 'Caskroom', cask, versions.installed, versions.executable),
      join(prefix, 'bin', versions.executable)
    )
  }
  app.executable = join(prefix, 'bin', 'codex')
  app.environment = { ...app.environment, PATH: `${join(prefix, 'bin')}:/usr/bin:/bin:/usr/sbin:/sbin` }
  if (claudeManual || both) {
    app.environment = {
      ...app.environment,
      BYTEBITE_CODE_CLAUDE_EXECUTABLE: join(prefix, 'bin', 'claude'),
      BYTEBITE_CODE_CLAUDE_CONTROL_DIR: join(app.output, 'claude-peer'),
      BYTEBITE_CODE_CLAUDE_SCENARIO: 'resume'
    }
    await mkdir(app.environment.BYTEBITE_CODE_CLAUDE_CONTROL_DIR)
    if (both) return
    const manualCask = join(prefix, 'Caskroom', 'claude-code')
    await chmod(manualCask, 0o555)
    return () => chmod(manualCask, 0o755)
  }
}

const setMode = (app, mode) => writeFile(join(modes.get(app), 'mode'), mode)
const installerCall = (app, task, cask) =>
  until(
    async () =>
      (await jsonLines(join(modes.get(app), 'installer.jsonl'))).find(
        (call) => call.task === task && call.cask === cask
      ),
    `scripted installer ${task} ${cask}`
  )
const installedVersion = (app, pid) =>
  readFile(join(modes.get(app), 'codex-processes'), 'utf8').then(
    (contents) =>
      contents
        .trim()
        .split('\n')
        .find((value) => value.startsWith(`${pid} `))
        ?.split(' ')[1]
  )
async function openUpdate(app, label) {
  await until(
    async () => (await entry(app).getAttribute('aria-label')).includes(label),
    `provider update indicator ${label}`
  )
  await until(async () => {
    if (await popover(app).isDisplayed()) return true
    // An opening popover may be mounted before its entrance animation finishes.
    if (!(await popover(app).isExisting())) await entry(app).click()
    return false
  }, 'provider updates popover opened')
}

async function openSettings(app) {
  const { browser } = app
  await browser.$('button[aria-label="Settings"]').click()
  await browser.$('aside[aria-label="Settings pages"]').$('button=Providers').click()
  await browser.$('h1=Providers').waitForDisplayed()
}

async function closeSettings(app) {
  await app.browser.$('button[aria-label="Close settings"]').click()
  await app.browser.$('[role="dialog"].settings-window').waitForExist({ reverse: true })
}
const checks = (app) => app.browser.$('button[aria-label="Check for provider updates"]')
const checkState = (app, enabled) =>
  until(async () => (await checks(app).getAttribute('aria-checked')) === String(enabled), `update checks ${enabled}`)

const turn = (app, index) =>
  until(
    async () => {
      const turns = (await jsonLines(join(app.control, 'peer.jsonl'))).filter((event) => event.stage === 'turn-started')
      return turns[index]
    },
    `scripted Codex Turn ${index + 1}`
  )

const settled = (app, index) =>
  until(
    async () => {
      const rows = await app.browser.$$('[data-turn-status]')
      return rows[index] && (await rows[index].getAttribute('data-turn-status')) === 'completed'
    },
    `completed Turn ${index + 1}`
  )

export const prepareProviderUpdates = (app) => prepare(app)
export const prepareProviderUpdateQuit = (app) => prepare(app, { initial: 'hold', claudeManual: false })
export const prepareProviderUpdateOffline = (app) => prepare(app, { initial: 'offline', both: true })
export const prepareProviderUpdateOutdated = (app) => prepare(app, { initial: 'unchanged', claudeManual: false })

export async function providerUpdates(app, capture) {
  const { browser } = app
  const pending = 'Keep my next message through the installer'
  await app.setup()
  await openUpdate(app, 'Updates available')
  assert.ok(await updateDot(app).isDisplayed())
  assert.match(await popover(app).getText(), /Codex[\s\S]*0\.170\.0/)
  await popover(app).$('button=Update all').waitForDisplayed()
  await popover(app).$('button[aria-label="Copy the Claude Code update command"]').waitForExist()
  await capture('provider-updates-available')
  await browser.keys('Escape')
  await openSettings(app)
  await checkState(app, true)
  assert.match(
    await row(app, 'claude').getText(),
    windows ? /npm install -g --prefix .*@anthropic-ai\/claude-code@latest/ : /brew upgrade --cask claude-code/
  )
  assert.equal(await row(app, 'claude').$('button=Update to 2.1.320').isExisting(), false)
  await capture('provider-updates-manual')
  await capture('provider-updates-all')
  await closeSettings(app)

  await app.send('Let the current turn finish while the installer runs')
  const first = await turn(app, 0)
  assert.equal(await installedVersion(app, first.pid), codex.installed)
  await app.partial()
  const { session: id } = await app.identity()
  await openUpdate(app, 'Updates available')
  await popover(app).$('button=Update all').click()
  await openUpdate(app, 'update failed')
  assert.match(await popover(app).getText(), /Failed to download resource/)
  await popover(app).$('button=Try again').waitForDisplayed()
  await capture('provider-updates-failed')
  await browser.keys('Escape')
  await openSettings(app)
  assert.match(await row(app).$('[aria-label="Installer output"]').getText(), /Failed to download resource/)
  await capture('provider-updates-settings-failed')
  await closeSettings(app)

  await setMode(app, 'hold')
  try {
    await openUpdate(app, 'update failed')
    await popover(app).$('button=Try again').click()
    await openUpdate(app, 'Updating Codex')
    await until(
      async () => (await popover(app).getText()).includes('==> Upgrading codex'),
      'scripted installer progress'
    )
    await capture('provider-updates-updating')
    await browser.keys('Escape')
    await updateNotice(app).waitForDisplayed()
    assert.match(await updateNotice(app).getText(), /Updating Codex to 0\.170\.0/)
    await draft(app).setValue(pending)
    assert.equal(await draft(app).getProperty('readOnly'), false)
    await draft(app).click()
    await browser.keys('Enter')
    assert.equal(await draft(app).getValue(), pending)
    assert.ok(await browser.$('[data-slot="composer"]').$('button[aria-label="Stop the agent"]').isEnabled())
    await app.gate('continue')
    await settled(app, 0)
    await until(
      async () =>
        (await jsonLines(join(app.control, 'peer.jsonl'))).some(
          (event) => event.pid === first.pid && event.stage === 'terminal' && event.value === 'completed'
        ),
      'old-process terminal publication'
    )
    await capture('provider-updates-composer')
    assert.equal(await browser.$('button[aria-label="Send"]').isEnabled(), false)
    assert.equal(await draft(app).getValue(), pending)

    // The other provider can be chosen and launch a real Turn while Codex remains blocked.
    await app.newSession()
    await chooseHarness(browser, 'Claude')
    const claudeWorkspace = join(app.output, 'claude-workspace')
    await mkdir(claudeWorkspace)
    await app.seedProject(claudeWorkspace)
    await app.chooseProject('claude-workspace')
    await until(async () => !(await draft(app).getProperty('readOnly')), 'Claude can send during the Codex update')
    await app.send('A separate provider can work during the Codex update')
    await settled(app, 0)
    assert.ok(await exists(join(modes.get(app), 'claude-code-processes')))
    await browser.$(`[data-session-row-id="${id}"] [role="button"]`).click()
    await updateNotice(app).waitForDisplayed()
    assert.equal(await draft(app).getValue(), pending)
  } finally {
    await setMode(app, 'complete')
  }
  await openUpdate(app, 'Codex updated: 0.170.0')
  await capture('provider-updates-updated')
  await browser.keys('Escape')
  // Updated passes on its own once it has shown for three seconds with the window focused (T3 Code, GEN-146).
  // Claude's release stays offered: Update all ran only the automatic installer.
  await bringToFront(app)
  await until(async () => {
    const label = (await entry(app).isExisting()) ? await entry(app).getAttribute('aria-label') : ''
    return !label.includes('Codex updated') && label.includes('Update available: Claude Code 2.1.320')
  }, 'the Updated notice passes on its own and leaves the Claude release offered')
  await until(
    () => browser.$('button[aria-label="Send"]').isEnabled(),
    'same draft can send after update without setup'
  )
  await browser.$('button[aria-label="Send"]').click()
  const next = await turn(app, 1)
  assert.equal(await installedVersion(app, next.pid), codex.latest)
  await settled(app, 1)
  assert.equal((await app.identity()).session, id)
  const installerRuns = (await jsonLines(join(modes.get(app), 'installer.jsonl'))).filter(
    (call) => call.task === 'upgrade'
  )
  assert.deepEqual(
    installerRuns.map((call) => call.cask),
    ['codex', 'codex']
  )
  app.result.assertions.push(
    'Update all runs only automatic installers. Codex fails with installer output, retries, blocks new text while preserving its draft, lets old-version work finish and Claude start, shows Updated briefly and lets it pass on its own, then runs the next Codex Turn on the new version without setup.'
  )
}

export async function providerUpdateQuit(app) {
  await app.setup()
  let pid
  try {
    await openUpdate(app, 'Update available')
    await popover(app).$('button=Update all').click()
    await installerCall(app, 'upgrade', 'codex')
    await app.browser.keys('Escape')
    if (windows) {
      const close = await hostWindow(app.control, 'close')
      assert.equal(close.requested.close, true)
      pid = close.pid
    } else {
      pid = await requestNativeQuit(app.control, 'shortcut', until)
    }
    await setTimeout(350)
    assert.equal(alive(pid), true, 'Quit leaves the host running while the installer is blocked')
    assert.equal(await exists(join(modes.get(app), 'swapped')), false)
  } finally {
    await setMode(app, 'complete')
  }
  await app.gone()
  await until(() => !alive(pid), 'host exits after the installer releases')
  await app.service.cleanupWdioSession(app.browser)
  app.browser = undefined
  assert.equal(await readFile(join(modes.get(app), 'swapped'), 'utf8'), codex.latest)
  assert.equal(alive(pid), false)
  app.result.assertions.push(
    windows
      ? 'Windows close waits for the installer to complete before exiting.'
      : 'macOS Command-Q reaches the app menu, waits for the installer and exits after the update completes.'
  )
}

export async function providerUpdateOutdated(app, capture) {
  await app.setup()
  await openUpdate(app, 'Update available')
  await popover(app).$('button=Update all').click()
  await openUpdate(app, 'Codex still needs an update')
  assert.match(await popover(app).getText(), /Codex still reports 0\.167\.0 after updating/)
  await popover(app).$('button[aria-label="Copy the Codex update command"]').waitForDisplayed()
  assert.match(await popover(app).getText(), /Update it with its installer:/)
  assert.equal(await exists(join(modes.get(app), 'swapped')), false)
  assert.ok(await installerCall(app, 'upgrade', 'codex'))
  await capture('provider-updates-outdated')
  // ByteBite Code runs this installer, so a still-outdated update can be tried again (GEN-146).
  await popover(app).$('button=Try again').click()
  await until(
    async () =>
      (await jsonLines(join(modes.get(app), 'installer.jsonl'))).filter((call) => call.task === 'upgrade').length === 2,
    'the second installer run'
  )
  await openUpdate(app, 'Codex still needs an update')
  assert.equal(await app.browser.$('*=Could not complete the action').isExisting(), false)
  await popover(app).$('button=Dismiss').click()
  // Dismissing removes only the result; the release the installation still lacks stays offered (T3 Code).
  await until(async () => {
    const label = await entry(app).getAttribute('aria-label')
    return label.includes('Update available') && !label.includes('still needs an update')
  }, 'the dismissed Outdated notice gives way to the still-available release')
  // Here the installer succeeds and the subsequent CLI version check fails.
  await setMode(app, 'unverified')
  await openUpdate(app, 'Update available')
  await popover(app).$('button=Update all').click()
  await openUpdate(app, 'Codex version unverified')
  const result = await popover(app).getText()
  assert.match(result, /installed version could not be verified/)
  assert.doesNotMatch(result, /still reports|Still 0\.167\.0/)
  await capture('provider-updates-unverified')
  await entry(app).click()
  await openSettings(app)
  const card = await row(app).getText()
  assert.match(card, /Codex version unverified/)
  assert.doesNotMatch(card, /still needs an update/)
  await checks(app).click()
  await checkState(app, false)
  await rm(join(modes.get(app), 'version-unavailable'))
  await app.browser.$('section[aria-label="Providers"] header').$('button=Check all').click()
  await until(async () => {
    const text = await row(app).getText()
    return (
      text.includes('Codex still needs an update') && text.includes('0.167.0') && !text.includes('version unverified')
    )
  }, 'the ordinary provider check replaces the unverified version with the installed version')
  await closeSettings(app)
  await openUpdate(app, 'Codex still needs an update')
  assert.match(await popover(app).getText(), /Codex still reports 0\.167\.0 after updating/)
  app.result.assertions.push(
    'A verified old version keeps its retry, dismissal and installer command. Settings and the status bar show an unverified version after a failed check and the verified version after a manual check with automatic update checks off.'
  )
}

export async function providerUpdateOffline(app, capture) {
  await installerCall(app, 'info', 'codex')
  await openSettings(app)
  await checkState(app, true)
  await capture('provider-updates-checks')
  assert.match(await row(app).getText(), /(?:Ready|Checking)/)
  assert.equal(await row(app).$('button*=Update to').isExisting(), false)
  await checks(app).click()
  await checkState(app, false)
  await closeSettings(app)
  await openUpdate(app, 'Automatic checks are off')
  assert.equal(await updateDot(app).isExisting(), false)
  assert.ok(await refresh(app).isEnabled())
  await capture('provider-updates-off')
  const notes = () => app.browser.$('[data-slot="dialog-content"] details[open]')
  await popover(app).$("button=What's New?").click()
  await notes().waitForDisplayed()
  assert.match(await notes().getText(), /Installed/)
  await capture('app-release-history')
  const installed = () => app.browser.$('[data-slot="dialog-content"] details:first-child summary')
  await installed().click()
  await notes().waitForExist({ reverse: true })
  await installed().click()
  await notes().waitForDisplayed()
  await app.browser.keys('Escape')
  await notes().waitForDisplayed({ reverse: true })
  // The acceptance build has no release key. It must never reach GitHub or an installer.
  const popup = popover(app)
  await popup.$('button[aria-label="Check for app updates"]').click()
  await until(async () => (await popup.getText()).includes('Install a release build'), 'app update unavailable')
  assert.equal(await popup.$('button=Beta').isExisting(), false)
  assert.ok(await refresh(app).isEnabled())
  assert.equal(await updateDot(app).isExisting(), false)
  await app.browser.keys('Escape')
  await app.browser.$('button[aria-label="Settings"]').click()
  await app.browser.$('aside[aria-label="Settings pages"]').$('button=General').click()
  const channel = app.browser.$('[aria-label="Update channel"]')
  await channel.$('button=Beta').click()
  await until(async () => (await channel.$('button=Beta').getAttribute('data-state')) === 'on', 'Beta selected')
  await capture('app-update-channel')
  await app.browser.$('button=View changelog').click()
  await notes().waitForDisplayed()
  assert.match(await notes().getText(), /Installed/)
  await capture('app-release-history-settings')
  await app.browser.keys('Escape')
  await notes().waitForDisplayed({ reverse: true })
  await closeSettings(app)
  await app.close()
  await rm(join(modes.get(app), 'installer.jsonl'), { force: true })
  await app.open()
  await app.browser.$('button[aria-label="Settings"]').click()
  await app.browser.$('aside[aria-label="Settings pages"]').$('button=General').click()
  const savedChannel = app.browser.$('[aria-label="Update channel"]')
  await savedChannel.waitForExist()
  assert.equal(await savedChannel.$('button=Beta').getAttribute('data-state'), 'on')
  await savedChannel.$('button=Stable').click()
  await until(
    async () => (await savedChannel.$('button=Stable').getAttribute('data-state')) === 'on',
    'Stable selected'
  )
  await closeSettings(app)
  await openSettings(app)
  await checkState(app, false)
  for (const [id, provider] of [
    ['default', codex],
    ['claude', claude]
  ])
    await until(async () => (await row(app, id).getText()).includes(provider.installed), `${id} installed version`)
  assert.equal(
    (await jsonLines(join(modes.get(app), 'installer.jsonl'))).some((call) => call.task === 'info'),
    false
  )
  await closeSettings(app)
  // Refresh once while automatic checks are disabled, then recover from the offline lookup.
  await openUpdate(app, 'Automatic checks are off')
  await refresh(app).click()
  await openUpdate(app, 'Could not check all providers')
  assert.equal(await updateDot(app).isExisting(), false)
  assert.equal(await popover(app).$('button=Update all').isExisting(), false)
  await capture('provider-updates-unavailable')
  const releases = join(modes.get(app), 'releases.json')
  const available = await readFile(releases, 'utf8')
  await writeFile(
    releases,
    JSON.stringify({
      codex: { ...codex, latest: codex.installed },
      'claude-code@latest': { ...claude, latest: claude.installed }
    })
  )
  await setMode(app, 'complete')
  await refresh(app).click()
  await openUpdate(app, 'No updates found')
  assert.equal(await updateDot(app).isExisting(), false)
  await capture('provider-updates-current')
  // A manual check must bypass the successful lookup's normal one-hour cache too.
  await writeFile(releases, available)
  await refresh(app).click()
  await openUpdate(app, 'Updates available')
  await until(() => refresh(app).isEnabled(), 'manual release check finished')
  assert.ok(await updateDot(app).isDisplayed())
  assert.ok(await popover(app).$('button=Update all').isEnabled())
  const callsAfterRefresh = await jsonLines(join(modes.get(app), 'installer.jsonl'))
  assert.equal(
    callsAfterRefresh.some((call) => call.task === 'upgrade'),
    false
  )
  for (const cask of ['codex', 'claude-code@latest'])
    assert.equal(callsAfterRefresh.filter((call) => call.task === 'info' && call.cask === cask).length, 3)
  await app.browser.keys('Escape')
  await openSettings(app)
  await checkState(app, false)
  // Re-enable checks against two writable installations.
  await checks(app).click()
  await checkState(app, true)
  for (const [id, version] of [
    ['default', codex.latest],
    ['claude', claude.latest]
  ]) {
    await row(app, id).$(`button=Update to ${version}`).waitForDisplayed()
  }
  await app.browser.$('[data-slot="provider-update-all"]').$('button=Update all').click()
  await until(async () => {
    for (const [id, version] of [
      ['default', codex.latest],
      ['claude', claude.latest]
    ]) {
      const text = await row(app, id).getText()
      if (!text.includes(version) || /Updating|Update to|Update available|still needs|failed/i.test(text)) return false
    }
    return true
  }, 'both installations verified')
  const calls = (await jsonLines(join(modes.get(app), 'installer.jsonl'))).filter((call) => call.task === 'upgrade')
  assert.deepEqual(calls.map(({ cask }) => cask).sort(), ['claude-code@latest', 'codex'])
  await closeSettings(app)
  app.result.assertions.push(
    'One Settings click updates and verifies both Codex and Claude @latest exactly once.',
    'Automatic checks stay off across relaunch. Each manual refresh checks both releases once, progressing from offline to current to available without installing anything or enabling automatic checks.'
  )
}
