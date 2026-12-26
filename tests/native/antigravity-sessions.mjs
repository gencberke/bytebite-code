import { chooseMode } from './work-modes.mjs'
import assert from 'node:assert/strict'
import { readFile, writeFile } from 'node:fs/promises'
import { join } from 'node:path'
import { acpImage, pastePhoto } from './attachments.mjs'
import { AntigravityApp, LIVE_MODEL } from './antigravity-app.mjs'
import { alive, exists, until, steerKeys } from './codex-app.mjs'
import { inspect } from './durable-history.mjs'
import { enqueue } from './queued-work.mjs'
import { sendWithSkill, slashRows, writeProjectSkill } from './slash-menu.mjs'

// Scripted cases name the Antigravity peer scenario they run against.
const scripted = {
  AG1: 'approval',
  AG2: 'question',
  'AG3-skill': 'text',
  AG3: 'subagents',
  'AG4-steer': 'pushed-prompt',
  'AG5-steps': 'steps'
}
// Live cases run the installed `agy` with the owner-approved model. The question
// case is last: whether the model asks through its question tool is its choice.
const live = ['AL1', 'AL2', 'AL3', 'AL4', 'AL5', 'AL6']
const sent = (wire, method) => wire.filter((r) => r.direction === 'out' && r.message.method === method)
const permissionRequests = (wire) =>
  wire.filter((r) => r.direction === 'in' && r.message.method === 'session/request_permission').map((r) => r.message)
const saved = (app) => inspect(app).history.sessions[0]

/** The question form the agent sent and the answer the app returned to it. */
function answeredForm(wire) {
  const form = wire.find((r) => r.direction === 'in' && r.message.method === 'elicitation/create')?.message
  assert.ok(form, 'the question came as a native form request')
  const answer = wire.find((r) => r.direction === 'out' && r.message.id === form.id && r.message.result)?.message.result
  return { form, answer }
}

/** Each answered permission request with the native kind of the chosen option. */
function answeredKinds(wire) {
  return permissionRequests(wire).flatMap((request) => {
    const answer = wire.find((r) => r.direction === 'out' && r.message.result?.outcome && r.message.id === request.id)
      ?.message.result.outcome
    if (!answer) return []
    if (answer.outcome !== 'selected') return [answer.outcome]
    return [request.params.options.find((option) => option.optionId === answer.optionId)?.kind ?? 'unknown option']
  })
}

/** The native settings in force when the first prompt was written. */
function settingsAtFirstPrompt(wire) {
  const settings = {}
  for (const record of wire) {
    if (record.direction === 'out' && record.message.method === 'session/prompt') return settings
    if (record.direction === 'in')
      for (const option of record.message.result?.configOptions ?? []) settings[option.id] = option.currentValue
  }
  return undefined
}

/** A live Turn ran on the approved model and thinking level, with no substitution. */
async function assertApprovedModel(app) {
  const settings = settingsAtFirstPrompt(await app.records())
  assert.ok(settings, 'a prompt was written')
  assert.equal(settings.model, LIVE_MODEL.model, 'the approved live model was in force at the first prompt')
  assert.equal(settings.thought_level, LIVE_MODEL.effort, 'the approved thinking level was in force')
  app.result.nativeSettings = settings
}

async function waitForTurn(app, count) {
  await until(() => saved(app).turns.length === count, `Antigravity Turn ${count} saved`)
  await until(
    async () => (await app.browser.$$('[data-turn-status]')).length === count,
    `Antigravity Turn ${count} shown`
  )
}

/** Answers every approval the Turn raises with `label` until `done` or the Turn ends. */
async function answerApprovals(app, label, done = async () => false) {
  await until(
    async () => {
      if (await app.browser.$('[aria-label="Approval request"]').isDisplayed()) {
        await app.capture(`approval-${permissionRequests(await app.records()).length}`)
        await app.choose(label)
      }
      return (await done()) || ['completed', 'failed', 'interrupted'].includes(await app.state())
    },
    `Antigravity work with every approval answered ${label}`,
    180000
  )
}

const reply = (app, turn, text) =>
  saved(app).items.some(
    (item) => item.turnId === saved(app).turns[turn].id && item.kind === 'assistantMessage' && item.text.includes(text)
  )

async function stop(app) {
  await app.browser.$('button[aria-label="Stop the agent"]').click()
  await app.terminal('interrupted')
  assert.equal(sent(await app.records(), 'session/cancel').length, 1, 'Stop sent one native cancel')
  assert.equal(saved(app).turns.at(-1).status, 'interrupted')
}

const cases = {
  async 'AG5-steps'(app) {
    await app.send('Track the work in a checklist.')
    const live = app.browser.$('[data-slot="live-task-list"][aria-label="Tasks 1/3"]')
    await live.waitForDisplayed({ timeout: 15000 })
    assert.equal(await live.getAttribute('aria-label'), 'Tasks 1/3')
    assert.match(await live.getText(), /Write the file/)
    assert.equal(await live.$('li:nth-child(2) [aria-label="In progress"]').isExisting(), true)
    assert.equal(await live.$('li:last-child [aria-label="To do"]').isExisting(), true)
    await app.capture('steps-active')
    await app.gate('advance-progress')
    await app.terminal('completed')
    assert.equal(await live.isExisting(), false)
    const checkHistory = async () => {
      const tasks = app.browser.$('[data-slot="task-list"]')
      await tasks.waitForDisplayed()
      assert.equal(await tasks.getAttribute('aria-label'), 'Tasks 2/3')
      assert.equal((await tasks.$$('li')).length, 3)
      assert.match(await tasks.getText(), /Check the output/)
      assert.equal(await tasks.$('li:last-child [aria-label="Completion not reported"]').isExisting(), true)
      assert.doesNotMatch(await app.browser.$('body').getText(), /update_steps/)
      assert.equal(await app.browser.$('[data-slot="tool-line"]').isExisting(), false)
    }
    await checkHistory()
    const session = saved(app).id
    await app.close()
    await app.open()
    await app.selectSession(session)
    await checkHistory()
    assert.equal(sent(await app.records(), 'session/prompt').length, 1, 'reopening sends no second prompt')
    await app.capture('steps-reopened')
    return 'Antigravity steps updated the live checklist and survived restart as tasks in the completed Turn'
  },
  // D-83: the user's guidance enters the working Turn as a second prompt. The scripted peer runs
  // a command until it arrives, hands the Turn over to it and ends the Turn with its response.
  async 'AG4-steer'(app) {
    await app.gate('parallel-children')
    await app.gate('second-push')
    await app.send('Run the long command')
    const composer = app.browser.$('textarea[aria-label="Message"]')
    // The message box is read-only for a moment while the first Send settles.
    await until(
      async () => (await app.state()) === 'working' && !(await composer.getProperty('readOnly')),
      'Antigravity Turn working and the composer open'
    )
    await enqueue(app, 'Queue while Antigravity works', 1)
    const queue = app.browser.$('[data-slot="queued-messages"]')
    await until(() => queue.$('button=Steer').isEnabled(), 'Antigravity is ready to steer the working Turn')
    await queue.$('button[aria-label="Delete queued message"]').click()
    await until(async () => !(await queue.isExisting()), 'queued Antigravity message removed')
    const rows = '[data-slot="child-work-row"]'
    await until(async () => (await app.browser.$$(rows)).length === 5, 'five parallel children')
    await app.browser.$(rows).$('button').click()
    const panel = app.browser.$('[data-slot="child-work-panel"]')
    await panel.waitForDisplayed()
    await panel.$('button*=Used 1 tool').click()
    await until(async () => /file-0/.test(await panel.getText()), 'the first child owns its own call')
    await app.capture('five-running')
    const guidance = 'Stop all subagents'
    await composer.setValue(guidance)
    await app.browser.keys(steerKeys)
    await until(
      async () => /Stopped before finishing/.test(await panel.getText()),
      'confirmed stop reaches the open panel'
    )
    assert.equal(await app.state(), 'working')
    assert.equal((await app.browser.$$(rows)).length, 5)
    assert.doesNotMatch(await panel.getText(), /how it ended/)
    await app.capture('five-stopped')
    const followUp = 'Limit the work to the current file'
    await pastePhoto(app, 'working.png')
    await composer.setValue(followUp)
    await app.browser.keys(steerKeys)
    // The peer ends the Turn after the second steer, and a settled Turn folds its
    // work: `terminal` opens it again.
    await app.terminal('completed')
    await until(async () => {
      for (const message of await app.browser.$$('[data-slot="turn-work"] [data-steer-status="applied"]'))
        if ((await message.isDisplayed()) && (await message.getText()).includes(guidance)) return true
      return false
    }, 'the guidance shows applied inside the steered Turn')
    assert.equal(await composer.getValue(), '', 'admitted steering clears the submitted draft')
    assert.match(app.result.finalText, /Read: Limit the work to the current file/)
    const prompts = sent(await app.records(), 'session/prompt')
    assert.equal(prompts.length, 3, 'the first prompt and both steers reached Antigravity once')
    assert.deepEqual(prompts[2].message.params.prompt[0], { type: 'text', text: followUp })
    assert.deepEqual(prompts[2].message.params.prompt[2], acpImage)
    assert.deepEqual(prompts[1].message.params.prompt, [{ type: 'text', text: guidance }])
    assert.equal(saved(app).turns.length, 1, 'steering never starts a new Turn')
    assert.equal(saved(app).queue.entries.length, 0)
    assert.equal(await exists(join(app.control, 'violation')), false, 'the peer saw no protocol violation')
    return 'Five parallel children stopped in the open panel and two steers reached the same running Antigravity Turn'
  },
  // GEN-75: a conversation opened without a prompt reads Antigravity's list before the first
  // Turn; its project Skill is offered without Antigravity's own `plan`, and is sent as `/name`.
  async 'AG3-skill'(app) {
    await writeProjectSkill(app.workspace, '.agents/skills')
    const tokens = await slashRows(app, '/', '/fixture-review')
    assert.ok(!tokens.includes('/plan'), "Antigravity's plan entry is hidden")
    await app.browser.keys('Escape')
    await sendWithSkill(app, 'fixture-review', 'focus on errors', 'antigravity-skill')
    await app.terminal('completed')
    const wire = await app.records()
    assert.equal(sent(wire, 'session/new').length, 2, 'one listing conversation and the Session')
    const [prompt] = sent(wire, 'session/prompt')
    assert.deepEqual(prompt.message.params.prompt, [{ type: 'text', text: '/fixture-review focus on errors' }])
    assert.equal(await exists(join(app.control, 'violation')), false, 'the peer saw no protocol violation')
    return "The menu listed Antigravity's project Skill without its plan entry before any Turn; the chosen Skill reached Antigravity as /fixture-review before the text"
  },
  async AG1(app) {
    await app.send('Write hello.txt.')
    const card = await app.approval()
    assert.match(card, /hello\.txt/)
    assert.equal(await exists(join(app.workspace, 'hello.txt')), false, 'nothing is written before the answer')
    await app.choose('Allow once')
    await app.terminal('completed')
    assert.match(app.result.finalText, /Wrote hello\.txt\./)
    assert.equal(await readFile(join(app.workspace, 'hello.txt'), 'utf8'), 'hi\n')
    const wire = await app.records()
    assert.deepEqual(answeredKinds(wire), ['allow_once'], 'one answer, the one-time permission')
    assert.equal(sent(wire, 'session/new').length, 1)
    assert.equal(await exists(join(app.control, 'violation')), false, 'the peer saw no protocol violation')
    return 'Antigravity chosen in the picker; its edit approval was shown, Allow once reached the peer as the one-time option and the Turn completed with its reply'
  },
  async AG2(app) {
    // The scripted peer asks one single-choice and one multiple-choice question in a form.
    await app.send('Ask me about the color and the sizes.')
    const card = app.browser.$('[data-question-request]')
    await card.waitForDisplayed({ timeout: 15000 })
    await app.capture('question')
    await card.$('[role="radio"]*=Blue').click()
    await card.$('[role="checkbox"]*=Small').waitForDisplayed()
    await card.$('[role="checkbox"]*=Small').click()
    await card.$('[role="checkbox"]*=Large').click()
    await card.$('button=Submit').click()
    await app.terminal('completed')
    const { answer } = answeredForm(await app.records())
    assert.deepEqual(answer, { action: 'accept', content: { q1: '2', q2: ['1', '3'] } })
    assert.match(app.result.finalText, /Answers: \{"q1":"2","q2":\["1","3"\]\}/)
    assert.equal(await card.isExisting(), false)
    const receipt = await app.browser.$('[data-question-receipt]').getText()
    assert.match(receipt, /Blue/)
    assert.match(receipt, /Small/)
    assert.match(receipt, /Large/)
    assert.doesNotMatch(receipt, /Amber|Medium/)
    assert.doesNotMatch(await app.browser.$('body').getText(), /ask_question/, 'the question is not shown as tool work')
    assert.equal(await exists(join(app.control, 'violation')), false, 'the peer saw no protocol violation')
    app.result.receipt = receipt
    return 'A two-question form was one card; the chosen answers reached the peer under its native keys and the receipt shows them'
  },
  async AG3(app) {
    // GEN-68: one `invoke_subagent` launch; the child's prefixed command asks for permission.
    await chooseMode(app, 'Auto')
    await app.send('Map the pause tests with a researcher.')
    const card = await app.approval()
    assert.match(card, /Researcher: /, 'the card names the child that asks')
    const child = app.browser.$('[data-slot="child-work-row"]')
    await child.waitForDisplayed()
    assert.match(await child.getText(), /Researcher/)
    assert.match(await child.getText(), /awaiting approval/)
    await app.capture('child-awaiting-approval')
    await app.choose('Allow once')
    await app.terminal('completed')
    // GEN-308: an ended child reads "done" on its line; its detail says why. The driver joins
    // the row's spans without spaces ("Researcherdone"), so the state is read at the end.
    await until(async () => /done$/.test(await child.getText()), 'the child ends with its Turn')
    await child.$('button').click()
    const detail = app.browser.$('[data-slot="child-work-panel"]')
    await detail.waitForDisplayed()
    await until(
      async () => /does not report/.test(await detail.getText()),
      'the child says what Antigravity cannot report'
    )
    assert.doesNotMatch(await app.browser.$('body').getText(), /Invoke subagent/, 'the launch is no tool row')
    await app.capture('child-ended')
    return 'An invoked subagent was one child line: its request named it, it ended with the Turn and its detail in the Subagents tab said what Antigravity does not report'
  },
  async AL1(app) {
    const tag = 'AMBER-62'
    await app.send(`Remember the chat tag ${tag}. Reply with exactly: ready. Do not use any tools.`)
    await app.terminal('completed')
    await assertApprovedModel(app)
    const first = saved(app)
    assert.equal(first.providerInstance, 'antigravity')
    const native = first.providerConversationReference
    assert.ok(native, 'the native conversation is saved')
    await app.send('Reply with just the chat tag I asked you to remember. Do not use any tools.')
    await waitForTurn(app, 2)
    await app.terminal('completed')
    assert.ok(reply(app, 1, tag), 'the follow-up recalls the chat tag')
    const launches = async () => (await app.records()).filter((r) => r.direction === 'spawn')
    assert.equal((await launches()).length, 1, 'both Turns used one Antigravity process')
    const prompts = sent(await app.records(), 'session/prompt').length
    assert.equal(prompts, 2, 'one native prompt per Turn')
    await app.close()
    await app.open()
    await app.selectSession(first.id)
    assert.equal(sent(await app.records(), 'session/prompt').length, prompts, 'opening saved history sends no prompt')
    await app.send('Reply with just the chat tag once more. Do not use any tools.')
    await waitForTurn(app, 3)
    await app.terminal('completed')
    assert.ok(reply(app, 2, tag), 'the Turn after the restart recalls the chat tag')
    const wire = await app.records()
    assert.equal((await launches()).length, 2, 'the restart started one new Antigravity process')
    assert.equal(sent(wire, 'session/new').length, 1, 'the restart opened no new conversation')
    assert.deepEqual(
      sent(wire, 'session/load').map((r) => r.message.params.sessionId),
      [native],
      'the restart loaded the saved conversation'
    )
    const restored = saved(app)
    assert.equal(restored.providerConversationReference, native)
    assert.equal(
      restored.items.filter((item) => item.kind === 'userMessage').length,
      3,
      'the history replayed by the load is not written again'
    )
    const reports = wire
      .filter((r) => r.direction === 'in' && r.message.result?.usage)
      .map((r) => r.message.result.usage)
    assert.equal(reports.length, 3, 'one real prompt usage report per reply')
    const expected = reports.reduce((sum, usage) => sum + usage.totalTokens, 0)
    assert.ok(expected > 0)
    const [history] = await app.browser.execute(async () => [
      await window.__TAURI_INTERNALS__.invoke('read_usage_history', { query: { period: 'past30Days' } })
    ])
    assert.equal(history.totals.tokens.totalTokens, expected, 'Usage counts each real prompt exactly once')
    assert.equal(history.totals.unpricedTokens, expected)
    assert.equal(history.totals.costUsd, 0)
    app.result.promptTokens = expected
    await app.browser.$('button[aria-label="Settings"]').click()
    await app.browser.$('aside[aria-label="Settings pages"]').$('button=Usage').click()
    const tabs = app.browser.$('[aria-label="Usage view"]')
    await tabs.$('button=Tokens').click()
    const page = app.browser.$('[data-slot="usage-page"]')
    await until(async () => (await page.getText()).includes(LIVE_MODEL.model), 'the live model in Tokens')
    // A model row is present before Settings fades in or its tab indicator
    // stops moving. Keep the captures aligned with the totals we verified.
    const captureUsage = async (name) => {
      await until(
        () =>
          app.browser.execute(() => {
            const running = document
              .getAnimations()
              .filter(
                (animation) =>
                  animation.effect?.getTiming().iterations !== Infinity && animation.playState === 'running'
              )
            if (document.hidden) for (const animation of running) animation.finish()
            return running.length === 0
          }),
        'Settings and the Usage tab settled',
        5000
      )
      await app.capture(name)
    }
    await captureUsage('reported-tokens')
    await tabs.$('button=Cost').click()
    await until(async () => (await page.$('[data-slot="usage-total"]').getText()) === 'Unpriced', 'unpriced cost')
    await captureUsage('unpriced-cost')
    assert.equal(sent(await app.records(), 'session/prompt').length, 3, 'Usage did not send a prompt')
    return `Live ${LIVE_MODEL.label} ${LIVE_MODEL.effort} answered a first message and a follow-up on one process and recalled the chat tag after Quit and relaunch on the same conversation`
  },
  async AL2(app) {
    const target = join(app.workspace, 'allowed.txt')
    await app.send(
      'Create the file allowed.txt in this workspace containing exactly the text: approval probe. This is an approval test. Use your file writing tool once; do not run shell commands. No other files or services. Report briefly.'
    )
    await app.approval()
    assert.equal(await exists(target), false, 'nothing is written before the answer')
    await answerApprovals(app, 'Allow once')
    await app.terminal('completed')
    await assertApprovedModel(app)
    assert.equal((await readFile(target, 'utf8')).trim(), 'approval probe')
    const kinds = answeredKinds(await app.records())
    assert.ok(kinds.length > 0 && kinds.every((kind) => kind === 'allow_once'), `one-time answers only: ${kinds}`)
    assert.ok(saved(app).requests.every((request) => request.status === 'resolved'))
    return 'Allow once answered a genuine native permission request with the one-time option; the file holds the exact text'
  },
  async AL3(app) {
    const target = join(app.workspace, 'denied.txt')
    await app.send(
      'Create the file denied.txt in this workspace containing exactly the text: approval probe. This is an approval test. Use your file writing tool once; do not run shell commands. If the permission is denied, do not retry or use another method; report briefly. No other files or services.'
    )
    await app.approval()
    await answerApprovals(app, 'Decline')
    await app.terminal('completed')
    await assertApprovedModel(app)
    assert.equal(await exists(target), false, 'a denied write created nothing')
    const kinds = answeredKinds(await app.records())
    assert.ok(kinds.length > 0 && kinds.every((kind) => kind === 'reject_once'), `denials only: ${kinds}`)
    const receipts = await app.browser.$$('[data-slot="request-receipt"]').map((receipt) => receipt.getText())
    assert.ok(receipts.some((receipt) => /Decline/.test(receipt) && /Resolved/.test(receipt)))
    return 'Decline answered a genuine native permission request; no file was written and the Turn completed'
  },
  async AL4(app) {
    const target = join(app.workspace, 'stopped.txt')
    await app.send(
      'Create the file stopped.txt in this workspace containing exactly the text: approval probe. This is a cancellation test. Use your file writing tool once; do not run shell commands. If cancelled, do not retry. No other files or services.'
    )
    await app.approval()
    const request = permissionRequests(await app.records()).at(-1)
    await stop(app)
    await assertApprovedModel(app)
    const wire = await app.records()
    assert.deepEqual(
      wire.filter((r) => r.direction === 'out' && r.message.id === request.id).map((r) => r.message.result?.outcome),
      [{ outcome: 'cancelled' }],
      'the pending request was answered as cancelled'
    )
    assert.equal(await exists(target), false, 'the stopped write created nothing')
    assert.equal(await app.browser.$('[aria-label="Approval request"]').isExisting(), false)
    assert.equal(saved(app).requests.at(-1).status, 'cancelled')
    return 'Stop during a pending native approval cancelled the request, wrote no file and saved an interrupted Turn'
  },
  async AL5(app) {
    await app.send(
      "Run exactly this shell command in the foreground as a cancellation test: /bin/sh -c 'echo $$ > command.pid; /bin/sleep 120 & echo $! > sleeper.pid; wait'. Run it in this workspace and wait for it to finish; do not run it in the background. No other operations or services. Ask any required permission normally."
    )
    const sleeper = join(app.workspace, 'sleeper.pid')
    await answerApprovals(app, 'Allow once', () => exists(sleeper))
    assert.ok(await exists(sleeper), `the command started: ${await app.browser.$('body').getText()}`)
    const pids = await Promise.all(
      ['command.pid', 'sleeper.pid'].map(async (name) =>
        Number((await readFile(join(app.workspace, name), 'utf8')).trim())
      )
    )
    assert.ok(
      pids.every((pid) => pid > 1 && alive(pid)),
      'the command and its child run before Stop'
    )
    await app.capture('before-stop')
    await stop(app)
    await assertApprovedModel(app)
    for (const pid of pids) await until(() => !alive(pid), `command process ${pid} gone`, 10000)
    app.result.descendantPids = pids
    return 'Stop during a running native command interrupted the Turn and ended its shell and sleep processes'
  },
  async AL6(app) {
    await app.send(
      'Before doing anything, ask me a multiple-choice question with exactly two options, Amber and Blue, using your tool for asking the user a question. The question is: Which color? Wait for my answer through that tool, then reply with only the color I chose. Do not infer my answer. No files, commands or services.'
    )
    const card = app.browser.$('[data-question-request]')
    const shown = await until(
      async () => {
        if (await card.isDisplayed()) return 'question'
        return ['completed', 'failed', 'interrupted'].includes(await app.state()) ? 'ended' : false
      },
      'a native question or the end of the Turn',
      180000
    )
    await assertApprovedModel(app)
    assert.equal(shown, 'question', `Antigravity sent no question request: ${await app.text()}`)
    await app.capture('question')
    await card.$('[role="radio"]*=Amber').click()
    await card.$('button=Submit').click()
    await app.terminal('completed')
    assert.match(await app.text(), /Amber/i)
    const { form, answer } = answeredForm(await app.records())
    assert.equal(answer?.action, 'accept')
    const [[key, chosen], ...others] = Object.entries(answer.content)
    assert.deepEqual(others, [], 'one answer to the one question')
    assert.equal(
      form.params.requestedSchema.properties[key].oneOf.find((option) => option.const === chosen)?.title,
      'Amber',
      'the chosen answer reached the native form'
    )
    assert.match(await app.browser.$('[data-question-receipt]').getText(), /Amber/)
    return 'A genuine native question form was shown and the chosen answer reached it'
  }
}

export async function runAntigravityAcceptance({ service, binary, run, only, live: liveRun = false }) {
  const selected = liveRun ? live : Object.keys(scripted)
  assert.ok(!only || selected.includes(only), `Unknown Antigravity case ${only}`)
  const results = []
  const failures = []
  for (const id of selected) {
    if (only && only !== id) continue
    const app = new AntigravityApp(service, binary, run, id, scripted[id] ?? 'text', liveRun)
    // Keep unrelated CLI transcripts out of the live usage comparison.
    if (id === 'AL1') app.environment.CODEX_HOME = join(app.output, 'empty-codex-home')
    try {
      await app.run(async () => {
        await app.setup()
        app.result.assertions.push(await cases[id](app))
        app.result.wire = await app.records()
      })
    } catch (error) {
      // A live case spends real provider calls, so a live run stops at its first failure.
      if (liveRun) throw error
      failures.push(`${id}: ${error.message}`)
    } finally {
      results.push(app.result)
      await writeFile(join(run, 'results.json'), JSON.stringify(results, null, 2))
    }
  }
  if (failures.length) throw new Error(`Failed cases: ${failures.join('; ')}`)
}
