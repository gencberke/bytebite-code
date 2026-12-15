import assert from 'node:assert/strict'
import { test } from 'node:test'
import {
  parseEngineSelection,
  resolveEngineSuite,
  listedEngineTests,
  selectEngineTest
} from '../../scripts/engine-test-selection.mjs'

test('invalid or incomplete CLI selectors cannot silently run the aggregate', () => {
  for (const args of [
    ['--unknown'],
    ['--suite'],
    ['--test', '--suite'],
    ['--suite', 'a', '--suite', 'b'],
    ['--test', ' ']
  ]) {
    assert.throws(() => parseEngineSelection(args), /Invalid engine test arguments/)
  }
  assert.deepEqual(parseEngineSelection(['--suite', 'queue_questions', '--test', 'fifo']), {
    suite: 'queue_questions',
    test: 'fifo'
  })
  assert.deepEqual(parseEngineSelection([]), {})
})

test('suite selection rejects ambiguous target names and resolves a qualified target or package library', () => {
  const packages = [
    {
      name: 'bytebite-code-codex',
      targets: [
        { name: 'process', kind: ['test'], test: true },
        { name: 'bytebite_code_codex', kind: ['lib'], test: true }
      ]
    },
    { name: 'bytebite-code-claude', targets: [{ name: 'process', kind: ['test'], test: true }] }
  ]
  assert.throws(() => resolveEngineSuite(packages, 'process'), /Ambiguous.*bytebite-code-codex::process/s)
  assert.throws(() => resolveEngineSuite(packages, 'missing'), /Unknown engine suite/)
  assert.equal(resolveEngineSuite(packages, 'bytebite-code-claude::process').package, 'bytebite-code-claude')
  assert.equal(resolveEngineSuite(packages, 'bytebite-code-codex').target.kind[0], 'lib')
})

test('test discovery requires one exact or module-qualified match instead of a zero-test or substring pass', () => {
  const suites = [
    {
      id: 'bytebite-code-engine::bytebite_code_engine',
      tests: listedEngineTests('queue::shutdown: test\nqueue::shutdown_later: test\n\n2 tests, 0 benchmarks\n')
    },
    { id: 'bytebite-code-runtime::bytebite_code_runtime', tests: ['runtime::shutdown'] }
  ]
  assert.throws(() => selectEngineTest(suites, 'shutdown'), /Ambiguous engine test/)
  assert.throws(() => selectEngineTest(suites, 'shut'), /Unknown engine test/)
  assert.equal(selectEngineTest(suites.slice(0, 1), 'shutdown').test, 'queue::shutdown')
  suites[0].tests.push('outer::queue::shutdown')
  assert.equal(selectEngineTest(suites, 'queue::shutdown').test, 'queue::shutdown')
})
