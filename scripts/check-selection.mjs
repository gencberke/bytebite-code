// Everyday checks opt in by path. New aggregate steps, unknown paths and a
// clean tree must never turn a commit into a workspace build or a suite run.
import { existsSync } from 'node:fs'
import { posix } from 'node:path'
import { formatPaths } from './format-paths.mjs'

const applies = {
  documentation:
    /^(docs\/|\.claude\/.*\.md$|\.github\/(ISSUE_TEMPLATE\/|pull_request_template\.md$)|[^/]+\.md$|scripts\/documentation-check\.mjs$)/,
  'rust-boundaries': /(^|\/)Cargo\.toml$|^scripts\/rust-boundaries\.mjs$/,
  'rust-format': /\.rs$|(^|\/)\.?rustfmt\.toml$/,
  'ui-typecheck':
    /^(apps\/desktop\/((src|tests|cosmos)\/.*\.tsx?|(?:cosmos\.)?vite\.config\.ts|tsconfig[^/]*\.json)|tests\/app\/.*\.(mjs|ts))$/,
  'ui-system': /^scripts\/ui-system-check\.mjs$/
}

export function selectSteps(names, paths) {
  const run = []
  const skipped = []
  for (const name of names) {
    const rule = applies[name]
    if (rule && paths.some((path) => rule.test(path))) run.push(name)
    else skipped.push({ name, reason: rule ? 'no matching path' : 'outside the focused commit check' })
  }
  return { run, skipped }
}

// Focused tooling tests whose names differ from the files they exercise.
const toolingTests = new Map([
  ['.codex/config.toml', ['agent-guard']],
  ['.claude/settings.json', ['agent-guard']],
  ['scripts/check.mjs', ['check-selection', 'check-outcome', 'fixture-impact']],
  ['scripts/release-checks.mjs', ['check-selection']],
  ['scripts/arch-package.mjs', ['linux-package']],
  ['scripts/update-package.mjs', ['linux-package', 'verify-release']],
  ['tests/remote/private-exchange.mjs', ['remote-exchange']],
  ['scripts/ui-capture.mjs', ['fixture-impact']],
  ['scripts/source-identity.mjs', ['check-selection', 'fixture-impact']],
  ['scripts/toolchain.mjs', ['check-outcome']],
  ['scripts/engine-integration.mjs', ['engine-test-selection']],
  ['scripts/process-staging.mjs', ['native-arguments']],
  ['scripts/measurement-arguments.mjs', ['native-measure']],
  ['scripts/measurement-summary.mjs', ['native-measure']],
  ['scripts/measure-matrix-lib.mjs', ['measure-matrix']],
  ['scripts/test-suite-lib.mjs', ['test-suite']],
  ['scripts/windows-package-contract.mjs', ['windows-package']],
  ['apps/desktop/src-tauri/tauri.conf.json', ['windows-package']],
  ['apps/desktop/src-tauri/tauri.windows.conf.json', ['windows-package']],
  ['tests/domain-manifest.mjs', ['test-suite']],
  ['tests/native/fixture-pair.mjs', ['native-fixture-pair']]
])

// Only dedicated files. Shared imports (contracts, the session screen, etc.)
// reach dozens of suites. Their affected flows are chosen by behavior.
function testFiles(paths) {
  const files = new Set()
  for (const path of paths) {
    if (/^(tests\/(app|tooling)\/[\w.-]+\.test\.mjs|apps\/desktop\/tests\/[\w.-]+\.test\.tsx)$/.test(path))
      files.add(path)
    if (/^apps\/desktop\/src\/(?:[^/]+\/)*[\w.-]+\.tsx?$/.test(path)) {
      const { name } = posix.parse(path)
      files.add(`tests/app/${name}.test.mjs`)
      files.add(`apps/desktop/tests/${name}.test.tsx`)
    }
    if (/^scripts\/[\w-]+\.mjs$/.test(path)) files.add(`tests/tooling/${posix.parse(path).name}.test.mjs`)
    for (const name of toolingTests.get(path) ?? []) files.add(`tests/tooling/${name}.test.mjs`)
  }
  return [...files].filter(existsSync)
}

export function fileChecks(paths, staged) {
  if (!paths.length) return []
  const steps = [['whitespace', 'git', ['diff', '--check', staged ? '--cached' : 'HEAD']]]
  const present = paths.filter(existsSync)
  const format = present.filter((path) => formatPaths.some((pattern) => posix.matchesGlob(path, pattern)))
  const ui = present.filter((path) => /^apps\/desktop\/src\/(?!generated\/).*\.tsx?$/.test(path))
  const lint = [...ui, ...present.filter((path) => /^((scripts|tests)\/.*\.mjs|eslint\.config\.mjs)$/.test(path))]
  if (format.length) steps.push(['changed-format', 'pnpm', ['exec', 'prettier', '--check', '--', ...format]])
  if (lint.length) steps.push(['changed-lint', 'pnpm', ['exec', 'eslint', '--', ...lint]])
  if (ui.length && !paths.includes('scripts/ui-system-check.mjs'))
    steps.push(['changed-ui-system', 'pnpm', ['check:ui', ...ui]])
  // One coordinator per runner. Node still starts a fresh, guarded process
  // per file, one at a time. Do not repeatedly start pnpm and tsx per file.
  const tests = testFiles(paths)
  const node = tests.filter((file) => !file.startsWith('apps/desktop/'))
  const uiTests = tests
    .filter((file) => file.startsWith('apps/desktop/'))
    .map((file) => file.slice('apps/desktop/'.length))
  if (node.length)
    steps.push([
      'changed-node-tests',
      'node',
      ['--import', './tests/runaway-guard.mjs', '--test', '--test-concurrency=1', ...node]
    ])
  if (uiTests.length) steps.push(['changed-ui-tests', 'pnpm', ['--dir', 'apps/desktop', 'test:file', ...uiTests]])
  return steps
}
