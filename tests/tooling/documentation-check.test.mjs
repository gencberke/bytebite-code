import assert from 'node:assert/strict'
import { spawnSync } from 'node:child_process'
import { mkdirSync, mkdtempSync, rmSync, writeFileSync } from 'node:fs'
import { tmpdir } from 'node:os'
import path from 'node:path'
import { test } from 'node:test'
import { fileURLToPath } from 'node:url'

const checker = fileURLToPath(new URL('../../scripts/documentation-check.mjs', import.meta.url))
const spec = '# Example\n\nStatus: agreed\n\n## Purpose\n\nSave the draft.\n\n## Acceptance\n\nReopen the saved draft.'
const entry = '- [Example](example.md)'

function publicFiles(root, contents = {}) {
  mkdirSync(path.join(root, '.github/ISSUE_TEMPLATE'), { recursive: true })
  for (const name of [
    'SECURITY.md',
    '.github/pull_request_template.md',
    ...['bug', 'feature', 'feedback'].map((name) => '.github/ISSUE_TEMPLATE/' + name + '.yml')
  ])
    writeFileSync(path.join(root, name), contents[name] ?? 'Example')
}

function check(t, body, index = entry, readme = '[Contribute](CONTRIBUTING.md)', publicContent) {
  const root = mkdtempSync(path.join(tmpdir(), 'bytebite-code-docs-'))
  t.after(() => rmSync(root, { recursive: true, force: true }))
  const write = (file, text) => writeFileSync(path.join(root, file), text)
  mkdirSync(path.join(root, 'docs/specs'), { recursive: true })
  mkdirSync(path.join(root, 'docs/archive'))
  write('AGENTS.md', '[Index](docs/specs/README.md) [Example](docs/specs/example.md) [Archive](docs/archive/README.md)')
  publicFiles(root, publicContent)
  write('CLAUDE.md', '@AGENTS.md')
  write('README.md', readme)
  write('CONTRIBUTING.md', '[Specs](docs/specs)')
  write('docs/archive/README.md', '# Archive')
  write('docs/specs/README.md', '# Specs\n\n## Index\n\n' + index)
  write('docs/specs/example.md', body)
  const result = spawnSync(process.execPath, [checker, '--root', root], { encoding: 'utf8' })
  assert.ifError(result.error)
  return result
}

test('spec decisions and verification sections are independent of delivery evidence and fenced examples', (t) => {
  const run = check(
    t,
    spec.replace('agreed', 'draft').replace('## Acceptance', '## Verification') + '\n```\nStatus: implemented\n```'
  )
  assert.equal(run.status, 0, run.stderr)
})

test('a reachable spec still needs exactly one index entry', (t) => {
  for (const index of ['', entry + '\n' + entry]) {
    const run = check(t, spec, index)
    assert.equal(run.status, 1)
    assert.match(run.stderr, /example\.md.*exactly once/)
  }
})

test('a spec cannot mix a delivery status with a decision or leave empty sections', (t) => {
  for (const invalid of [
    spec.replace('agreed', 'implemented'),
    spec.replace('agreed', 'agreed, shipped'),
    spec + '\nStatus: draft',
    spec.replace('Save the draft.', ''),
    spec.replace('## Acceptance', '## Results'),
    spec.replace('Reopen the saved draft.', '```\nexample\n```')
  ]) {
    const run = check(t, invalid)
    assert.equal(run.status, 1, invalid)
    assert.match(run.stderr, /example\.md:/)
  }
})

test('the entry instructions have a word budget', (t) => {
  const root = mkdtempSync(path.join(tmpdir(), 'bytebite-code-docs-'))
  t.after(() => rmSync(root, { recursive: true, force: true }))
  mkdirSync(path.join(root, 'docs/archive'), { recursive: true })
  publicFiles(root)
  writeFileSync(path.join(root, 'CLAUDE.md'), '@AGENTS.md')
  writeFileSync(path.join(root, 'README.md'), '# Example')
  writeFileSync(path.join(root, 'CONTRIBUTING.md'), '[Start](README.md)')
  writeFileSync(path.join(root, 'docs/archive/README.md'), '# Archive')
  const run = (words) => {
    writeFileSync(path.join(root, 'AGENTS.md'), '[Archive](docs/archive/README.md) ' + 'rule '.repeat(words))
    return spawnSync(process.execPath, [checker, '--root', root], { encoding: 'utf8' })
  }
  const within = run(900)
  assert.equal(within.status, 0, within.stderr)
  const over = run(1200)
  assert.equal(over.status, 1)
  assert.match(over.stderr, /AGENTS\.md:1: 1201 words exceeds its budget of 1100/)
})

test('the public README can link to source folders and must ship both preview images', (t) => {
  const preview = '<picture>\n<source srcset="dark.png">\n<img src="light.png">\n</picture>'
  const run = check(t, spec, entry, '[Browse](docs)\n\n' + preview)
  assert.equal(run.status, 1)
  assert.match(run.stderr, /missing target dark.png/)
  assert.match(run.stderr, /missing target light.png/)
  assert.doesNotMatch(run.stderr, /missing target docs/)
})

test('security guidance and GitHub templates check their own navigation', (t) => {
  const run = check(t, spec, entry, undefined, {
    'SECURITY.md': '[contact](missing.md)',
    '.github/pull_request_template.md': '[guide](../README.md#missing)',
    '.github/ISSUE_TEMPLATE/bug.yml':
      'value: See [steps](https://github.com/gencberke/bytebite-code/blob/main/missing.md)'
  })
  assert.equal(run.status, 1)
  for (const file of ['SECURITY.md', 'pull_request_template.md', 'bug.yml'])
    assert.ok(run.stderr.includes(file), run.stderr)
})
