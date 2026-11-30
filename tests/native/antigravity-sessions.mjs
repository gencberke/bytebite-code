import assert from 'node:assert/strict'
import { readFile, writeFile } from 'node:fs/promises'
import { join } from 'node:path'
import { AntigravityApp } from './antigravity-app.mjs'
import { exists } from './codex-app.mjs'

// Scripted cases name the Antigravity peer scenario they run against.
const scripted = {
  AG1: 'approval'
}

export async function runAntigravityAcceptance({ service, binary, run, only }) {
  const cases = Object.keys(scripted)
  assert.ok(!only || cases.includes(only), `Unknown Antigravity case ${only}`)
  const results = []
  const failures = []
  for (const id of cases) {
    if (only && only !== id) continue
    const app = new AntigravityApp(service, binary, run, id, scripted[id])
    try {
      await app.run(async () => {
        await app.setup()
        if (id === 'AG1') {
          await app.send('Write hello.txt.')
          const card = await app.approval()
          assert.match(card, /hello\.txt/)
          assert.equal(await exists(join(app.workspace, 'hello.txt')), false, 'nothing is written before the answer')
          await app.choose('Allow once')
          await app.terminal('completed')
          assert.match(app.result.finalText, /Wrote hello\.txt\./)
          assert.equal(await readFile(join(app.workspace, 'hello.txt'), 'utf8'), 'hi\n')
          const wire = await app.records()
          const answers = wire.filter((frame) => frame.result?.outcome)
          assert.deepEqual(
            answers.map((frame) => frame.result.outcome),
            [{ outcome: 'selected', optionId: 'allow' }],
            'one answer, the one-time permission'
          )
          assert.equal(wire.filter((frame) => frame.method === 'session/new').length, 1)
          assert.equal(await exists(join(app.control, 'violation')), false, 'the peer saw no protocol violation')
          app.result.assertions.push(
            'Antigravity chosen in the picker; its edit approval was shown, Allow once reached the peer as the one-time option and the Turn completed with its reply'
          )
        }
        app.result.wire = await app.records()
      })
    } catch (error) {
      failures.push(`${id}: ${error.message}`)
    } finally {
      results.push(app.result)
      await writeFile(join(run, 'results.json'), JSON.stringify(results, null, 2))
    }
  }
  if (failures.length) throw new Error(`Failed cases: ${failures.join('; ')}`)
}
