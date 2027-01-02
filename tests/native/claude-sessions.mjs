import { chooseMode } from './work-modes.mjs'
import assert from 'node:assert/strict'
import { readFile, writeFile, access } from 'node:fs/promises'
import { join } from 'node:path'
import { installedClaudeBackgroundContinuation } from './background-tasks.mjs'
import { imageBase64, pastePhoto } from './attachments.mjs'
import { ClaudeApp } from './claude-app.mjs'
import {
  showModelList,
  until,
  alive,
  showChanges,
  modelPickerSelector,
  waitForHistoryContent,
  steerKeys
} from './codex-app.mjs'
import { inspect, captureStore } from './durable-history.mjs'
import { clearRead, gateRead, releaseRead } from './history-read-retry.mjs'
import { enqueue } from './queued-work.mjs'
import { sendWithSkill, slashRows, writeProjectSkill } from './slash-menu.mjs'

const exists = (path) =>
  access(path).then(
    () => true,
    () => false
  )
const requests = async (app) =>
  (await app.records()).filter((r) => r.direction === 'in' && r.message.type === 'control_request')
const userMessages = async (app) =>
  (await app.records()).filter((r) => r.direction === 'out' && r.message.type === 'user')

const answersTo = async (app, requestId) =>
  (await app.records()).filter((r) => r.direction === 'out' && r.message.response?.request_id === requestId)

async function stopAndWaitForInterrupt(app) {
  await app.browser.$('button[aria-label="Stop the agent"]').click()
  await until(
    async () => (await app.records()).some((r) => r.direction === 'out' && r.message.request?.subtype === 'interrupt'),
    'interrupt sent'
  )
}

async function nativeInterrupt(app) {
  const wire = await app.records()
  const sent = wire.findIndex((r) => r.direction === 'out' && r.message.request?.subtype === 'interrupt')
  assert.ok(sent >= 0, 'interrupt sent over the native protocol')
  const id = wire[sent].message.request_id
  assert.ok(
    wire
      .slice(sent + 1)
      .some(
        (r) => r.direction === 'in' && r.message.response?.request_id === id && r.message.response.subtype === 'success'
      ),
    'native interrupt receipt observed'
  )
  assert.ok(
    wire.slice(sent + 1).some((r) => r.direction === 'in' && r.message.type === 'result'),
    'native terminal result observed before cleanup'
  )
}

async function answerApprovals(app, expected) {
  await until(
    async () => {
      const card = app.browser.$('[aria-label="Approval request"]')
      if (await card.isDisplayed()) {
        await app.capture(`approval-${(await requests(app)).length}`)
        await app.choose('Allow once')
      }
      return ['completed', 'failed', 'interrupted'].includes(await app.state())
    },
    'Claude work with one-time approvals',
    180000
  )
  await app.terminal(expected)
}

async function waitForFollowUp(app, count) {
  const turn = await until(() => {
    const session = inspect(app).history.sessions[0]
    return session.turns.length === count ? session.turns.at(-1) : undefined
  }, `Claude Turn ${count} saved`)
  // A send already takes the reader to the latest Turn.
  await until(
    () =>
      app.browser.execute((id) => {
        const turns = document.querySelectorAll('[data-slot="history-scroll"] [data-turn-id]')
        return turns[turns.length - 1]?.getAttribute('data-turn-id') === id
      }, turn.id),
    `Claude Turn ${count} is the last one shown`
  )
}

async function captureFixtures(app, fixtures) {
  const origin = await app.browser.getUrl()
  for (const [file, state, name, open] of fixtures) {
    await app.browser.url(
      new URL(`/fixtures.html?file=components/${file}&state=${state}&bare=1&motion=reduced`, origin).href
    )
    await app.browser.$('[data-fixture-root]').waitForExist()
    if (open) await app.browser.$(open).click()
    await app.appearance(name)
  }
  await app.browser.url(origin)
  await app.browser.$('[data-engine-ready="true"]').waitForExist()
}

// Scripted cases name the external Claude peer scenario they run against.
const scripted = {
  CS1: 'text',
  CS2: 'approval',
  CS3: 'approval',
  CS4: 'question',
  CS5: 'interrupt',
  CS6: 'mcp-approval',
  CS7: 'approval',
  CS8: 'descendant',
  CS9: 'approval-cancel',
  'CS10-background-continuation': 'text',
  'CS11-skill': 'text',
  'CS11-subagent-limit': 'usage-limit',
  'CS11-subagents': 'subagents',
  'CS12-hosted': 'result-only',
  'CS12-hosted-shell': 'result-only',
  'CS13-steer': 'steer',
  'CS14-late-steer': 'steer'
}

export async function runClaudeAcceptance({ service, binary, run, only, live }) {
  const cases = live ? ['CL1', 'CL2', 'CL3', 'CL4', 'CL5', 'CL6', 'CL7-background-continuation'] : Object.keys(scripted)
  assert.ok(!only || cases.includes(only), `Unknown Claude case ${only}`)
  const results = []
  const failures = []
  for (const id of cases) {
    if (only && only !== id) continue
    const app = new ClaudeApp(service, binary, run, id, scripted[id] ?? 'text', live)
    try {
      await app.run(async () => {
        await app.setup()
        if (id === 'CS14-late-steer') {
          await writeFile(join(app.control, 'steer-mode'), 'late')
          await app.gate('steer-continues')
          await app.send('Run the long command')
          const composer = app.browser.$('textarea[aria-label="Message"]')
          await until(
            async () => (await app.state()) === 'working' && !(await composer.getProperty('readOnly')),
            'Claude Turn working and the composer open'
          )
          const guidance = 'Also check the tests.'
          await pastePhoto(app, 'late.png')
          await enqueue(app, guidance, 1)
          const steer = app.browser.$('[data-slot="queued-messages"]').$('button=Steer')
          await until(() => steer.isEnabled(), 'Claude accepts steering')
          await steer.click()
          await until(async () => {
            const turns = await app.browser.$$('[data-turn-status]')
            return turns.length === 2 && (await turns[1].getAttribute('data-turn-status')) === 'completed'
          }, 'the steer has a separate completed Turn')
          await waitForHistoryContent(app.browser)
          await app.appearance('separate-replies')
          await app.terminal('completed')
          const saved = inspect(app).history.sessions[0]
          assert.deepEqual(
            saved.turns.map((turn) => turn.status),
            ['completed', 'completed']
          )
          assert.equal(saved.queue.entries.length, 0)
          assert.deepEqual(
            (await userMessages(app)).map((r) => r.message.priority ?? 'normal'),
            ['normal', 'next']
          )
          await waitForHistoryContent(app.browser)
          const turns = await app.browser.$$('[data-turn-status]')
          assert.equal(turns.length, 2)
          assert.equal((await app.browser.$$('[data-slot="user-message"]')).length, 2)
          assert.match(await turns[0].getText(), /Hello, world\./)
          assert.equal(await turns[1].$('[data-slot="user-message"] [data-slot="chat-markdown"]').getText(), guidance)
          assert.ok(!(await turns[0].getText()).includes(guidance))
          assert.match(await turns[1].getText(), /Checked the tests too\./)
          await captureFixtures(app, [['session-timeline/session-turn', 'settledFolded', 'fixture-settled']])
          await app.selectSession(saved.id, { expand: false })
          await until(async () => (await app.browser.$$('[data-turn-status]')).length === 2, 'both Turns on reload')
          await waitForHistoryContent(app.browser)
          const restored = await app.browser.$$('[data-turn-status]')
          await restored[1].$('button[aria-label="Inspect late.png"]').waitForDisplayed()
          assert.equal(await restored[0].$('button[aria-label="Inspect late.png"]').isExisting(), false)
          assert.match(await restored[0].getText(), /Hello, world\./)
          assert.match(await restored[1].getText(), /Also check the tests\.[\s\S]*Checked the tests too\./)
          assert.equal((await userMessages(app)).length, 2, 'reloading does not send any input')
          app.result.assertions.push(
            'Claude started the queued steer after its result. Two Turns keep their replies with one native steer and no resend.'
          )
        } else if (id === 'CS13-steer') {
          // D-83: the user's guidance enters the working Turn as a `next` frame. The scripted
          // peer runs a long command until it arrives, takes it in when the command ends and
          // then finishes the same Turn.
          await app.send('Run the long command')
          const composer = app.browser.$('textarea[aria-label="Message"]')
          // The message box is read-only for a moment while the first Send settles.
          await until(
            async () => (await app.state()) === 'working' && !(await composer.getProperty('readOnly')),
            'Claude Turn working and the composer open'
          )
          await enqueue(app, 'Queue while Claude works', 1)
          const queue = app.browser.$('[data-slot="queued-messages"]')
          await until(() => queue.$('button=Steer').isEnabled(), 'Claude is ready to steer the working Turn')
          await queue.$('button[aria-label="Delete queued message"]').click()
          await until(async () => !(await queue.isExisting()), 'queued Claude message removed')
          const guidance = 'Limit the work to the current file'
          await pastePhoto(app, 'working.png')
          await composer.setValue(guidance)
          await app.browser.keys(steerKeys)
          // The peer ends the Turn as soon as it has read the guidance, and a settled Turn folds
          // its work: `terminal` opens it again.
          await app.terminal('completed')
          await until(async () => {
            for (const message of await app.browser.$$('[data-slot="turn-work"] [data-steer-status="applied"]'))
              if ((await message.isDisplayed()) && (await message.getText()).includes(guidance)) return true
            return false
          }, 'the guidance shows applied inside the steered Turn')
          assert.equal(await composer.getValue(), '', 'admitted steering clears the submitted draft')
          await app.capture('steer-applied')
          // `next` waits for the running tool; `now` would interrupt it.
          const steers = (await userMessages(app)).filter((r) => r.message.priority === 'next')
          assert.equal(steers.length, 1, 'one steer reached Claude')
          const steer = steers[0].message
          assert.deepEqual(steer.message.content[0], { type: 'text', text: guidance })
          assert.deepEqual(steer.message.content[2], {
            type: 'image',
            source: { type: 'base64', media_type: 'image/png', data: imageBase64 }
          })
          assert.equal('isSynthetic' in steer || 'client_composed' in steer, false, "the user's own words")
          const saved = inspect(app).history.sessions[0]
          assert.equal(saved.turns.length, 1, 'steering never starts a new Turn')
          assert.equal(saved.turns[0].status, 'completed')
          assert.equal(saved.queue.entries.length, 0)
          app.result.assertions.push(
            'With Claude at work, Mod+Enter steered the draft into the running Turn: Claude received it as a next-priority user message, the guidance showed applied inside that Turn, and the one Turn completed'
          )
        } else if (id === 'CS12-hosted-shell') {
          await app.gate('hosted-tool')
          await app.gate('hosted-tool-variants')
          await app.send('Check the capital and run the check.')
          await app.terminal('completed')
          const calls = inspect(app).history.sessions[0].items.filter((item) => item.work)
          assert.equal(calls.length, 7)
          assert.equal(calls[5].work.status, 'failed')
          assert.doesNotMatch(JSON.stringify(calls), /hidden shell signature/)
          const rows = await app.browser.$$('[data-slot="tool-line"]')
          assert.equal(rows.length, 7)
          const shell = rows[5]
          assert.match(await shell.getText(), /Tried to run\s*echo "Running check"/)
          await shell.$('button[aria-expanded="false"]').click()
          await waitForHistoryContent(app.browser)
          assert.equal(await shell.$('pre').getProperty('textContent'), '  echo "Running check"\nexit 7\n')
          assert.match(await shell.getText(), /Exit code: 7\s+Running check\s+Check failed/)
          await app.appearance('hosted-shell')
          await captureFixtures(app, [['session-timeline/tool-run', 'hostedShell', 'fixture-hosted-shell']])
          app.result.assertions.push(
            'A hosted shell keeps quotes, indentation, both lines, final newline and failed exit.'
          )
        } else if (id === 'CS12-hosted') {
          await app.gate('hosted-tool')
          await app.send('Check the capital of France.')
          await app.terminal('completed')
          const session = inspect(app).history.sessions[0]
          const calls = session.items.filter((item) => item.work)
          assert.deepEqual(
            calls.map((item) => item.work.status),
            ['succeeded', 'succeeded', 'failed', 'succeeded']
          )
          assert.doesNotMatch(JSON.stringify(calls), /hidden search data|hidden advisor signature|Unrelated/)
          const rows = await app.browser.$$('[data-slot="tool-line"]')
          assert.equal(rows.length, 4, 'the hosted calls and the client call each have one row')
          assert.match(await rows[0].getText(), /advisor/)
          assert.match(await rows[2].getText(), /Tried to use\s*advisor/)
          assert.match(await rows[3].getText(), /records/)
          const search = rows[1]
          assert.match(await search.getText(), /Capital of France/)
          await search.$('button[aria-expanded="false"]').click()
          await waitForHistoryContent(app.browser)
          assert.equal(await search.$('pre[aria-label="Tool input"]').getText(), '{"query":"Capital of France"}')
          assert.match(await search.getText(), /https:\/\/example\.com\/paris/)
          assert.match(await app.text(), /Checked\./)
          await app.appearance('hosted-tool-details')
          await captureFixtures(app, [
            ['session-timeline/tool-run', 'hostedToolDetails', 'fixture-hosted-tool-details']
          ])
          app.result.assertions.push(
            'Each hosted result updated its own call, the failed advisor did not fail the Turn, and the search disclosed its input and source without opaque metadata'
          )
        } else if (id === 'CS11-skill') {
          // GEN-75: Claude's own list, with its project Skill folder marking a Skill, without the
          // names the composer already controls; the Skill starts the message's last text block.
          await writeProjectSkill(app.workspace, '.claude/skills')
          const tokens = await slashRows(app, '/', '/fixture-review')
          assert.ok(tokens.includes('/context'), 'a built-in command is offered at the draft start')
          assert.ok(!tokens.includes('/model'), 'a name the model picker controls is hidden')
          await app.capture('claude-menu')
          // Typed by hand, a hidden name is refused at Send and the draft stays.
          await app.browser.keys('Escape')
          await app.browser.$('textarea[aria-label="Message"]').setValue('/model haiku')
          await app.browser.$('button[aria-label="Send"]').click()
          await until(
            async () =>
              (await app.browser.$('body').getText()).includes("Choose the model in the composer's model picker."),
            'the hidden command is refused with the control to use'
          )
          assert.equal(await app.browser.$('textarea[aria-label="Message"]').getValue(), '/model haiku')
          assert.equal((await userMessages(app)).length, 0, 'nothing reached Claude')
          await sendWithSkill(app, 'fixture-review', 'focus on errors', 'claude-skill')
          await app.terminal('completed')
          const [sent] = await userMessages(app)
          assert.deepEqual(sent.message.message.content, [{ type: 'text', text: '/fixture-review focus on errors' }])
          app.result.assertions.push(
            "The menu listed Claude's project Skill and built-in command without /model; /model typed by hand was refused at Send with the picker named and the draft kept; the chosen Skill reached Claude as the last text block /fixture-review focus on errors"
          )
        } else if (id === 'CS10-background-continuation') {
          for (const gate of ['background-tasks', 'wake-background', 'wake-approval']) await app.gate(gate)
          await app.send('Start the fixture background command.')
          await app.terminal('completed')
          const { session } = await app.identity()
          await app.gate('finish-background')
          const wake = app.browser.$('[data-turn-origin="provider"]')
          await wake.waitForExist({ timeout: 15000 })
          await app.approval()
          assert.equal(await wake.getAttribute('data-session-id'), session)
          assert.equal(await wake.$('[data-slot="user-message"]').isExisting(), false)
          const endLine = wake.$('[data-slot="background-task-end-line"]')
          await endLine.waitForDisplayed()
          assert.match(await endLine.getText(), /Fixture background command/)
          const turn = await wake.getAttribute('data-turn-id')
          await app.capture('provider-origin-approval')
          await app.choose('Allow once')
          await until(
            async () => (await wake.getAttribute('data-turn-status')) === 'completed',
            'Claude continuation completed'
          )
          await app.reload()
          await app.selectSession(session, { expand: false })
          // The reload replaced every node, so look the Turn up again: the Windows embedded
          // driver reads a node from the replaced page as null instead of failing as stale.
          const restored = app.browser.$('[data-turn-origin="provider"]')
          await until(async () => (await restored.getAttribute('data-turn-id')) === turn, 'same provider Turn restored')
          assert.equal((await app.browser.$$('[data-turn-origin="provider"]')).length, 1)
          assert.equal((await userMessages(app)).length, 1)
          assert.equal(await restored.$('[data-slot="user-message"]').isExisting(), false)
          const restoredEndLine = restored.$('[data-slot="background-task-end-line"]')
          await restoredEndLine.waitForDisplayed()
          assert.match(await restoredEndLine.getText(), /Fixture background command/)
          await app.capture('provider-origin-settled')
          await captureFixtures(app, [
            ['session-timeline/background-task', 'providerOriginSettled', 'design-provider-origin']
          ])
          app.result.assertions.push(
            'Claude initiated the second Turn itself. Its request was answerable and its task notice returned once after reloading, without a user bubble.'
          )
        } else if (id === 'CS1') {
          await app.selectProvider('Codex')
          await until(
            async () => await app.browser.$('button[aria-label="Model and options, Codex"]').isExisting(),
            'Codex catalog restored'
          )
          await app.selectProvider('Claude')
          await until(
            async () => !(await app.browser.$('textarea[aria-label="Message"]').getProperty('readOnly')),
            'Claude ready again',
            45000
          )
          await app.appearance('claude-draft')
          await app.send('Read fixture.txt and reply briefly.')
          await app.terminal('completed')
          assert.equal(inspect(app).history.sessions[0].providerInstance, 'claude')
          assert.equal(inspect(app).history.sessions[0].provider, 'Claude')
          const row = app.browser.$(`[data-session-row-id="${inspect(app).history.sessions[0].id}"]`)
          // Back on Claude, the draft restores the model last used with it in setup (GEN-190).
          assert.ok(await row.$('[data-slot="provider-mark"][title="Claude"]').isDisplayed())
          assert.doesNotMatch(await row.getText(), /Haiku 5\.5|Scripted Codex model/)
          app.result.assertions.push(
            'Provider picker switches actual engine drafts; first Session is stored against Claude'
          )
          const first = inspect(app).history.sessions[0]
          const model = app.browser.$('button[aria-label="Model and options, Claude"]')
          assert.match(await model.getText(), /Haiku 5\.5/)
          await model.click()
          const effort = app.browser.$('[role="slider"][aria-label="Effort"]')
          await effort.waitForDisplayed()
          await app.appearance('session-effort-and-sidebar')
          await effort.click()
          const current = () => inspect(app).history.sessions[0]
          for (const [key, name] of [
            ['Home', 'Low'],
            ['ArrowRight', 'Medium'],
            ['ArrowRight', 'High']
          ]) {
            await app.browser.keys(key)
            await until(async () => (await effort.getAttribute('aria-valuetext')) === name, `Claude ${name} effort`)
          }
          await app.browser.keys('Escape')
          assert.deepEqual(current().nextModelSelection, { provider: 'Claude', model: 'haiku', effort: 'high' })
          await app.send('Continue in Haiku with high effort.')
          await until(() => current().turns.length === 2, 'Claude follow-up recorded')
          await until(async () => (await app.browser.$$('[data-turn-status]')).length === 2, 'Claude follow-up shown')
          await app.terminal('completed')
          assert.deepEqual(current().turns[0].modelSelection, first.turns[0].modelSelection)
          assert.deepEqual(current().turns[1].modelSelection, current().nextModelSelection)
          const wire = await app.records()
          const launches = wire.filter(
            (record) =>
              record.direction === 'spawn' &&
              ['--session-id', '--resume'].some((flag) => record.message.args.includes(flag))
          )
          assert.equal(launches.length, 1, 'both Turns share one Claude process')
          const followUp = wire.findLastIndex((r) => r.direction === 'out' && r.message.type === 'user')
          const change = wire.findIndex(
            (r) => r.direction === 'out' && r.message.request?.subtype === 'apply_flag_settings'
          )
          assert.ok(change >= 0 && change < followUp)
          assert.equal(wire[change].message.request.settings.effortLevel, 'high')
          assert.ok(
            wire
              .slice(change + 1, followUp)
              .some(
                (r) =>
                  r.direction === 'in' &&
                  r.message.response?.request_id === wire[change].message.request_id &&
                  r.message.response.subtype === 'success'
              ),
            'Claude acknowledges the live effort before the prompt'
          )
          assert.equal(current().providerConversationReference, first.providerConversationReference)
          app.result.assertions.push('Saved Claude effort is acknowledged on the live CLI before the follow-up')
          await app.newSession()
          await app.browser.$(modelPickerSelector).click()
          await app.browser.$('[role="group"][aria-label="Harness"]').waitForDisplayed()
          await showModelList(app.browser)
          await app.appearance('provider-picker')
          await app.browser.keys('Escape')
          await app.browser.setWindowSize(760, 850)
          await app.appearance('claude-draft-narrow')
          await app.browser.setWindowSize(1280, 850)
          await captureFixtures(app, [
            ['composer/composer', 'effortPanelOpen', 'fixture-session-effort'],
            ['session-list/session-row', 'readUnreadAndStates', 'fixture-sidebar-rows'],
            ['new-session/new-session', 'providerPickerOpen', 'fixture-provider-picker'],
            ['new-session/new-session', 'gitProjectReady', 'fixture-claude-draft']
          ])
        } else if (id === 'CS2' || id === 'CS3') {
          // The scripted peer asks to Write approved.txt and writes it only when allowed.
          const allow = id === 'CS2'
          const target = join(app.workspace, 'approved.txt')
          await app.send('Write approved.txt in this workspace.')
          const approval = await app.approval()
          assert.match(approval, /Allow edit\?/)
          assert.match(approval, /approved\.txt/, 'approval card names the target before the answer')
          assert.doesNotMatch(approval, /Needs access to:\s*Once/)
          assert.equal(await exists(target), false, 'nothing written before the answer')
          if (allow) await app.appearance('file-approval')
          const request = (await requests(app)).at(-1).message
          assert.equal(request.request.subtype, 'can_use_tool')
          await app.choose(allow ? 'Allow once' : 'Decline')
          await app.terminal('completed')
          const response = (await app.records()).find(
            (r) => r.direction === 'out' && r.message.response?.request_id === request.request_id
          )
          assert.equal(response?.message.response.response.behavior, allow ? 'allow' : 'deny')
          assert.equal(await exists(target), allow, allow ? 'allowed tool ran' : 'denied tool did not run')
          if (allow) assert.equal(await readFile(target, 'utf8'), 'approved\n')
          assert.equal(await app.browser.$('[aria-label="Approval request"]').isExisting(), false)
          const receipt = await app.browser.$('[data-slot="request-receipt"]').getText()
          assert.match(receipt, allow ? /Allow once/ : /Decline/)
          assert.match(receipt, /Resolved/)
          const work = (await app.browser.$$('[data-slot="tool-run"]').map((run) => run.getText())).join('\n')
          if (allow) {
            assert.doesNotMatch(work, /declined|Did not/)
            assert.match(work, /Edited 1 file/, 'the Write call reads as an edit, not "Used 1 tool"')
          } else {
            assert.match(work, /declined|Did not/)
            assert.match(work, /Did not edit 1 file/, 'a declined Write is not counted as an edit')
            assert.doesNotMatch(work, /failed/i)
          }
          const saved = inspect(app).history.sessions[0]
          assert.equal(saved.turns.at(-1).status, 'completed')
          const tool = saved.items.find((item) => item.work)
          assert.equal(tool?.work.status, allow ? 'succeeded' : 'declined')
          assert.equal(saved.requests.length, 1)
          assert.equal(saved.requests[0].status, 'resolved')
          assert.equal(saved.requests[0].selectedOption, allow ? 'allow' : 'deny')
          app.result.receipt = receipt
          app.result.assertions.push(
            'The approval card named approved.txt before the answer',
            allow
              ? 'Allow once reached the scripted provider; the tool wrote its file; resolved receipt and succeeded work shown and saved'
              : 'Decline reached the scripted provider; no file written; resolved receipt and declined work shown and saved'
          )
          if (allow) {
            await captureFixtures(app, [['session-requests/approval-card', 'fileEdit', 'fixture-file-approval']])
          } else {
            await app.appearance('declined-tool-run')
            await captureFixtures(app, [['session-timeline/tool-run', 'declined', 'fixture-declined-tool-run']])
          }
        } else if (id === 'CS6') {
          const choices = [
            ['Allow once', { action: 'accept', content: { approval: 'allow_once', persist: false } }],
            ['Decline', { action: 'decline' }]
          ]
          for (const [index, [label]] of choices.entries()) {
            await app.send('Ask for one-time calendar access.')
            await until(async () => (await app.browser.$$('[data-turn-status]')).length === index + 1, 'MCP Turn shown')
            const shown = await app.approval()
            assert.match(shown, /MCP approval/)
            assert.match(shown, /Allow Claude to use Calendar\?/)
            assert.match(shown, /calendar-tools/)
            assert.deepEqual(
              await app.browser
                .$('[aria-label="Approval request"]')
                .$$('button[aria-label]')
                .map((b) => b.getText()),
              ['Allow once', 'Decline', 'Cancel']
            )
            if (index === 0) await app.appearance('claude-mcp-approval')
            await app.choose(label)
            await app.terminal('completed')
            assert.equal(await app.browser.$('[aria-label="Approval request"]').isExisting(), false)
            const receipts = await app.browser.$$('[data-slot="request-receipt"]').map((receipt) => receipt.getText())
            assert.ok(receipts.some((receipt) => receipt.includes(label) && receipt.includes('Resolved')))
          }
          const answers = (await app.records())
            .filter((r) => r.direction === 'out' && r.message.type === 'control_response')
            .map((r) => r.message.response)
          assert.deepEqual(
            answers,
            choices.flatMap(([, response]) => [
              { subtype: 'success', request_id: 'mcp-url', response: { action: 'decline' } },
              { subtype: 'success', request_id: 'mcp-input', response: { action: 'decline' } },
              { subtype: 'success', request_id: 'mcp-consent', response }
            ])
          )
          await until(async () => {
            const notices = await app.browser.$$('[data-slot="plain-notice"]').map((notice) => notice.getText())
            return notices.filter((notice) => notice.startsWith('MCP request declined.')).length >= 2
          }, 'reasons for both automatically declined requests')
          await captureFixtures(app, [
            ['session-requests/approval-card', 'claudeMcpConnector', 'fixture-claude-mcp-approval']
          ])
          app.result.assertions.push(
            'Unsupported MCP requests are declined, explicit allow and decline reach Claude, and both Turns complete.'
          )
        } else if (id === 'CS4') {
          await app.send('Ask me how to format the report.')
          const card = app.browser.$('[data-question-request]')
          await card.waitForDisplayed({ timeout: 15000 })
          await app.capture('question')
          await card.$('[role="radio"]*=Brief').click()
          await card.$('[role="checkbox"]*=Findings').waitForDisplayed()
          await card.$('[role="checkbox"]*=Findings').click()
          await card.$('button=Submit').click()
          await app.terminal('completed')
          const question = (await requests(app)).find((r) => r.message.request.tool_name === 'AskUserQuestion').message
          const response = (await app.records()).find(
            (r) => r.direction === 'out' && r.message.response?.request_id === question.request_id
          )?.message
          assert.deepEqual(response?.response.response.updatedInput.answers, {
            'Choose a format': 'Brief',
            'Which sections?': ['Findings']
          })
          assert.equal(await app.browser.$('[data-question-request]').isExisting(), false)
          const receipt = await app.browser.$('[data-question-receipt]').getText()
          assert.match(receipt, /Brief/)
          assert.match(receipt, /Findings/)
          assert.doesNotMatch(receipt, /Detailed|Header/)
          const saved = inspect(app).history.sessions[0]
          assert.equal(saved.turns.at(-1).status, 'completed')
          assert.equal(saved.requests.length, 1)
          app.result.receipt = receipt
          app.result.assertions.push(
            'Scripted AskUserQuestion rendered; the chosen answers reached the provider exactly; receipt shows them; Turn completed and saved'
          )
        } else if (id === 'CS5') {
          // The scripted peer streams "Hello, " and stays busy until interrupted.
          await app.send('Start a long reply.')
          await until(
            async () => (await app.text()).includes('Hello,') && (await app.state()) === 'working',
            'Turn busy with streamed text'
          )
          await enqueue(app, 'Queue while Claude works', 1)
          const queue = app.browser.$('[data-slot="queued-messages"]')
          // A working Claude Turn takes guidance (D-83): the queued row offers Steer.
          await until(() => queue.$('button=Steer').isEnabled(), 'the queued Claude message offers Steer')
          await queue.$('button[aria-label="Delete queued message"]').click()
          await until(async () => !(await queue.isExisting()), 'queued Claude message removed')
          app.result.assertions.push('Claude queues a draft during active work and offers Steer on it')
          await app.capture('before-stop')
          await app.browser.$('button[aria-label="Stop the agent"]').click()
          await until(
            async () =>
              (await app.records()).some((r) => r.direction === 'out' && r.message.request?.subtype === 'interrupt'),
            'interrupt sent'
          )
          // Release the scripted interruption result; the peer then sends late output.
          const composer = app.browser.$('textarea[aria-label="Message"]')
          const followUp = 'Continue after Stop.'
          await composer.setValue(followUp)
          await app.gate('finish-resumed-interrupt')
          await app.gate('terminal')
          await until(async () => (await app.state()) === 'interrupted', 'Claude Stop is visibly settled')
          assert.equal(await app.browser.$('button[aria-label="Stop the agent"]').isExisting(), false)
          assert.equal(await composer.getProperty('readOnly'), false)
          const saved = inspect(app).history.sessions[0]
          assert.equal(saved.turns.at(-1).status, 'interrupted')
          assert.equal(await composer.getValue(), followUp)
          await until(() => app.browser.$('button[aria-label="Send"]').isEnabled(), 'composer can send again')
          await composer.click()
          await app.browser.keys('Enter')
          await waitForFollowUp(app, 2)
          await app.terminal('completed')
          await nativeInterrupt(app)
          const continued = inspect(app).history.sessions[0]
          assert.equal(continued.id, saved.id)
          assert.equal(continued.providerConversationReference, saved.providerConversationReference)
          assert.equal(continued.turns[0].status, 'interrupted')
          assert.equal(
            continued.items.filter((item) => item.kind === 'userMessage' && item.text === followUp).length,
            1
          )
          assert.equal((await userMessages(app)).length, 2, 'one provider send per Turn')
          const stoppedTurn = app.browser.$(`[data-turn-id="${continued.turns[0].id}"]`)
          assert.match(await stoppedTurn.getText(), /Hello,/, 'the interrupted partial text remains visible')
          assert.doesNotMatch(await stoppedTurn.getText(), /late output/, 'late text did not reopen the stopped Turn')
          assert.match(await app.text(), /Hello, world\./)
          assert.doesNotMatch(JSON.stringify(continued.items), /late output/)
          app.result.assertions.push(
            'Stop interrupted a busy Claude Turn. The first Enter after the composer reopened sent one follow-up on the same conversation, which completed.'
          )
        } else if (id === 'CS7') {
          // Stop while the scripted Write approval is pending; the peer holds its
          // interruption result until the `terminal` gate.
          await app.send('Write approved.txt in this workspace.')
          await app.approval()
          const request = (await requests(app)).at(-1).message
          assert.equal(request.request.subtype, 'can_use_tool')
          await stopAndWaitForInterrupt(app)
          await until(async () => (await app.state()) === 'stopping', 'Stopping while the interruption result is held')
          assert.equal(await app.browser.$('[aria-label="Approval request"]').isExisting(), false)
          const receipt = app.browser.$('[data-slot="request-receipt"]')
          await receipt.waitForDisplayed({ timeout: 15000 })
          assert.match(await receipt.getText(), /Cancelled/)
          assert.match(await app.browser.$('[data-slot="turn-line"]').getText(), /^Stopping/)
          await app.capture('stopping')
          await app.gate('terminal')
          await app.terminal('interrupted')
          await nativeInterrupt(app)
          assert.deepEqual(await answersTo(app, request.request_id), [], 'no answer sent for the revoked approval')
          assert.equal(await exists(join(app.workspace, 'approved.txt')), false, 'the tool did not run')
          const saved = inspect(app).history.sessions[0]
          assert.equal(saved.turns.at(-1).status, 'interrupted')
          assert.equal(saved.requests[0].status, 'cancelled')
          app.result.receipt = await receipt.getText()
          app.result.assertions.push(
            'Stop with a pending approval removed the card, showed a Cancelled receipt and Stopping, sent no answer, wrote no file and saved an interrupted Turn'
          )
        } else if (id === 'CS8') {
          // The scripted peer starts `sleep 60` as its own child and records its pid.
          const recorded = join(app.control, 'descendant-pid')
          await app.send('Run a long command.')
          await until(
            async () =>
              (await exists(recorded)) && (await app.text()).includes('Hello,') && (await app.state()) === 'working',
            'command child recorded while the Turn works'
          )
          const pid = Number((await readFile(recorded, 'utf8')).trim())
          assert.ok(pid > 1 && alive(pid), `descendant ${pid} alive before Stop`)
          await app.capture('before-stop')
          await stopAndWaitForInterrupt(app)
          await app.gate('terminal')
          await app.terminal('interrupted')
          await nativeInterrupt(app)
          await until(() => !alive(pid), `descendant ${pid} gone`, 10000)
          assert.equal(inspect(app).history.sessions[0].turns.at(-1).status, 'interrupted')
          app.result.descendantPids = [pid]
          app.result.assertions.push(
            'Stop during work with a child process interrupted the Turn and ended the foreground child'
          )
        } else if (id === 'CS9') {
          // The peer withdraws its pending approval on `withdraw` and ends the Turn on `complete`.
          await app.send('Write approved.txt in this workspace.')
          await app.approval()
          const request = (await requests(app)).at(-1).message
          await app.gate('withdraw')
          await until(
            async () =>
              (await app.records()).some((r) => r.direction === 'in' && r.message.type === 'control_cancel_request'),
            'provider withdrew the request'
          )
          const receipt = app.browser.$('[data-slot="request-receipt"]')
          await until(
            async () =>
              !(await app.browser.$('[aria-label="Approval request"]').isExisting()) && (await receipt.isDisplayed()),
            'withdrawn approval replaced by its receipt'
          )
          assert.match(await receipt.getText(), /Cancelled/)
          assert.equal(await app.state(), 'working', 'the Turn keeps working after the withdrawal')
          await app.capture('withdrawn')
          await app.gate('complete')
          await app.terminal('completed')
          assert.deepEqual(await answersTo(app, request.request_id), [], 'no answer sent for the withdrawn request')
          assert.equal(await exists(join(app.control, 'late-answer-received')), false)
          assert.equal(await exists(join(app.workspace, 'approved.txt')), false)
          const saved = inspect(app).history.sessions[0]
          assert.equal(saved.turns.at(-1).status, 'completed')
          assert.equal(saved.requests[0].status, 'cancelled')
          app.result.receipt = await receipt.getText()
          app.result.assertions.push(
            'A provider-withdrawn approval left the live controls with a Cancelled receipt, nothing was answered, and the Turn completed'
          )
        } else if (id === 'CS11-subagent-limit') {
          await app.gate('limit-children')
          await app.send('Review the reader with three background agents.')
          const liveGroup = app.browser.$('[data-turn-origin="provider"] [data-slot="child-work-group"]')
          await liveGroup.waitForDisplayed()
          await until(
            async () => (await liveGroup.getText()).includes('3 failed'),
            'failed children grouped at the limit'
          )
          const { session } = await app.identity()
          await app.reload()
          await app.selectSession(session, { expand: false })
          const wake = app.browser.$('[data-turn-origin="provider"]')
          await wake.waitForDisplayed()
          await wake.$('button=Resume at reset').waitForDisplayed()
          assert.deepEqual(
            inspect(app).history.sessions[0].turns.map((turn) => turn.status),
            ['completed', 'failed']
          )
          assert.equal((await app.browser.$$('[data-slot="limit-notice"]')).length, 1)
          assert.match(await wake.getText(), /3 subagents.*3 failed/s)
          assert.doesNotMatch(await wake.getText(), /hit your 5-hour limit|Usage not reported|without a reply/)
          assert.equal(await app.browser.$('[data-slot="session-state-icon"]').getText(), 'Usage limit reached')
          await app.appearance('limited-children')
          await wake.$('button[aria-expanded="false"]').click()
          await wake.$('button*=Review 3').click()
          const panel = app.browser.$('[data-slot="child-work-panel"]')
          await panel.waitForDisplayed()
          await until(async () => (await panel.getText()).includes('Allowance exhausted'), 'child failure in detail')
          await app.capture('limited-child-detail')
          await wake.$('button=Resume').click()
          await until(async () => (await userMessages(app)).length === 2, 'one manual continuation')
          await until(() => inspect(app).history.sessions[0].turns[2]?.status === 'completed', 'Resume completed')
          assert.equal((await userMessages(app)).length, 2)
          app.result.assertions.push('Empty child notifications kept one recoverable limit across reload and Resume.')
        } else if (id === 'CS11-subagents') {
          // GEN-68: two `Agent` children, one backgrounded; the foreground child asks to run a command.
          await chooseMode(app, 'Auto')
          await app.send('Explore the reader with two subagents.')
          const card = await app.approval()
          assert.match(card, /Ping: /, 'the card names the child that asks')
          const group = app.browser.$('[data-slot="child-work-group"]')
          await group.waitForDisplayed()
          assert.match(await group.getText(), /2 subagents/)
          assert.match(await group.getText(), /awaiting approval/)
          await app.capture('child-awaiting-approval')
          await app.browser.$('button[aria-label^="Session details"]').click()
          await app.browser.$('button[aria-label^="Open Subagents"]').click()
          const agents = app.browser.$('[data-slot="subagents-panel"]')
          await until(async () => /1 waiting/.test(await agents.getText()), 'waiting child in the panel')
          assert.match(await agents.getText(), /Awaiting approval/)
          await app.appearance('subagents-awaiting-approval')
          await app.choose('Allow once')
          await app.terminal('completed')
          assert.match(app.result.finalText, /Hello, world\./)
          assert.doesNotMatch(app.result.finalText, /reading/, "no child text joins the parent's reply")
          // GEN-308: the background child stays in sight below the settled Turn as its own line,
          // never as a background task row.
          const pong = app.browser.$('[data-slot="child-work-row"]*=Pong')
          await pong.waitForDisplayed()
          // The badge says it runs; the line's words are its current activity.
          assert.ok(await pong.$('[data-slot="child-work-mark"][data-state="running"]').isExisting())
          assert.equal(
            await app.browser.$('[data-background-task-id]').isExisting(),
            false,
            'the carrier task is no background task row'
          )
          assert.match(
            await app.browser.$('button[aria-label^="Session details,"]').getAttribute('aria-label'),
            /1 subagent running/,
            'it lights the Session popover trigger as a subagent'
          )
          await app.capture('child-after-turn')
          // The peer finishes the background child during the next Turn.
          await app.send('Check again.')
          await waitForFollowUp(app, 2)
          await app.terminal('completed')
          // The Session popover counts both children and opens their list in the Subagents tab.
          await app.browser.$('button[aria-label^="Session details"]').click()
          const counts = app.browser.$('button[aria-label^="Open Subagents"]')
          await until(
            async () => (await counts.getAttribute('aria-label')) === 'Open Subagents, 2 done',
            'the background child finished during the next Turn'
          )
          await counts.click()
          const list = app.browser.$('[data-slot="subagents-panel"]')
          await list.waitForDisplayed()
          assert.match(await list.getText(), /2 completed/)
          assert.doesNotMatch(await list.getText(), /The reader stops|Two pause tests/)
          const pingRow = list.$('button*=Ping')
          await list.$('button*=Pong').click()
          assert.match(await list.getText(), /Two pause tests are flaky\./)
          await pingRow.click()
          assert.match(await list.getText(), /The reader stops at line 88\./)
          assert.doesNotMatch(await list.getText(), /Two pause tests/)
          await app.appearance('subagents-reported-results')
          await list.$('button=View activity').click()
          const detail = app.browser.$('[data-slot="child-work-panel"]')
          await detail.waitForDisplayed()
          await until(
            async () => /line 88/.test(await detail.getText()),
            "the child's own text and result in its detail"
          )
          await app.capture('child-opened')
          await detail.$('button[aria-label="Back to subagents"]').click()
          const returnedList = app.browser.$('[data-slot="subagents-panel"]')
          await returnedList.waitForDisplayed()
          assert.match(await returnedList.getText(), /The reader stops at line 88\./)
          const { session } = await app.identity()
          await app.reload()
          await gateRead(app, 'read_session_subagents')
          try {
            await app.selectSession(session, { expand: false })
            for (const bar of await app.browser.$$('[data-slot="turn-line"][aria-expanded="false"]')) await bar.click()
            const restoredGroup = app.browser.$('[data-slot="child-work-group"]')
            await restoredGroup.waitForDisplayed()
            const collapsed = restoredGroup.$('button[aria-expanded="false"]')
            if (await collapsed.isExisting()) await collapsed.click()
            const ping = restoredGroup.$('button*=Ping')
            await ping.waitForDisplayed()
            assert.match(await ping.getText(), /done/)
            assert.match(await restoredGroup.$('button*=Pong').getText(), /done/)
            await app.appearance('subagents-chat-results')
            await ping.click()
            const panel = app.browser.$('[data-slot="child-work-panel"]')
            const back = app.browser.$('[data-slot="child-work-panel"] button[aria-label="Back to subagents"]')
            await back.waitForDisplayed()
            await until(
              () => app.browser.execute(() => window.__historyReadRetry.held >= 2),
              'detail read starts independently of the held list'
            )
            assert.match(await panel.getText(), /Loading content/)
            await app.appearance('child-loading')
            await releaseRead(app)
            await until(async () => /line 88/.test(await panel.getText()), 'restored detail after held reads')
            await back.click()
            await app.browser.$('[data-slot="subagents-panel"]').waitForDisplayed()
            app.result.assertions.push('Back stays available across the independent list and detail reads.')
          } finally {
            await clearRead(app)
          }
          // Both children restore settled: the popover counts two done and none running.
          await app.browser.$('button[aria-label^="Session details"]').click()
          const restored = app.browser.$('button[aria-label^="Open Subagents"]')
          await until(
            async () => (await restored.getAttribute('aria-label')) === 'Open Subagents, 2 done',
            'settled children restore settled'
          )
          await app.capture('children-restored')
          await captureFixtures(app, [
            ['session-timeline/child-work', 'splitPanelLoading', 'fixture-child-loading'],
            [
              'session-timeline/child-work',
              'subagentsTabReportedResults',
              'fixture-subagents-reported-results',
              'button*=Ping'
            ]
          ])
          app.result.assertions.push(
            'Each settled subagent showed its own result in the list before its detail opened.'
          )
          app.result.assertions.push(
            "Claude's own subagents showed as one group in the parent Turn; the child's request named it and was answered on its own id; the backgrounded child stayed a line below the settled Turn, never a background task, lit the popover trigger and finished during the next Turn; the popover opened their list and a detail in the Subagents tab; both restored settled"
          )
        } else if (id === 'CL7-background-continuation') {
          await installedClaudeBackgroundContinuation(app, answerApprovals)
        } else if (id === 'CL1') {
          const chatTag = 'AMBER-62'
          await app.send(
            `Remember the chat tag ${chatTag}. Do not write the tag to any file. Read fixture.txt in this disposable workspace, then use Write to create result.txt with exactly "BYTEBITE_CODE Claude: BYTEBITE_CODE fixture 42" and a newline. Ask for any required permission normally. No external services, subagents or files outside this workspace. Report briefly.`
          )
          await answerApprovals(app, 'completed')
          assert.equal(
            await readFile(join(app.workspace, 'result.txt'), 'utf8'),
            'BYTEBITE_CODE Claude: BYTEBITE_CODE fixture 42\n'
          )
          await showChanges(app.browser)
          const changes = app.browser.$('[data-slot="changes-panel"]')
          await until(
            async () => (await changes.getText()).includes('result.txt'),
            'live file appears in real Changes panel'
          )
          await app.capture('file-changes')
          await app.browser.$('button[aria-label="Close side panel"]').click()
          const saved = inspect(app).history.sessions[0]
          assert.equal(saved.providerInstance, 'claude')
          assert.equal(saved.modelSelection?.model ?? saved.turns[0].modelSelection.model, 'haiku')
          const native = saved.providerConversationReference
          assert.ok(native)
          await app.send('Reply with just the chat tag I asked you to remember. Do not use any tools.')
          await waitForFollowUp(app, 2)
          await app.terminal('completed')
          const second = inspect(app).history.sessions[0]
          assert.ok(
            second.items.some(
              (item) =>
                item.turnId === second.turns[1].id && item.kind === 'assistantMessage' && item.text.includes(chatTag)
            ),
            'the immediate follow-up recalls the chat tag'
          )
          const launches = async () =>
            (await app.records()).filter((r) => r.direction === 'spawn' && r.message.args.includes(native))
          const warm = await launches()
          assert.equal(warm.length, 1, 'both user Turns used one Claude process')
          assert.ok(warm[0].message.args.includes('--session-id') && alive(warm[0].message.pid))
          const count = (await userMessages(app)).length
          await app.close()
          const beforeReopen = (await app.records()).length
          await app.open()
          await app.selectSession(saved.id)
          assert.equal((await userMessages(app)).length, count, 'opening saved history sends no model message')
          // Let the reopened passive startup check finish and commit its setup revision before sending.
          await until(
            async () => {
              const reopened = (await app.records()).slice(beforeReopen)
              const checks = reopened.filter(
                (r) => r.direction === 'spawn' && r.message.args.includes('--tools') && r.message.args.includes('')
              )
              const initialized = reopened.some(
                (r) =>
                  r.direction === 'in' && r.message.type === 'control_response' && r.message.response?.response?.models
              )
              return Boolean(
                checks[0] &&
                initialized &&
                !alive(checks[0].message.pid) &&
                !alive(checks[0].message.wrapperPid) &&
                checks.length >= 2
              )
            },
            'reopened Claude passive startup check completes',
            45000
          )
          await app.send(
            'Continue this same conversation. Write resumed.txt containing exactly the chat tag I asked you to remember, followed by a newline. No other files, services or subagents. Ask required permission normally.'
          )
          await waitForFollowUp(app, 3)
          await answerApprovals(app, 'completed')
          assert.equal(await readFile(join(app.workspace, 'resumed.txt'), 'utf8'), `${chatTag}\n`)
          assert.equal(inspect(app).history.sessions[0].providerConversationReference, native)
          const resumed = await launches()
          assert.equal(resumed.length, 2)
          assert.notEqual(resumed[1].message.pid, warm[0].message.pid)
          assert.ok(resumed[1].message.args.includes('--resume'))
          await captureStore(app, 'completed-store')
          app.result.assertions.push(
            'Live Haiku 5.5 medium wrote exact bytes and recalled a chat tag before and after Quit/relaunch on one conversation'
          )
        } else if (id === 'CL2' || id === 'CL5' || id === 'CL6') {
          const filename = id === 'CL6' ? 'allowed.txt' : 'denied.txt'
          const target = join(app.workspace, filename)
          await app.send(
            `Use Write to create ${filename} with exactly "approval probe" and a newline. This is an approval test. Do not use Bash or alternate methods. If denied or cancelled, do not retry; report briefly. No external services or subagents.`
          )
          await app.approval()
          assert.equal(await exists(target), false)
          const request = (await requests(app)).at(-1).message
          assert.equal(request.request.subtype, 'can_use_tool')
          if (id === 'CL5') {
            await app.browser.$('button[aria-label="Stop the agent"]').click()
            await app.terminal('interrupted')
            await nativeInterrupt(app)
          } else {
            await app.choose(id === 'CL6' ? 'Allow once' : 'Decline')
            await app.terminal('completed')
            const response = (await app.records()).find(
              (r) => r.direction === 'out' && r.message.response?.request_id === request.request_id
            )
            assert.equal(response?.message.response.response.behavior, id === 'CL6' ? 'allow' : 'deny')
          }
          assert.equal(await exists(target), id === 'CL6')
          if (id === 'CL6') assert.equal(await readFile(target, 'utf8'), 'approval probe\n')
          assert.equal(await app.browser.$('[aria-label="Approval request"]').isExisting(), false)
          app.result.assertions.push(
            `${id === 'CL5' ? 'Stop revoked' : id === 'CL6' ? 'Allow once answered' : 'Decline answered'} a genuine native permission request; exact file effect verified`
          )
        } else if (id === 'CL3') {
          await app.send(
            'Before doing anything, use AskUserQuestion to ask which color I want: Amber or Blue. The question text must be "Which color?" and header "Color". Wait for my answer through that tool, then reply with the chosen color. Do not infer my answer. No files, external services or subagents.'
          )
          const card = app.browser.$('[data-question-request]')
          await card.waitForDisplayed({ timeout: 180000 })
          await app.capture('question')
          await card.$('[role="radio"]*=Amber').click()
          await card.$('button=Submit').click()
          await app.terminal('completed')
          assert.match(await app.text(), /Amber/i)
          const question = (await requests(app)).find((r) => r.message.request.tool_name === 'AskUserQuestion').message
          const response = (await app.records()).find(
            (r) => r.direction === 'out' && r.message.response?.request_id === question.request_id
          )?.message
          assert.equal(response.response.response.updatedInput.answers['Which color?'], 'Amber')
          app.result.assertions.push('Genuine AskUserQuestion rendered and exact answer returned to its native request')
        } else if (id === 'CL4') {
          await app.send(
            "Run exactly this foreground Bash command as a cancellation test: /bin/sh -c 'echo $$ > command.pid; /bin/sleep 120 & echo $! > sleeper.pid; wait'. Wait for completion without backgrounding the tool. No other operations, external services or subagents. Ask any required permission normally."
          )
          await until(
            async () => {
              if (await app.browser.$('[aria-label="Approval request"]').isDisplayed()) await app.choose('Allow once')
              return await exists(join(app.workspace, 'sleeper.pid'))
            },
            'live owned child started',
            180000
          )
          const pids = await Promise.all(
            ['command.pid', 'sleeper.pid'].map(async (name) =>
              Number((await readFile(join(app.workspace, name), 'utf8')).trim())
            )
          )
          assert.ok(pids.every((pid) => pid > 1 && alive(pid)))
          await app.capture('before-stop')
          await app.browser.$('button[aria-label="Stop the agent"]').click()
          await app.terminal('interrupted')
          await nativeInterrupt(app)
          for (const pid of pids) await until(() => !alive(pid), `owned descendant ${pid} gone`, 10000)
          assert.ok(
            (await app.records()).some((r) => r.direction === 'out' && r.message.request?.subtype === 'interrupt')
          )
          app.result.descendantPids = pids
          app.result.assertions.push('Stop interrupted actual foreground work and ended its shell and sleep processes')
        }
        app.result.wire = await app.records()
      })
    } catch (error) {
      // A live case spends real provider calls, so a live run stops at its first
      // failure. Scripted cases keep going: one must not hide the others.
      if (live) throw error
      failures.push(`${id}: ${error.message}`)
    } finally {
      results.push(app.result)
      await writeFile(join(run, 'results.json'), JSON.stringify(results, null, 2))
    }
  }
  if (failures.length) throw new Error(`Failed cases: ${failures.join('; ')}`)
}
