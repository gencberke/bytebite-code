import { execFileSync } from 'node:child_process'
import assert from 'node:assert/strict'
import { appendFile, mkdir, realpath, writeFile } from 'node:fs/promises'
import { dirname, join } from 'node:path'
import { executableName } from '../../scripts/toolchain.mjs'
import { until } from './codex-app.mjs'
import { readClipboard, readClipboardText, writeClipboard } from './os-clipboard.mjs'

const id = '4f607aed-bc67-4768-86b7-b598d6ed1cd6'
export async function prepareImport(app) {
  app.managedWorkspace = true
  const home = join(app.output, 'codex')
  const project = join(app.output, 'ledger-api')
  const day = join(home, 'sessions', '2026', '12', '11')
  await mkdir(day, { recursive: true })
  await mkdir(project, { recursive: true })
  await mkdir(app.control, { recursive: true })
  const source = join(day, 'rollout-' + id + '.jsonl')
  const records = [
    { type: 'session_meta', payload: { id, cwd: await realpath(project) } },
    { type: 'event_msg', payload: { type: 'user_message', message: 'Review existing code' } },
    {
      type: 'response_item',
      payload: { type: 'message', role: 'assistant', content: [{ type: 'output_text', text: 'Existing reply' }] }
    },
    { type: 'event_msg', payload: { type: 'task_complete' } }
  ]
  await writeFile(source, records.map((record) => JSON.stringify(record)).join('\n'))
  await writeFile(join(app.control, 'conversation-' + id), '')
  await writeFile(join(app.control, 'resume-path'), await realpath(source))
  const claude = join(app.output, 'claude')
  const folder = join(claude, 'projects', '-ledger-api')
  await mkdir(folder, { recursive: true })
  await writeFile(
    join(folder, id + '.jsonl'),
    JSON.stringify({
      type: 'user',
      cwd: await realpath(project),
      sessionId: id,
      message: { content: 'Review Claude notes' }
    })
  )
  app.environment = {
    CODEX_HOME: home,
    CLAUDE_CONFIG_DIR: claude,
    BYTEBITE_CODE_CLAUDE_EXECUTABLE: join(dirname(app.binary), executableName('bytebite-code-scripted-claude')),
    BYTEBITE_CODE_CLAUDE_CONTROL_DIR: app.control,
    BYTEBITE_CODE_CLAUDE_SCENARIO: 'text'
  }
}

export async function externalSessions(app, { shot }) {
  await app.setup()
  await app.seedProject(join(app.output, 'ledger-api'))
  await app.chooseProject('ledger-api')
  await shot(app, 'project-selected')
  const button = (label) => app.browser.$('button=' + label)
  const modelPicker = () => app.browser.$('button[data-model-picker]')
  assert.equal(await button('Set as project default').isExisting(), false)
  await modelPicker().click()
  await button('Set as project default').waitForDisplayed()
  await shot(app, 'set-default', { keepFocus: true })
  await button('Set as project default').click()
  await button('Clear project default').waitForDisplayed()
  await app.browser.keys('Escape')
  await app.browser.$('button[aria-label="New session without a project"]').click()
  const project = () => app.browser.$('[data-slot="headline-project"]').getText()
  await until(async () => (await project()) === 'without a project', 'Recents opens without a project')
  await app.close()
  await app.open()
  await app.setup()
  await until(async () => (await project()) === 'ledger-api', 'last Project restored')
  assert.equal(await button('Clear project default').isExisting(), false)
  await shot(app, 'new-session')
  await modelPicker().click()
  await button('Clear project default').waitForDisplayed()
  await shot(app, 'clear-default', { keepFocus: true })
  await button('Clear project default').click()
  await button('Set as project default').waitForDisplayed()
  await app.browser.keys('Escape')
  await button('Import session').click()
  const dialog = () => app.browser.$('[role="dialog"]')
  await until(async () => (await dialog().getText()).includes('Review Claude notes'), 'Claude history beside Codex')
  const choice = dialog().$('label*=Review existing code').$('[role="checkbox"]')
  await choice.waitForDisplayed()
  assert.equal(await choice.getAttribute('aria-checked'), 'false')
  await choice.click()
  await shot(app, 'review', { keepFocus: true })
  await button('Preview import').click()
  await dialog().$('button=Import session').click()
  await until(async () => (await app.browser.$('body').getText()).includes('Existing reply'), 'imported reply')
  await app.browser.$('button[aria-label="Session details"]').click()
  await button('Copy resume command').waitForDisplayed()
  const labels = process.platform === 'darwin' ? ['resume command'] : ['working folder', 'CODEX_HOME', 'resume command']
  const paths = []
  const previous = readClipboard()
  try {
    for (const label of labels) {
      await button('Copy ' + label).click()
      await until(async () => (await dialog().getText()).includes(`Copied ${label}.`), label + ' copied')
      paths.push(readClipboardText())
    }
  } finally {
    writeClipboard(previous)
  }
  const folder = await realpath(join(app.output, 'ledger-api'))
  const home = await realpath(join(app.output, 'codex'))
  if (process.platform === 'darwin') {
    assert.deepEqual(paths, [`(cd -P '${folder}' && test -d '${home}' && CODEX_HOME='${home}' codex resume ${id})`])
    // The stand-in captures the handoff without launching a real CLI.
    const output = execFileSync(
      '/bin/sh',
      [
        '-c',
        `codex() { printf '%s\\n' "$PWD" "$CODEX_HOME" "$@"; }
` + paths.at(-1)
      ],
      { encoding: 'utf8' }
    )
    assert.deepEqual(output.trimEnd().split('\n'), [folder, home, 'resume', id])
  } else {
    assert.deepEqual(paths, [folder, home, 'codex resume ' + id])
  }
  const stored = (await app.identity()).session
  const history = () => app.browser.$('section[aria-label="Export session"]')
  await button('Check for new messages').click()
  await until(async () => (await history().getText()).includes('No new messages.'), 'initial history check')
  await shot(app, 'export', { keepFocus: true })
  await app.close()
  const more = [
    { type: 'event_msg', payload: { type: 'user_message', message: 'Check the terminal update' } },
    {
      type: 'response_item',
      payload: { type: 'message', role: 'assistant', content: [{ type: 'output_text', text: 'Reply from terminal' }] }
    },
    { type: 'event_msg', payload: { type: 'task_complete' } }
  ]
  await appendFile(
    join(home, 'sessions', '2026', '12', '11', 'rollout-' + id + '.jsonl'),
    '\n' + more.map((row) => JSON.stringify(row)).join('\n')
  )
  await app.open()
  await app.selectSession(stored, { expand: false })
  await app.browser.$('button[aria-label="Session details"]').click()
  await shot(app, 'history-check', { keepFocus: true })
  await button('Check for new messages').waitForDisplayed()
  await button('Check for new messages').click()
  await until(
    async () => (await app.browser.$('body').getText()).includes('Reply from terminal'),
    'terminal reply after restart'
  )
  await shot(app, 'terminal-reply', { keepFocus: true })
  await button('Check for new messages').waitForDisplayed()
  await button('Check for new messages').click()
  await until(async () => (await history().getText()).includes('No new messages.'), 'repeat refresh')
  assert.equal((await app.browser.$$('[data-turn-status]')).length, 2)
  await shot(app, 'updated', { keepFocus: true })
  await app.browser.keys('Escape')
  const field = () => app.browser.$('textarea[aria-label="Message"]')
  await field().click()
  await app.browser.keys('Tab')
  assert.equal(await field().getValue(), '    ')
  await field().clearValue()
  await app.send('Continue reviewing')
  await until(async () => (await app.text()).includes('Codex peer is working.'), 'streamed follow-up')
  await app.browser.$('button[aria-label="Stop the agent"]').click()
  await app.gate('interrupt-terminal')
  await app.browser.$('[data-turn-status="interrupted"]').waitForDisplayed()
  await button('Edit stopped message').click()
  assert.equal(await field().getValue(), 'Continue reviewing')
  await shot(app, 'edit-stopped')
  app.result.assertions.push(
    'Restored the Project and default after relaunch, imported an unselected local Codex conversation, showed its resume command and edited a stopped follow-up.'
  )
}
