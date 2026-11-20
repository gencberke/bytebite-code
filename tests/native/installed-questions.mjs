import assert from 'node:assert/strict'
import { mkdir, writeFile } from 'node:fs/promises'
import { join } from 'node:path'
import { ClaudeApp } from './claude-app.mjs'
import { CodexApp, until, waitForHistoryContent } from './codex-app.mjs'
import { inspect } from './durable-history.mjs'
import { chooseMode, planning } from './work-modes.mjs'

const prompt =
  'Before doing anything else, ask the single non-secret question "Which color?" with the native question tool, header "Color", and choices Amber and Blue with a short description for each. Wait for my answer through the tool and use the chosen color in a short plan for organizing an imaginary board. If your native plan proposal is available, submit the plan and stop. Do not write workspace files, run commands, use network tools, or start subagents.'

const question = (app) => app.browser.$('[data-question-request]')
const receipt = (app) => app.browser.$('[data-question-receipt]')

/** Recheck the actual connected selection after changing work mode and before Send. */
async function confirmAuthorizedSelection(app, claude) {
  const requested = claude
    ? { model: 'haiku', resolvedModel: 'claude-haiku-5-5', effort: 'medium' }
    : { model: 'gpt-6-luna', effort: 'medium' }
  assert.deepEqual(app.result.requestedModel, requested, 'installed catalog resolved the authorized model')
  const provider = claude ? 'Claude' : 'Codex'
  const picker = app.browser.$(`button[aria-label="Model and options, ${provider}"]`)
  assert.match(await picker.getText(), /·\s*Medium(?:\s|$)/i, 'the draft still selects medium effort')
  await picker.click()
  const search = app.browser.$('input[placeholder="Search models"]')
  try {
    await search.setValue(requested.model)
    const selected = await until(async () => {
      for (const item of await app.browser.$$('[role="option"]')) {
        const value = (await item.getAttribute('data-value'))?.trim()
        if (value?.endsWith(` ${requested.model}`) && (await item.$('svg.lucide-check').isDisplayed())) return value
      }
    }, 'the authorized model is selected in the connected draft')
    app.result.preflight = { ...requested, selected }
  } finally {
    await app.browser.keys('Escape')
  }
  await search.waitForExist({ reverse: true })
  assert.deepEqual(inspect(app).history.sessions, [], 'preflight did not launch any Turn')
}

async function answerNativeQuestion(app) {
  const reached = await until(
    async () => {
      if (await question(app).isDisplayed()) return 'question'
      if (await app.browser.$('[aria-label="Approval request"]').isDisplayed()) return 'unexpected approval'
      if (['completed', 'failed', 'interrupted'].includes(await app.state())) return 'finished without the question'
      return false
    },
    'installed provider question or terminal Turn',
    180000
  )
  assert.equal(reached, 'question')
  assert.match(await question(app).getText(), /Which color\?/)
  assert.equal(await question(app).$('button[aria-label="Cancel request"]').isExisting(), false)
  assert.equal(await app.browser.$('button[aria-label="Stop the agent"]').isDisplayed(), true)
  await question(app).$('[role="radio"]*=Blue').waitForDisplayed()
  const requestId = await question(app).getAttribute('data-question-request')
  await app.capture('installed-question')
  await question(app).$('[role="radio"]*=Amber').click()
  await question(app).$('button=Submit').click()
  const settled = await until(
    async () => {
      if (await app.browser.$('[aria-label="Approval request"]').isDisplayed()) return 'unexpected approval'
      if (
        (await question(app).isDisplayed()) &&
        (await question(app).getAttribute('data-question-request')) !== requestId
      )
        return 'unexpected additional question'
      const status = await app.state()
      return ['completed', 'failed', 'interrupted'].includes(status) ? status : false
    },
    'installed question settlement',
    180000
  )
  assert.equal(settled, 'completed')
  await app.terminal('completed', { expand: false })
  const turn = app.browser.$('[data-slot="turn-bar"]')
  if ((await turn.getAttribute('aria-expanded')) === 'false') await turn.click()
  await waitForHistoryContent(app.browser)
  await receipt(app).waitForDisplayed()
  assert.equal(await question(app).isExisting(), false)
  assert.match(await receipt(app).getText(), /Amber/)
  await app.capture('installed-question-receipt')
}

function codexEvidence(wire) {
  const turns = wire.filter((record) => record.direction === 'out' && record.message.method === 'turn/start')
  assert.equal(turns.length, 1, 'exactly one installed Codex Turn')
  const args = turns[0].message.params
  assert.equal(args.model, 'gpt-6-luna')
  assert.equal(args.effort, 'medium')
  assert.equal(args.collaborationMode.mode, 'plan')
  assert.equal(args.sandboxPolicy.type, 'readOnly')
  const asked = wire.find(
    (record) => record.direction === 'in' && record.message.method === 'item/tool/requestUserInput'
  )?.message
  assert.ok(
    asked?.params?.questions?.every((item) => item.isSecret === false),
    'a supported non-secret request arrived'
  )
  const native = asked.params.questions.find((item) => item.question === 'Which color?')
  assert.ok(native)
  const answers = wire.filter((record) => record.direction === 'out' && record.message.result?.answers)
  assert.equal(answers.length, 1, 'only one answer was sent')
  assert.equal(answers[0].message.id, asked.id)
  assert.deepEqual(answers[0].message.result.answers[native.id]?.answers, ['Amber'])
  return { request: asked.id, answer: 'Amber', model: args.model, effort: args.effort }
}

function claudeEvidence(wire) {
  const work = wire.filter(
    (record) =>
      record.direction === 'spawn' &&
      record.message.args.includes('--permission-mode') &&
      !record.message.args.includes('--tools')
  )
  assert.equal(work.length, 1, 'exactly one installed Claude Turn')
  const args = work[0].message.args
  for (const [option, value] of [
    ['--model', 'haiku'],
    ['--effort', 'medium'],
    ['--permission-mode', 'plan']
  ])
    assert.equal(args[args.indexOf(option) + 1], value, option)
  const request = (tool) =>
    wire.find(
      (record) =>
        record.direction === 'in' &&
        record.message.type === 'control_request' &&
        record.message.request?.tool_name === tool
    )?.message
  const replies = (id) =>
    wire.filter((record) => record.direction === 'out' && record.message.response?.request_id === id)
  const asked = request('AskUserQuestion')
  assert.ok(asked)
  const answers = replies(asked.request_id)
  assert.equal(answers.length, 1, 'only one answer was sent')
  assert.equal(answers[0].message.response.response.updatedInput.answers['Which color?'], 'Amber')
  const proposed = request('ExitPlanMode')
  assert.ok(proposed?.request?.input?.plan, 'Claude submitted a native plan proposal')
  const transitions = replies(proposed.request_id)
  assert.equal(transitions.length, 1)
  assert.equal(transitions[0].message.response.response.behavior, 'deny', 'approval cannot silently change the mode')
  return {
    request: asked.request_id,
    answer: 'Amber',
    modeRequest: proposed.request_id,
    model: 'claude-haiku-5-5',
    effort: 'medium'
  }
}

export async function runInstalledQuestions({ service, binary, run, only }) {
  assert.ok(only === 'codex' || only === 'claude', 'Choose one installed question provider')
  await mkdir(run, { recursive: true })
  const claude = only === 'claude'
  const id = `live-question-${only}`
  const app = claude
    ? new ClaudeApp(service, binary, run, id, 'question', true)
    : new CodexApp(service, binary, run, id, 'ordinary', true)
  try {
    await app.run(async () => {
      await app.setup()
      await chooseMode(app, claude ? 'Manual' : 'Read only')
      await planning(app, true)
      await confirmAuthorizedSelection(app, claude)
      await app.send(prompt)
      await answerNativeQuestion(app)
      const wire = await app.records()
      app.result.question = claude ? claudeEvidence(wire) : codexEvidence(wire)
      const [session] = inspect(app).history.sessions
      assert.equal(session.turns.length, 1)
      assert.equal(session.requests.length, 1, 'a plan proposal is separate from the question receipt')
      if (claude) {
        assert.equal(session.requests[0].status, 'resolved')
        assert.match(await receipt(app).getText(), /Resolved/)
        await app.browser.$('[data-slot="plan-card"]').waitForDisplayed()
        app.result.assertions.push('Claude preserved the proposed Plan and denied the native mode transition.')
      } else {
        assert.equal(session.requests[0].status, 'expired')
        assert.equal(session.requests[0].uncertain, true)
        assert.match(await receipt(app).getText(), /No longer answerable/)
        assert.match(await receipt(app).getText(), /The answer may not have reached the provider/)
      }
      app.result.assertions.push(
        'One installed Plan Turn used the authorized model and effort. A real question displayed the offered choices and Stop. The explicit answer reached its matching native request once and the saved receipt explained its outcome.'
      )
    })
  } finally {
    await writeFile(join(run, 'results.json'), JSON.stringify([app.result], null, 2))
  }
}
