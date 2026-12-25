import assert from 'node:assert/strict'
import { execFileSync, spawnSync } from 'node:child_process'
import { mkdirSync, mkdtempSync, rmSync, writeFileSync } from 'node:fs'
import { tmpdir } from 'node:os'
import { dirname, join } from 'node:path'
import { test } from 'node:test'
import { fileURLToPath } from 'node:url'

const capture = fileURLToPath(new URL('../../scripts/ui-capture.mjs', import.meta.url))
const check = fileURLToPath(new URL('../../scripts/check.mjs', import.meta.url))

function gallery(t) {
  const cwd = mkdtempSync(join(tmpdir(), 'fixture-impact-'))
  t.after(() => rmSync(cwd, { recursive: true, force: true }))
  const git = (...args) => execFileSync('git', args, { cwd })
  const file = (name) => join(cwd, 'apps/desktop/src', name)
  const edit = (name, content) => {
    mkdirSync(dirname(file(name)), { recursive: true })
    writeFileSync(file(name), content)
  }
  const run = (script, ...args) => execFileSync(process.execPath, [script, ...args], { cwd, encoding: 'utf8' }).trim()
  const list = (...args) => run(capture, '--affected', '--list', ...args)
  git('init', '--quiet')
  edit('row.tsx', 'export const Row = () => <span />')
  edit('group/index.ts', "export { Row } from '../row'")
  edit('a.fixture.tsx', "import { Row } from '@/group'; export const state = <Row />")
  edit('b.fixture.tsx', "export const state = () => import('./row')")
  edit('unrelated.fixture.tsx', "import type { Row } from './row'; export const other = 2")
  edit('../package.json', JSON.stringify({ version: '1.0.0', dependencies: { react: '19' } }))
  git('add', '.')
  git(
    '-c',
    'user.name=Test',
    '-c',
    'user.email=test@example.org',
    '-c',
    'commit.gpgsign=false',
    'commit',
    '--quiet',
    '-m',
    'Initial previews'
  )
  return { cwd, git, file, edit, list, run }
}

test('quick checks and the browser-free list follow staged imports, lazy consumers and re-exports', (t) => {
  const { git, file, edit, list, run } = gallery(t)
  edit('row.tsx', 'export const Row = () => <button />')
  git('add', file('row.tsx'))
  edit('new.fixture.tsx', 'export const state = 1')
  assert.equal(list().replaceAll('\r', ''), 'a\nb')
  assert.match(run(check, '--quick', '--dry-run'), /2 affected preview.*a, b/)
  assert.equal(list('--base', 'HEAD').replaceAll('\r', ''), 'a\nb\nnew')
  assert.equal(list('--only', 'fixtures/b'), 'b')
})

test('shared styles include every preview and removed fixtures remain visible', (t) => {
  const { cwd, edit, file, list } = gallery(t)
  edit('styles/main.css', 'body{}')
  assert.equal(list().replaceAll('\r', ''), 'a\nb\nunrelated')
  rmSync(file('b.fixture.tsx'))
  const report = spawnSync(process.execPath, [capture, '--list', '--affected'], { cwd, encoding: 'utf8' })
  assert.equal(report.status, 0)
  assert.match(report.stderr, /Removed previews.*: b/)
  assert.equal(report.stdout.trim().replaceAll('\r', ''), 'a\nunrelated')
})

test('a capture with no matches stops before looking for Chrome', (t) => {
  const { cwd } = gallery(t)
  const result = spawnSync(process.execPath, [capture, '--affected', '--chrome', 'absent'], { cwd, encoding: 'utf8' })
  assert.notEqual(result.status, 0)
  assert.match(result.stderr, /No matching previews/)
})

test('desktop dependencies and the workspace lock cover the gallery while version bumps stay narrow', (t) => {
  const { edit, list } = gallery(t)
  const all = 'a\nb\nunrelated'
  edit('../package.json', JSON.stringify({ version: '1.0.1', dependencies: { react: '19' } }))
  assert.match(list(), /No matching previews/)
  edit('../package.json', JSON.stringify({ version: '1.0.1', dependencies: { react: '20' } }))
  assert.equal(list().replaceAll('\r', ''), all)
  edit('../package.json', JSON.stringify({ version: '1.0.0', dependencies: { react: '19' } }))
  edit('../../../pnpm-lock.yaml', 'changed')
  assert.equal(list().replaceAll('\r', ''), all)
})
