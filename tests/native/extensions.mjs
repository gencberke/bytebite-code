import assert from 'node:assert/strict'
import { mkdir, readFile, writeFile, access, unlink } from 'node:fs/promises'
import { executableName } from '../../scripts/toolchain.mjs'
import { dirname, join } from 'node:path'
import { alive, until } from './codex-app.mjs'

const profile = `[plugins."review@local"]
enabled = true
[mcp_servers.linear]
url = "https://mcp.linear.app/mcp"
http_headers = { Authorization = "fixture-secret" }
`

export async function prepareExtensions(app) {
  app.managedWorkspace = true
  const home = join(app.output, 'home')
  const codex = join(home, '.codex')
  const claude = join(home, '.claude')
  const skill = join(app.output, 'ledger-api', '.agents', 'skills', 'release-check')
  for (const path of [codex, claude, skill, app.control]) await mkdir(path, { recursive: true })
  const gemini = join(home, '.gemini/config')
  const packages = join(home, '.config/opencode')
  for (const path of [gemini, packages]) await mkdir(path, { recursive: true })
  await writeFile(
    join(gemini, 'mcp_config.json'),
    JSON.stringify({
      mcpServers: {
        notes: { serverUrl: 'https://example.org/notes', disabled: true, headers: { Authorization: 'fixture-secret' } }
      }
    })
  )
  await writeFile(
    join(packages, 'opencode.jsonc'),
    '// preserve\n{"mcp":{"servers":{"queue":{"type":"remote","url":"https://example.org/queue","disabled":true,},},},}\n'
  )
  await writeFile(join(claude, 'settings.json'), JSON.stringify({ enabledPlugins: { 'tools@team': true } }))
  await writeFile(
    join(app.output, 'ledger-api', '.mcp.json'),
    JSON.stringify({ mcpServers: { teamDocs: { type: 'http', url: 'https://example.org/docs' } } })
  )
  const cached = join(codex, 'plugins/cache/local/review/local')
  const source = join(app.output, 'ledger-api', 'plugins/review')
  const catalog = join(app.output, 'ledger-api', '.agents/plugins')
  for (const path of [cached, source, catalog]) await mkdir(path, { recursive: true })
  await writeFile(join(cached, 'plugin.json'), JSON.stringify({ name: 'review', version: '1.2.0' }))
  await writeFile(join(source, 'plugin.json'), JSON.stringify({ name: 'review', version: '1.3.0' }))
  await writeFile(
    join(catalog, 'marketplace.json'),
    JSON.stringify({
      name: 'local',
      plugins: [{ name: 'review', source: { source: 'local', path: './plugins/review' } }]
    })
  )
  await writeFile(join(codex, 'config.toml'), profile)
  await writeFile(join(skill, 'SKILL.md'), '---\nname: release-check\ndescription: Check a release\n---\n')
  app.environment = {
    XDG_CONFIG_HOME: join(home, '.config'),
    BYTEBITE_CODE_CLAUDE_EXECUTABLE: join(dirname(app.binary), executableName('bytebite-code-scripted-claude')),
    BYTEBITE_CODE_CLAUDE_SCENARIO: 'text',
    BYTEBITE_CODE_CLAUDE_CONTROL_DIR: app.control,
    BYTEBITE_CODE_ANTIGRAVITY_EXECUTABLE: join(
      dirname(app.binary),
      executableName('bytebite-code-scripted-antigravity')
    ),
    BYTEBITE_CODE_ANTIGRAVITY_SCENARIO: 'text',
    BYTEBITE_CODE_ANTIGRAVITY_CONTROL_DIR: app.control,
    BYTEBITE_CODE_OPENCODE_EXECUTABLE: join(dirname(app.binary), executableName('bytebite-code-scripted-opencode')),
    BYTEBITE_CODE_OPENCODE_SCENARIO: 'subagent-stop-question',
    BYTEBITE_CODE_OPENCODE_CONTROL_DIR: app.control,
    HOME: home,
    USERPROFILE: home,
    CODEX_HOME: codex,
    CLAUDE_CONFIG_DIR: claude
  }
}

export async function extensions(app, { shot, openMenu, viewport }) {
  await app.setup()
  await viewport(app.browser, 1320, 864)
  app.result.viewport = await app.browser.execute(() => ({ width: innerWidth, height: innerHeight }))
  const project = join(app.output, 'ledger-api')
  await app.seedProject(project)
  await app.chooseProject('ledger-api')
  const { browser } = app
  const button = (label) => browser.$('button=' + label)
  const named = (label) => browser.$('button[aria-label="' + label + '"]')
  const configured = (name) => browser.$('button[aria-label^="Configure ' + name + ' · "]')
  const message = () => browser.$('textarea[aria-label="Message"]')
  const screen = () => browser.$('[data-slot="extensions"]')
  await message().setValue('Preserve my draft')
  await button('Extensions').click()
  await screen().waitForDisplayed()
  {
    await named('Install Vercel').waitForDisplayed()
    assert.equal(await named('Install Linear').isExisting(), false)
    await shot(app, 'discover')
    await button('Plugin marketplaces').click()
    const catalogFile = join(app.control, 'plugin-list.json')
    const actions = join(app.control, 'plugin-actions.jsonl')
    const publish = (version) =>
      writeFile(
        catalogFile,
        JSON.stringify({
          installed: [],
          available: [
            {
              pluginId: 'lint@team',
              name: 'lint',
              marketplaceName: 'team',
              version,
              source: './plugins/lint',
              description: 'fixture-secret'
            },
            ...Array.from({ length: 42 }, (_, i) => ({
              pluginId: 'task-' + i + '@team',
              source: './plugins/task-' + i,
              version: '1.2.0'
            }))
          ]
        })
      )
    // Cancelling a read must reap the CLI and free the write slot without waiting for its timeout.
    const stall = join(app.control, 'stall-plugin-list')
    await writeFile(stall, '')
    await named('Browse plugins for Claude Code').click()
    const pid = await until(
      async () => Number(await readFile(join(app.control, 'plugin-list.pid'), 'utf8')),
      'catalog process'
    )
    await browser.keys('Escape')
    await browser.$('[role="dialog"]').waitForDisplayed({ reverse: true })
    await until(async () => !alive(pid), 'cancelled catalog process', 5000)
    await unlink(stall)
    await button('Plugin marketplaces').click()
    await publish('1.0.0')
    await named('Browse plugins for Claude Code').click()
    await named('Install lint@team').waitForDisplayed()
    const search = browser.$('input[aria-label="Search plugins"]')
    assert.doesNotMatch(await browser.$('[role="dialog"]').getText(), /fixture-secret/)
    assert.equal(await named('Install task-9@team').isExisting(), false)
    await search.setValue('task-9')
    await named('Install task-9@team').waitForDisplayed()
    await search.setValue('lint')
    await named('Install lint@team').waitForDisplayed()
    await shot(app, 'marketplace')
    await named('Install lint@team').click()
    await button('Confirm install').waitForDisplayed()
    await shot(app, 'review-plugin')
    await publish('1.0.1')
    await button('Confirm install').click()
    await button('Refresh plugins').waitForDisplayed()
    assert.match(await browser.$('[role="dialog"]').getText(), /changed/i)
    await assert.rejects(access(actions))
    await button('Refresh plugins').click()
    await named('Install lint@team').waitForDisplayed()
    await named('Install lint@team').click()
    await button('Confirm install').click()
    await button('Refresh plugins').waitForDisplayed()
    assert.equal(JSON.parse((await readFile(actions, 'utf8')).trim()).command, 'install')
    await writeFile(
      catalogFile,
      JSON.stringify({
        installed: [{ id: 'lint@team', version: '1.0.1', scope: 'user', enabled: true }],
        available: []
      })
    )
    await button('Refresh plugins').click()
    await browser.$('[role="dialog"]').$('button=Installed').waitForDisplayed()
    await browser.$('[role="dialog"]').$('button=Installed').click()
    await named('Check & update lint@team').waitForDisplayed()
    await named('Check & update lint@team').click()
    await button('Confirm check & update').click()
    await button('Refresh plugins').waitForDisplayed()
    assert.deepEqual(
      (await readFile(actions, 'utf8'))
        .trim()
        .split('\n')
        .map((line) => JSON.parse(line).command),
      ['install', 'update']
    )
    await browser.keys('Escape')
    await browser.$('[role="dialog"]').waitForDisplayed({ reverse: true })
    await named('Install Vercel').waitForDisplayed()
    await named('Install Vercel').click()
    await named('Configuration target').waitForDisplayed()
    assert.equal(await button('Add disabled').isEnabled(), false)
    await openMenu(app, 'button[aria-label="Configuration target"]')
    const target = await until(async () => {
      for (const option of await browser.$$('[role="menuitemradio"]')) {
        if ((await option.getText()).includes('ledger-api · Codex')) return option
      }
      return false
    }, 'explicit project target')
    await target.click()
    await button('Add disabled').waitForEnabled()
    await shot(app, 'add')
    await button('Add disabled').click()
    await configured('Vercel').waitForDisplayed()
    const config = join(project, '.codex', 'config.toml')
    const added = await readFile(config, 'utf8')
    assert.match(added, /\[mcp_servers\.vercel--bb-[a-f\d]{16}\]/)
    assert.match(added, /url = "https:\/\/mcp\.vercel\.com"/)
    assert.match(added, /enabled = false/)
    await configured('Vercel').click()
    await named('Enable Vercel').waitForDisplayed()
    await shot(app, 'configuration')
    await named('Enable Vercel').click()
    await button('Apply change').waitForDisplayed()
    await button('Apply change').click()
    await until(async () => (await readFile(config, 'utf8')) === added.replace('false', 'true'), 'native edit')
    await named('Back').click()
    await named('Refresh local extensions').waitForEnabled()
    await named('Refresh local extensions').click()
  }
  await configured('release-check').waitForDisplayed()
  for (const name of ['MCP servers', 'Plugins', 'Skills'])
    assert.equal(
      await screen()
        .$('section[aria-label="' + name + '"]')
        .isDisplayed(),
      true
    )
  for (const filter of ['Project: All projects', 'Harness: All harnesses', 'Type: All types'])
    assert.equal(await named(filter).isDisplayed(), true)
  assert.doesNotMatch(await screen().getText(), /fixture-secret/)
  await shot(app, 'installed')
  const { width, height } = app.result.viewport
  await viewport(browser, 836, 864)
  await shot(app, 'installed-narrow')
  assert.equal(
    await browser.execute(() => {
      const list = document.querySelector('[data-slot="extensions"] > div')
      return list.scrollWidth <= list.clientWidth
    }),
    true
  )
  await viewport(browser, width, height)
  await screen().$('button*=Updates').click()
  await button('Review').waitForDisplayed()
  await button('Review').click()
  assert.match(await screen().getText(), /Cached copy 1.2.0.*Local marketplace 1.3.0/)
  await shot(app, 'updates')
  await writeFile(join(project, 'plugins/review/plugin.json'), JSON.stringify({ name: 'review', version: '1.4.0' }))
  await button('Check local versions').click()
  await until(async () => (await screen().getText()).includes('1.4.0'), 'local offer refresh')
  await screen().$('button*=Installed').click()
  {
    for (const [name, path] of [
      ['notes', '.gemini/config/mcp_config.json'],
      ['queue', '.config/opencode/opencode.jsonc']
    ]) {
      await configured(name).click()
      await named('Enable ' + name).waitForDisplayed()
      await named('Enable ' + name).click()
      await button('Apply change').waitForDisplayed()
      await button('Apply change').click()
      const read = () => readFile(join(app.environment.HOME, path), 'utf8')
      await until(async () => /"disabled"\s*:\s*false/.test(await read()), 'enable ' + name)
      assert.ok((await read()).includes(name === 'notes' ? 'fixture-secret' : '// preserve'))
      await named('Back').click()
      await configured('review@local').waitForDisplayed()
    }
    await configured('teamDocs').click()
    await named('ledger-api · Claude Code: Use Claude rules').waitForDisplayed()
    await openMenu(app, 'button[aria-label="ledger-api · Claude Code: Use Claude rules"]')
    await browser.$('//*[@role="menuitemradio" and normalize-space(.)="Block"]').click()
    await button('Apply change').waitForDisplayed()
    await button('Apply change').click()
    await named('ledger-api · Claude Code: Block').waitForDisplayed()
    assert.deepEqual(
      JSON.parse(await readFile(join(project, '.claude/settings.local.json'), 'utf8')).disabledMcpjsonServers,
      ['teamDocs']
    )
    await shot(app, 'claude-access')
    await named('Back').click()
    await configured('teamDocs').waitForDisplayed()
    assert.match(await configured('teamDocs').getAttribute('aria-label'), /Blocked/)
    await shot(app, 'blocked')
    await configured('review@local').click()
    await named('ledger-api · Codex: Use profile setting').waitForDisplayed()
    await openMenu(app, 'button[aria-label="ledger-api · Codex: Use profile setting"]')
    await browser.$('//*[@role="menuitemradio" and normalize-space(.)="Off"]').click()
    await button('Apply change').waitForDisplayed()
    await button('Apply change').click()
    await named('ledger-api · Codex: Off').waitForDisplayed()
    assert.match(
      await screen().getText(),
      /Off in ledger-api\. This project overrides the profile default\.[\s\S]*Enabled by default/
    )
    assert.equal(await named('Enable review@local').getAttribute('aria-checked'), 'true')
    await shot(app, 'project-access')
    await openMenu(app, 'button[aria-label="ledger-api · Codex: Off"]')
    await browser.$('//*[@role="menuitemradio" and normalize-space(.)="Use profile setting"]').click()
    await button('Apply change').waitForDisplayed()
    await button('Apply change').click()
    await named('ledger-api · Codex: Use profile setting').waitForDisplayed()
    assert.match(await screen().getText(), /On in ledger-api by default\./)
    assert.doesNotMatch(await readFile(join(project, '.codex', 'config.toml'), 'utf8'), /review@local/)
    await named('Back').click()
  }
  await named('Back').click()
  await message().waitForDisplayed()
  assert.equal(await message().getValue(), 'Preserve my draft')
  await message().setValue('/release-check')
  await button('Manage extensions').waitForDisplayed()
  await browser.keys('Enter')
  assert.equal(await message().getValue(), '/release-check')
  await shot(app, 'slash', { keepFocus: true })
  await button('Manage extensions').click()
  await named('Project: ledger-api').waitForDisplayed()
  assert.equal(await named('Harness: Codex').isDisplayed(), true)
  assert.equal(await screen().$('input[aria-label="Search extensions"]').getValue(), 'release-check')
  assert.equal(await configured('Linear').isExisting(), false)
  const missedSkill = 'Codex returned no match for /release-check in this session.'
  assert.ok((await screen().getText()).includes(missedSkill))
  await shot(app, 'filtered')
  {
    await configured('release-check').click()
    await named('Profile defaults · Codex: Use harness rules').waitForDisplayed()
    assert.ok((await screen().getText()).includes(missedSkill))
    await shot(app, 'skill-miss')
    await openMenu(app, 'button[aria-label="Profile defaults · Codex: Use harness rules"]')
    await browser.$('//*[@role="menuitemradio" and normalize-space(.)="Off"]').click()
    await button('Apply change').waitForDisplayed()
    await button('Apply change').click()
    await named('Profile defaults · Codex: Off').waitForDisplayed()
    assert.match(await screen().getText(), /Off for Codex\./)
    await shot(app, 'skill-access')
    assert.match(await readFile(join(app.environment.CODEX_HOME, 'config.toml'), 'utf8'), /release-check[\\/]SKILL\.md/)
    await openMenu(app, 'button[aria-label="Profile defaults · Codex: Off"]')
    await browser.$('//*[@role="menuitemradio" and normalize-space(.)="Use harness rules"]').click()
    await button('Apply change').waitForDisplayed()
    await button('Apply change').click()
    await named('Profile defaults · Codex: Use harness rules').waitForDisplayed()
    await named('Back').click()
  }
  await named('Back').click()
  await until(
    async () => browser.execute(() => document.activeElement?.matches('textarea[aria-label="Message"]')),
    'draft focus'
  )
  assert.equal(await message().getValue(), '/release-check')
  await until(
    async () => (await browser.$('[data-slot="slash-menu-status"]').getText()).includes('No command or Skill matches'),
    'catalog reopened'
  )
  assert.equal(await readFile(join(app.environment.CODEX_HOME, 'config.toml'), 'utf8'), profile)
}
