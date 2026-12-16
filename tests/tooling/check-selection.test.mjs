import assert from 'node:assert/strict'
import { test } from 'node:test'
import { summaryLine } from '../../scripts/check-outcome.mjs'
import { selectSteps } from '../../scripts/check-selection.mjs'

const names = ['documentation', 'tooling-tests', 'rust-lint', 'ui-lint', 'ui-component-tests', 'engine-integration']
const skipped = (paths) => selectSteps(names, paths).skipped.map((step) => step.name)

test('a clean tree or a path outside the known areas runs every step', () => {
  assert.deepEqual(selectSteps(names, []), { run: names, skipped: [] })
  assert.deepEqual(skipped(['docs/status.md', 'scripts/check.mjs']), [])
  assert.deepEqual(skipped(['apps/desktop/package.json']), [])
  assert.deepEqual(skipped(['Cargo.lock']), [])
})

test('a documentation-only change runs the documentation check alone', () => {
  assert.deepEqual(selectSteps(names, ['docs/status.md', 'AGENTS.md']).run, ['documentation'])
  // A Markdown file inside source is not documentation.
  assert.deepEqual(skipped(['crates/bytebite-code-engine/README.md']), ['ui-component-tests'])
})

test('only the slow step of the untouched side is left out', () => {
  assert.deepEqual(skipped(['apps/desktop/src/app/session.ts', 'docs/status.md']), ['engine-integration'])
  assert.deepEqual(skipped(['tests/app/history.test.mjs']), ['engine-integration'])
  assert.deepEqual(skipped(['crates/bytebite-code-queue/src/lib.rs']), ['ui-component-tests'])
  assert.deepEqual(skipped(['apps/desktop/src-tauri/src/main.rs']), ['ui-component-tests'])
  // Generated contracts are UI source, so a wire change keeps both slow steps.
  assert.deepEqual(
    skipped(['crates/bytebite-code-contracts/src/lib.rs', 'apps/desktop/src/generated/contracts.ts']),
    []
  )
})

test('a quick summary names how many steps were left out', () => {
  const line = summaryLine([{ name: 'documentation', status: 'passed' }], true, [{ name: 'ui-lint', reason: 'x' }])
  assert.match(
    line,
    /All 1 checks passed \(native app run not included; 1 unaffected left out, --quick --all runs them\)\./
  )
})

test('agent settings run tooling checks even alongside documentation', () => {
  for (const path of ['.claude/settings.json', '.codex/config.toml'])
    assert.deepEqual(selectSteps(names, [path, 'docs/testing.md']).run, ['documentation', 'tooling-tests'])
  assert.deepEqual(skipped(['.codex/other-script.sh']), [])
})
