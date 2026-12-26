import assert from 'node:assert/strict'
import { test } from 'node:test'
import {
  parseEngineSelection,
  resolveEngineSuite,
  listedEngineTests,
  shardEngineTests,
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

test('independent runners cover every test once even when Cargo emits suites in a different order', () => {
  const suites = [
    { id: 'one::process', tests: ['nested::case', 'case', 'case_longer', 'other'] },
    { id: 'two::process', tests: ['case', 'alpha', 'beta'] },
    { id: 'empty', tests: [] }
  ]
  const names = (items) => items.flatMap(({ id, tests }) => tests.map((name) => id + '::' + name)).sort()
  const reversed = suites.toReversed().map(({ id, tests }) => ({ id, tests: tests.toReversed() }))
  const shards = ['1/3', '2/3', '3/3'].map((part, i) =>
    shardEngineTests(i % 2 ? reversed : suites, parseEngineSelection(['--shard', part]).shard)
  )
  assert.deepEqual(names(shards.flat()), names(suites))
  assert.ok(shards.every((items) => items.some((item) => item.id === 'one::process')))
  assert.throws(() => shardEngineTests(suites, { index: 8, count: 8 }), /Empty engine shard/)
  for (const invalid of ['0/3', '2/1', '1/0', '2', '2/3/4', '1.5/3', '1/NaN'])
    assert.throws(() => parseEngineSelection(['--shard', invalid]), /Invalid engine shard/)
  assert.throws(() => parseEngineSelection(['--shard', '1/2', '--suite', 'process']), /Invalid engine shard/)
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
      tests: listedEngineTests('queue::shutdown: test\r\nqueue::shutdown_later: test\n\n2 tests, 0 benchmarks\n')
    },
    { id: 'bytebite-code-runtime::bytebite_code_runtime', tests: ['runtime::shutdown'] }
  ]
  assert.throws(() => selectEngineTest(suites, 'shutdown'), /Ambiguous engine test/)
  assert.throws(() => selectEngineTest(suites, 'shut'), /Unknown engine test/)
  assert.equal(selectEngineTest(suites.slice(0, 1), 'shutdown').test, 'queue::shutdown')
  suites[0].tests.push('outer::queue::shutdown')
  assert.equal(selectEngineTest(suites, 'queue::shutdown').test, 'queue::shutdown')
})
