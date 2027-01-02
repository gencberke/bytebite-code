import assert from 'node:assert/strict'
import { registerHooks } from 'node:module'
import test from 'node:test'
import type { SessionSummary } from '../src/generated/contracts'

registerHooks({
  load(url, context, nextLoad) {
    if (url.endsWith('.svg')) return { format: 'module', source: 'export default ""', shortCircuit: true }
    return nextLoad(url, context)
  }
})

test("a card's latest reply drops Markdown marks and keeps code and commands as written", async () => {
  const { sessionRow } = await import('../src/screens/session-list-mapping')
  const reply = (latestTurnPreview: string, pendingRequests = 0) =>
    sessionRow({
      title: 'Session',
      provider: 'codex',
      queue: { paused: false, entries: [] },
      pendingRequests,
      pendingQuestions: 0,
      latestTurnPreview
    } as unknown as SessionSummary).preview

  for (const [line, shown] of [
    ['**ByteBite Code Native 0.5.0 kuruldu.** Uygulama açık.', 'ByteBite Code Native 0.5.0 kuruldu. Uygulama açık.'],
    // The engine's cut can take the closing half.
    ['**Her versiyon yükseltmede 84 dakika', 'Her versiyon yükseltmede 84 dakika'],
    ['Archived bölümünü düzelttim ve `gen-41', 'Archived bölümünü düzelttim ve gen-41'],
    ['See [the plan](docs/plan.md) and [status](docs/sta', 'See the plan and status'],
    ['## Result **Fixed `a_b` in *two* places**', 'Result Fixed a_b in two places'],
    ['- [x] Run `__init__` over `src/**/*.ts`', 'Run __init__ over src/**/*.ts'],
    ['snake_case_name, 2 * 3 * 4 and src/**/*.ts stay', 'snake_case_name, 2 * 3 * 4 and src/**/*.ts stay']
  ] as const)
    assert.equal(reply(line), shown)

  assert.equal(reply('```'), undefined)
  const command = 'Wants to run echo `date` **/*.ts __tests__'
  assert.equal(reply(command, 1), command)
})
