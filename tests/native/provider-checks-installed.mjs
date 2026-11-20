import assert from 'node:assert/strict'
import { constants } from 'node:fs'
import { access, mkdir, readFile } from 'node:fs/promises'
import { homedir } from 'node:os'
import { isAbsolute, join } from 'node:path'
import { DatabaseSync } from 'node:sqlite'
import { CodexApp, until } from './codex-app.mjs'
import { chooseProvider, closeProviders, openProviders } from './provider-profiles.mjs'
import { inspect } from './durable-history.mjs'

export class InstalledProviderChecksApp extends CodexApp {
  constructor(service, binary, run, id, scenario) {
    super(service, binary, run, id, scenario, true)
    // This check needs the installed account context but never records its wire response.
    this.traceCodex = false
  }
}

export async function prepareInstalledProviderChecks(app) {
  const codex = process.env.SPHYRNA_INSTALLED_CODEX ?? join(homedir(), '.local', 'bin', 'codex')
  const claude = process.env.SPHYRNA_INSTALLED_CLAUDE ?? '/opt/homebrew/bin/claude'
  for (const [name, executable] of [
    ['Codex', codex],
    ['Claude', claude]
  ]) {
    assert.ok(isAbsolute(executable), `Use an absolute path for installed ${name}`)
    await access(executable, constants.X_OK)
  }
  app.environment = { SPHYRNA_CODEX_EXECUTABLE: codex, SPHYRNA_CLAUDE_EXECUTABLE: claude }
  // Seed only the disposable acceptance store so startup performs availability checks
  // without asking the installed package managers about new releases.
  const schema = await readFile(new URL('../fixtures/paged-history/settled-v6.sql', import.meta.url), 'utf8')
  await mkdir(app.dataDir, { recursive: true })
  const db = new DatabaseSync(join(app.dataDir, 'history.sqlite3'), { enableForeignKeyConstraints: false })
  try {
    db.exec(schema)
    db.exec(`BEGIN;
      DELETE FROM requests;
      DELETE FROM items;
      DELETE FROM turns;
      DELETE FROM sessions;
      DELETE FROM projects;
      DELETE FROM receipts;
      DELETE FROM owned_runtimes;
      DELETE FROM settings;
      UPDATE metadata SET sequence = 0;
      INSERT INTO settings VALUES ('providers.checkForUpdates', 'false');
      COMMIT;`)
  } finally {
    db.close()
  }
}

export async function installedProviderChecks(app) {
  await openProviders(app)
  assert.equal(
    await app.browser.$('button[aria-label="Check for provider updates"]').getAttribute('aria-checked'),
    'false'
  )
  const checks = [
    ['default', 'Codex'],
    ['claude', 'Claude']
  ]
  const installed = []
  for (const [id, name] of checks) {
    const row = () => app.browser.$(`[data-provider-instance="${id}"]`)
    const status = await until(
      async () => {
        const value = await row().getAttribute('data-provider-status')
        return value !== 'checking' && value !== 'unchecked' && value
      },
      `installed ${name} passive check settles`,
      45000
    )
    const detail = await row().getText()
    assert.ok(['ready', 'unsupported'].includes(status), `Installed ${name} unavailable: ${detail}`)
    const versionText = await row().$('span.tabular-nums').getText()
    const version = /^\d+\.\d+\.\d+\b/.exec(versionText)?.[0]
    assert.ok(version, `Missing installed ${name} version`)
    installed.push({ name, status, version })
  }
  app.result.installedProviders = installed
  await app.capture('installed-provider-launch-checks')
  await closeProviders(app)

  for (const [, name] of checks) {
    const { browser } = app
    await chooseProvider(app, name)
    await app.connectionDetails()
    await browser.$('input[aria-label="Workspace path"]').setValue(app.workspace)
    await app.checkCodex()
    await until(
      async () =>
        (await browser.$(`button[aria-label="Model and options, ${name}"]`).isExisting()) &&
        !(await browser.$('textarea[aria-label="Message"]').getProperty('readOnly')),
      `installed ${name} is ready in the disposable workspace`,
      45000
    )
  }
  assert.deepEqual(inspect(app).history.sessions, [], 'availability and workspace checks did not start a Session')
  app.result.assertions.push(
    'Both installed CLIs settled their passive checks and passed workspace readiness in the real app. No model prompt was sent and no Session or Turn was created.'
  )
}
