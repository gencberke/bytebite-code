import assert from 'node:assert/strict'
import { mkdir, readFile, writeFile, access, realpath, unlink } from 'node:fs/promises'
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
  const shared = join(home, '.agents', 'skills', 'meeting-notes')
  await mkdir(shared, { recursive: true })
  await writeFile(join(shared, 'SKILL.md'), '---\nname: meeting-notes\ndescription: Write up a meeting\n---\n')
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
    await button('Add to 4 harnesses').waitForEnabled()
    await shot(app, 'add')
    await button('Add to 4 harnesses').click()
    await button('Done').waitForEnabled()
    await until(async () => !(await browser.$('[role="dialog"]').getText()).includes('Adding'), 'four additions')
    assert.equal(await browser.$('[role="dialog"] [role="alert"]').isExisting(), false)
    const home = app.environment.HOME
    const files = {
      codex: join(home, '.codex/config.toml'),
      claude: join(home, '.claude/.claude.json'),
      antigravity: join(home, '.gemini/config/mcp_config.json'),
      opencode: join(home, '.config/opencode/opencode.jsonc')
    }
    for (const file of Object.values(files)) assert.match(await readFile(file, 'utf8'), /vercel--bb-[a-f\d]{16}/, file)
    // Claude Code signs in only from a terminal, which the app has for it on macOS and Linux.
    if (process.platform !== 'win32') {
      await named('Sign in to Vercel for Claude Code').click()
      const signInPid = await until(
        async () => Number(await readFile(join(home, '.claude/mcp-login.pid'), 'utf8')),
        'server sign-in'
      )
      await named('Cancel sign-in to Vercel for Claude Code').waitForDisplayed()
      await shot(app, 'sign-in')
      await named('Cancel sign-in to Vercel for Claude Code').click()
      await until(async () => !alive(signInPid), 'cancelled sign-in process', 5000)
      await writeFile(join(home, '.claude/mcp-login-done'), '')
      await named('Sign in to Vercel for Claude Code').click()
      await until(async () => (await browser.$('[role="dialog"]').getText()).includes('Signed in'), 'signed in')
    }
    await button('View details').click()
    await named('Use Vercel in OpenCode').waitForEnabled()
    await shot(app, 'server')
    await named('Use Vercel in OpenCode').click()
    await until(
      async () => /vercel--bb-[^}]*"disabled":\s*true/.test(await readFile(files.opencode, 'utf8')),
      'one harness off'
    )
    await until(
      async () => (await named('Use Vercel in OpenCode').getAttribute('aria-checked')) === 'false',
      'refreshed switch'
    )
    assert.equal(await named('Use Vercel in Codex').getAttribute('aria-checked'), 'true')
    await button('Remove…').waitForEnabled()
    await button('Remove…').click()
    await button('Remove').waitForDisplayed()
    await shot(app, 'remove')
    await button('Remove').click()
    await until(async () => (await screen().getText()).includes('Vercel was removed'), 'removal')
    for (const file of Object.values(files)) assert.doesNotMatch(await readFile(file, 'utf8'), /vercel/, file)
    assert.equal(await readFile(files.codex, 'utf8'), profile)
    await named('Refresh local extensions').waitForEnabled()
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
    for (const [name, harness, path] of [
      ['notes', 'Antigravity', '.gemini/config/mcp_config.json'],
      ['queue', 'OpenCode', '.config/opencode/opencode.jsonc']
    ]) {
      await configured(name).click()
      const access = 'Use ' + name + ' in ' + harness
      await named(access).waitForEnabled()
      await named(access).click()
      const read = () => readFile(join(app.environment.HOME, path), 'utf8')
      await until(async () => /"disabled"\s*:\s*false/.test(await read()), 'enable ' + name)
      assert.ok((await read()).includes(name === 'notes' ? 'fixture-secret' : '// preserve'))
      await named('Back').click()
      await configured('review@local').waitForDisplayed()
    }
    await configured('teamDocs').click()
    await named('Configure teamDocs in ledger-api').click()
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
    await named('Configure teamDocs in ledger-api').waitForDisplayed()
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
  await sharedSkill(app, { shot })
  await librarySkill(app, { shot })
  await agentProposal(app, { shot })
}

/** One Skill folder reaches another harness through a link, and OpenCode hides it with its own rule. */
async function sharedSkill(app, { shot }) {
  const { browser } = app
  const named = (label) => browser.$('button[aria-label="' + label + '"]')
  const home = app.environment.HOME
  const link = join(home, '.claude/skills/meeting-notes')
  const opencode = () => readFile(join(home, '.config/opencode/opencode.jsonc'), 'utf8')
  const checked = (harness) => named('Use meeting-notes in ' + harness).getAttribute('aria-checked')
  await browser.$('textarea[aria-label="Message"]').setValue('')
  await browser.$('button=Extensions').click()
  const configure = browser.$('button[aria-label^="Configure meeting-notes · "]')
  if (!(await configure.isExisting())) await browser.$('[data-slot="extensions"]').$('button*=Installed').click()
  await configure.waitForDisplayed()
  await configure.click()
  await named('Use meeting-notes in Claude Code').waitForEnabled()
  assert.equal(await checked('Codex'), 'true')
  assert.equal(await named('Use meeting-notes in Antigravity').isEnabled(), false)
  await named('Use meeting-notes in Claude Code').click()
  await until(async () => (await checked('Claude Code')) === 'true', 'linked Skill')
  assert.equal(await realpath(link), await realpath(join(home, '.agents/skills/meeting-notes')))
  await named('Use meeting-notes in OpenCode').waitForEnabled()
  await named('Use meeting-notes in OpenCode').click()
  await until(async () => (await checked('OpenCode')) === 'false', 'Skill hidden in OpenCode')
  assert.match(await opencode(), /\/\/ preserve[\s\S]*"effect":"deny"/)
  assert.equal(await checked('Claude Code'), 'true')
  await shot(app, 'skill')
  await named('Use meeting-notes in OpenCode').waitForEnabled()
  await named('Use meeting-notes in OpenCode').click()
  await until(async () => (await checked('OpenCode')) === 'true', 'Skill shown in OpenCode')
  assert.doesNotMatch(await opencode(), /deny/)
  await named('Back').click()
  await browser.$('button[aria-label="Back"]').click()
  await browser.$('textarea[aria-label="Message"]').waitForDisplayed()
}

/** An added folder waits in the library, reaches a harness on request and survives its removal. */
async function librarySkill(app, { shot }) {
  const { browser } = app
  const named = (label) => browser.$('button[aria-label="' + label + '"]')
  const folder = join(app.environment.HOME, 'my-skills', 'house-style')
  const link = join(app.environment.HOME, '.claude/skills/house-style')
  await mkdir(folder, { recursive: true })
  await writeFile(join(folder, 'SKILL.md'), '---\nname: house-style\ndescription: Write in our voice\n---\n')
  await browser.$('button=Extensions').click()
  await browser.$('button=Add').waitForEnabled()
  await browser.$('button=Add').click()
  await browser.$('[role="dialog"] input').setValue('hyperframes')
  await named('Browse HyperFrames Skills').waitForDisplayed()
  await shot(app, 'add-skills')
  await browser.keys('Escape')
  // The system folder dialog is the one step WebDriver cannot reach.
  await browser.execute(async (path) => {
    await window.__TAURI_INTERNALS__.invoke('add_skill_folder', { folder: path })
  }, folder)
  await named('Refresh local extensions').click()
  const configure = browser.$('button[aria-label^="Configure house-style · "]')
  if (!(await configure.isExisting())) await browser.$('[data-slot="extensions"]').$('button*=Installed').click()
  await configure.waitForDisplayed()
  await configure.click()
  const claude = named('Use house-style in Claude Code')
  await claude.waitForEnabled()
  assert.equal(await claude.getAttribute('aria-checked'), 'false')
  await claude.click()
  await until(async () => (await claude.getAttribute('aria-checked')) === 'true', 'library Skill in use')
  assert.equal(await realpath(link), await realpath(folder))
  // OpenCode reads Claude's folder too, but the user did not choose it.
  assert.equal(await named('Use house-style in OpenCode').getAttribute('aria-checked'), 'false')
  await shot(app, 'library-skill')
  await browser.$('button=Remove from library…').waitForEnabled()
  await browser.$('button=Remove from library…').click()
  await browser.$('[role="dialog"]').$('button=Remove').click()
  await browser.$('[role="dialog"]').waitForDisplayed({ reverse: true })
  await access(join(folder, 'SKILL.md'))
  await access(join(link, 'SKILL.md'))
  // Claude Code still uses the folder, so it stays listed after the refresh.
  await until(
    () => browser.$('button[aria-label^="Configure house-style · "]').isDisplayed(),
    'Skill kept by its harness'
  )
  await browser.$('button[aria-label="Back"]').click()
  await browser.$('textarea[aria-label="Message"]').waitForDisplayed()
}

/** An agent proposes through the app's endpoint; only the user's choice reaches a file. */
async function agentProposal(app, { shot }) {
  const { browser } = app
  const button = (label) => browser.$('button=' + label)
  const message = () => browser.$('textarea[aria-label="Message"]')
  const card = () => browser.$('[data-extension-proposal]')
  const codex = join(app.environment.CODEX_HOME, 'config.toml')
  const claude = join(app.environment.HOME, '.claude/.claude.json')
  const propose = async (request, text) => {
    await writeFile(join(app.control, 'propose.json'), JSON.stringify(request))
    await app.send(text)
    await card().waitForDisplayed({ timeout: 30000 })
  }
  const add = {
    action: 'add_server',
    name: 'elevenlabs',
    url: 'https://api.elevenlabs.io/v1/mcp',
    reason: 'I need it to record the voiceover.'
  }
  await message().setValue('')
  await propose(add, 'Add ElevenLabs.')
  await card().$('button=Add').waitForEnabled()
  assert.match(await card().getText(), /Codex wants to add ElevenLabs/)
  await shot(app, 'proposal')
  assert.equal(await readFile(codex, 'utf8'), profile)
  await card().$('[role="checkbox"][aria-label="Claude Code"]').click()
  await card().$('button=Add to 2 harnesses').click()
  await card().$('button=Done').waitForEnabled()
  assert.match(await readFile(codex, 'utf8'), /elevenlabs--bb-/)
  assert.match(await readFile(claude, 'utf8'), /elevenlabs--bb-/)
  await shot(app, 'proposal-added')
  await card().$('button=View in Extensions').click()
  const configure = () => browser.$('button[aria-label^="Configure ElevenLabs · "]')
  await configure().waitForDisplayed()
  await configure().click()
  await until(
    async () => /Added by Codex in “/.test(await browser.$('[data-slot="extensions"]').getText()),
    'the agent that added it'
  )
  await shot(app, 'added-by-agent')
  await button('Ask an agent to change this').click()
  await until(async () => (await message().getValue()) === 'Change how ElevenLabs is set up: ', 'prepared message')
  await shot(app, 'ask-an-agent', { keepFocus: true })
  await message().setValue('')
  await propose({ action: 'remove', name: 'elevenlabs', harnesses: ['codex'] }, 'Remove it from Codex.')
  await card().$('button=Remove').waitForEnabled()
  await shot(app, 'proposal-change')
  const kept = await readFile(codex, 'utf8')
  await card().$('button=Not now').click()
  await card().waitForDisplayed({ reverse: true })
  assert.equal(await readFile(codex, 'utf8'), kept)
}
