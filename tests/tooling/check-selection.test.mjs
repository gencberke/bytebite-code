import assert from 'node:assert/strict'
import { execFileSync } from 'node:child_process'
import { mkdirSync, mkdtempSync, rmSync, writeFileSync } from 'node:fs'
import { tmpdir } from 'node:os'
import { join } from 'node:path'
import { test } from 'node:test'
import { fileURLToPath } from 'node:url'
import { fileChecks, selectSteps } from '../../scripts/check-selection.mjs'
import { releaseChecks } from '../../scripts/release-checks.mjs'
import { parseEngineSelection } from '../../scripts/engine-test-selection.mjs'

const suites = ['tooling-tests', 'app-tests', 'ui-component-tests', 'engine-integration', 'normal-host', 'rust-lint']

test('each release platform covers the complete non-window plan once and focused runs stay small', () => {
  const runner = fileURLToPath(new URL('../../scripts/check.mjs', import.meta.url))
  const plan = (...flags) =>
    execFileSync(process.execPath, [runner, '--dry-run', ...flags], { encoding: 'utf8', stdio: 'pipe' })
      .trim()
      .split('\n')
  const all = plan('--quick', '--all')
  const jobs = releaseChecks(false).include
  const focused = releaseChecks(true).include
  const platforms = ['macos-15', 'windows-2025']
  assert.deepEqual(
    focused,
    platforms.map((runner) => ({ runner, group: 'focused' }))
  )
  for (const platform of platforms) {
    const checks = jobs.filter((job) => job.runner === platform)
    const shards = checks
      .filter((job) => job.group === 'engine')
      .map(({ shard }) => parseEngineSelection(['--shard', shard]).shard)
    assert.ok(shards.length > 1)
    assert.deepEqual(
      shards,
      shards.map((_, i) => ({ index: i + 1, count: shards.length }))
    )
    const others = checks
      .filter((job) => job.group !== 'engine')
      .flatMap(({ group }) => plan('--quick', '--release-group=' + group))
    assert.deepEqual([...others, 'engine-integration: pnpm test:engine'].sort(), all.toSorted())
  }
  assert.throws(() => plan('--release-group=quality'))
  assert.throws(() => plan('--quick', '--release-group=unknown'))
  assert.throws(() => plan('--quick', '--all', '--release-group=components'))
})

test('an icon change, an unknown path and a clean tree cannot start a full suite or compile the host', () => {
  const icon = ['apps/desktop/src-tauri/icons/AppIcon.icns', 'scripts/build-app-icon.mjs', 'docs/design/surfaces.md']
  for (const paths of [icon, ['new-tool/config'], [], ['Cargo.lock'], ['apps/desktop/src/screens/session-screen.tsx']])
    assert.deepEqual(selectSteps(suites, paths).run, [], paths.join(', '))
  assert.deepEqual(fileChecks([], false), [])
})

test('a Cosmos-only edit checks its types without expanding to a suite', () => {
  for (const path of ['apps/desktop/cosmos/button.cosmos.tsx', 'apps/desktop/cosmos.vite.config.ts']) {
    assert.deepEqual(selectSteps(['ui-typecheck', ...suites], [path]).run, ['ui-typecheck'])
  }
})

test('a mixed change retains the affected static checks and runs each dedicated test once', () => {
  const paths = [
    'docs/testing.md',
    'crates/bytebite-code-engine/src/lib.rs',
    'apps/desktop/src/app/history-diff-parser.ts',
    'tests/app/history-diff-parser.test.mjs',
    'apps/desktop/src/components/usage/usage-chart.tsx',
    'apps/desktop/tests/linux-desktop.test.tsx',
    '.codex/config.toml',
    '.claude/settings.json'
  ]
  const expected = ['documentation', 'rust-format', 'ui-typecheck']
  assert.deepEqual(selectSteps([...expected, 'ui-system', ...suites], paths).run, expected)
  const checks = fileChecks(paths, true)
  const ui = checks.find(([, , args]) => args.includes('check:ui'))
  assert.deepEqual(
    ui[2].slice(1),
    paths.filter((path) => path.startsWith('apps/desktop/src/'))
  )
  const runners = checks.filter(([, , args]) => args.includes('--test') || args.includes('test:file'))
  assert.equal(runners.length, 2)
  const files = runners.flatMap(([, , args]) => args.filter((arg) => arg.includes('.test.')))
  assert.deepEqual(files.sort(), [
    'tests/app/history-diff-parser.test.mjs',
    'tests/linux-desktop.test.tsx',
    'tests/tooling/agent-guard.test.mjs',
    'tests/usage-chart.test.tsx'
  ])
})

test('the commit plan ignores unrelated work and broad checks still require explicit flags', (t) => {
  const cwd = mkdtempSync(join(tmpdir(), 'commit-plan-'))
  t.after(() => rmSync(cwd, { recursive: true, force: true }))
  const git = (...args) => execFileSync('git', args, { cwd })
  const runner = fileURLToPath(new URL('../../scripts/check.mjs', import.meta.url))
  const plan = (...flags) => execFileSync(process.execPath, [runner, '--dry-run', ...flags], { cwd, encoding: 'utf8' })
  git('init', '--quiet')
  assert.doesNotMatch(plan('--quick'), /: (pnpm|cargo|node) /)
  mkdirSync(join(cwd, 'apps/desktop/src-tauri/icons'), { recursive: true })
  writeFileSync(join(cwd, 'apps/desktop/src-tauri/icons/icon.png'), 'asset')
  writeFileSync(join(cwd, 'unrelated.rs'), '')
  assert.match(plan('--quick'), /cargo fmt/)
  git('add', 'apps/desktop/src-tauri/icons/icon.png')
  const icon = plan('--quick')
  assert.match(icon, /git diff --check --cached/)
  assert.doesNotMatch(icon, /: (pnpm|cargo|node) /)
  const all = plan('--quick', '--all')
  assert.match(all, /test:engine/)
  assert.doesNotMatch(all, /test:native/)
  assert.match(plan(), /test:native/)
})

test('entry paths and changes to revision comparison select their checks', () => {
  for (const file of [
    '.claude/agents/design-reviewer.md',
    '.github/pull_request_template.md',
    '.github/ISSUE_TEMPLATE/feature.yml'
  ]) {
    assert.deepEqual(selectSteps(['documentation', ...suites], [file]).run, ['documentation'])
  }
  const steps = fileChecks(['scripts/source-identity.mjs'], true)
  assert.ok(steps.some(([, , args]) => args.includes('tests/tooling/fixture-impact.test.mjs')))
})
