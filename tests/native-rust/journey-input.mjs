// Export on a Node host, then pass the JSON and the same case name to linux-flow.sh.
// After collection, --check reads only the private run directory. Neither mode launches an app.
import assert from 'node:assert/strict'
import { readFile, writeFile } from 'node:fs/promises'
import { join } from 'node:path'
import { parseArgs } from 'node:util'
import { checkDelivery, journeys, windowCommandSteps } from './journeys.mjs'

const { positionals, values } = parseArgs({
  allowPositionals: true,
  options: { out: { type: 'string' }, check: { type: 'string' } }
})
const [name, platform] = positionals
assert.equal(positionals.length, 2, 'expected CASE PLATFORM [--out FILE | --check RUN_DIRECTORY]')
assert.ok(['linux', 'darwin', 'win32'].includes(platform), 'expected linux, darwin or win32')
assert.ok(
  ['session-keys', 'session-preview', 'window-commands', 'settings-retry', 'local-log', 'screens', 'welcome'].includes(
    name
  ),
  'unsupported case'
)
const steps = name === 'window-commands' ? windowCommandSteps(platform) : journeys[name].steps

if (values.check !== undefined) {
  assert.ok(values.check && values.out === undefined, 'check needs a run directory')
  const read = (file) => readFile(join(values.check, file), 'utf8')
  const lines = async (file) => (await read(file)).trim().split(/\r?\n/).map(JSON.parse)
  const run = JSON.parse(await read('run.json'))
  assert.equal(run.platform, platform, 'wrong target platform')
  assert.equal(run.options.case, name, 'wrong journey')
  assert.deepEqual(JSON.parse(await read('steps.json')), steps, 'different journey input')
  const { stream, reply } = journeys[name]
  if (stream || reply) {
    assert.deepEqual(
      JSON.parse(await read('control/measure-stream.json')),
      stream ?? { reply, fragments: 1, perTick: 1 }
    )
  }
  const events = await lines('evidence/events.jsonl')
  assert.equal(events.pop()?.result, 'passed')
  assert.equal(events.length, steps.length)
  for (const [index, event] of events.entries()) {
    assert.equal(event.protocol, 'BYTEBITE_CODE_NATIVE_RELEASE_DRIVER_V1')
    assert.equal(event.index, index)
    assert.equal(event.op, steps[index].op)
  }
  const providerDispatches = checkDelivery(name, await lines('trace/codex.jsonl'), events)
  console.log(
    JSON.stringify({
      name,
      platform,
      result: 'passed',
      steps: steps.length,
      frames: journeys[name].frames,
      providerDispatches
    })
  )
} else if (values.out !== undefined) {
  await writeFile(values.out, JSON.stringify(steps), { flag: 'wx', mode: 0o600 })
} else {
  console.log(JSON.stringify(steps))
}
