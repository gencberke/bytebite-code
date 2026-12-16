import assert from 'node:assert/strict'
import { executableName } from '../../scripts/toolchain.mjs'
import { mkdir, readFile, realpath, rename, rm, writeFile } from 'node:fs/promises'
import { dirname, join } from 'node:path'
import { addProfile, closeProviders, openProviders, providerRow } from './provider-profiles.mjs'
import { until } from './codex-app.mjs'

const quote = (value) => `'${value.replaceAll("'", "'\\''")}'`
const claudeHome = (app) => join(app.output, 'claude-check-profile')
const authFailure = (app) => join(app.output, 'claude-auth-failure')
const authJournal = (app) => join(app.output, 'claude-auth-checks')

export async function prepareProviderChecks(app) {
  await mkdir(join(app.output, 'claude-peer'), { recursive: true })
  await mkdir(claudeHome(app), { recursive: true })
  const home = await realpath(claudeHome(app))
  const target = join(dirname(app.binary), executableName('bytebite-code-scripted-claude'))
  const executable = join(app.output, 'claude-check-fixture')
  // The named profile alone observes the controlled signed-out auth result.
  await writeFile(
    executable,
    `#!/bin/sh
# Adding an account also starts auth login. Only auth status is a readiness check.
if [ "$1" = auth ] && [ "$2" = login ]; then
  exit 1
fi
if [ "$1" = auth ] && [ "$2" = status ]; then
  printf '%s\\n' "\${CLAUDE_CONFIG_DIR-}" >> ${quote(authJournal(app))}
  if [ "\${CLAUDE_CONFIG_DIR-}" = ${quote(home)} ] && [ -f ${quote(authFailure(app))} ]; then
    printf '%s\\n' '{"loggedIn":false,"authMethod":"none","apiProvider":"firstParty"}'
    exit 0
  fi
fi
exec ${quote(target)} "$@"
`,
    { mode: 0o755 }
  )
  app.environment = {
    ...app.environment,
    BYTEBITE_CODE_CLAUDE_EXECUTABLE: executable,
    BYTEBITE_CODE_CLAUDE_CONTROL_DIR: join(app.output, 'claude-peer'),
    BYTEBITE_CODE_CLAUDE_SCENARIO: 'resume'
  }
}

async function checksForNamedClaude(app) {
  const home = await realpath(claudeHome(app))
  return (await readFile(authJournal(app), 'utf8')).split('\n').filter((line) => line === home).length
}

export async function providerChecks(app, capture) {
  await openProviders(app)
  await providerRow(app, 'Codex', 'ready')
  await providerRow(app, 'Claude', 'ready')
  // Only the scripted peer moves. No browser, package manager or real provider is launched.
  const executable = join(app.output, 'claude-check-fixture')
  const hidden = `${executable}-hidden`
  await rename(executable, hidden)
  try {
    await app.browser.$('section[aria-label="Providers"] header').$('button=Check all').click()
    const missing = await providerRow(app, 'Claude Code', 'missing')
    const guide = missing.$('a=Install guide')
    assert.equal(await guide.getAttribute('href'), 'https://code.claude.com/docs/en/setup#install-claude-code')
    assert.equal(await guide.getAttribute('target'), '_blank')
    // This driver returns textContent even inside a closed disclosure. Read the disclosure's open state.
    const reason = missing.$('details > p')
    assert.equal(await app.browser.execute((el) => el.closest('details').open, await reason), false)
    await capture('provider-missing')
    await missing.$('summary').click()
    assert.ok(await app.browser.execute((el) => el.closest('details').open, await reason))
    assert.match(await reason.getText(), /Claude Code is not available at .*claude-check-fixture/)
    assert.match(await missing.getText(), /npm install -g @anthropic-ai\/claude-code/)
  } finally {
    await rename(hidden, executable)
  }
  await (await providerRow(app, 'Claude Code', 'missing')).$('button=Check again').click()
  const restored = await providerRow(app, 'Claude Code', 'ready')
  assert.equal(await restored.$('a=Install guide').isExisting(), false)
  const codex = join(app.output, 'codex-check-profile')
  await mkdir(codex, { recursive: true })
  await addProfile(app, { name: 'Isolated Codex', home: codex })
  await providerRow(app, 'Isolated Codex', 'ready')
  await writeFile(authFailure(app), 'signed out')
  await addProfile(app, { name: 'Isolated Claude', home: claudeHome(app), provider: 'Claude' })
  const row = await providerRow(app, 'Isolated Claude', 'signed-out')
  assert.match(await row.getText(), /Not signed in/)
  assert.equal(await row.$('button=Sign in').isDisplayed(), true)
  const reason = row.$('details > p')
  assert.equal(await app.browser.execute((el) => el.closest('details').open, await reason), false)
  await capture('profile-check-failed')
  await row.$('summary').click()
  assert.ok(await app.browser.execute((el) => el.closest('details').open, await reason))
  assert.match(await reason.getText(), /Claude Code is not signed in; sign in from Settings → Providers and retry/)
  const before = await checksForNamedClaude(app)
  assert.equal(before, 1, 'adding the named profile starts a check without a click')
  await rm(authFailure(app))
  await row.$('button=Check again').click()
  await providerRow(app, 'Isolated Claude', 'ready')
  assert.equal(await checksForNamedClaude(app), before + 1)
  await providerRow(app, 'Isolated Codex', 'ready')
  assert.equal(
    (await app.records()).some((entry) => entry.direction === 'out' && entry.message?.method === 'turn/start'),
    false
  )
  await closeProviders(app)
  await app.close()
  await app.open()
  await openProviders(app)
  await providerRow(app, 'Isolated Claude', 'ready')
  await providerRow(app, 'Isolated Codex', 'ready')
  await until(
    async () => (await checksForNamedClaude(app)) === before + 2,
    'named Claude gets one automatic launch check'
  )
  await closeProviders(app)
  app.result.assertions.push(
    'A missing scripted Claude CLI shows the official guide, optional npm command and diagnostic details. Restoring it and checking the row returns it to Ready.',
    'The real Codex and Claude rows check automatically. Adding either profile starts its check without starting work; a named Claude auth failure shows the reason and recovers with a row-scoped retry. Both named profiles check again after Quit and relaunch.'
  )
}
