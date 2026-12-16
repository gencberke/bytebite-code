import { readFileSync } from 'node:fs'
import { parse as parseToml } from 'smol-toml'
import assert from 'node:assert/strict'
import { execFileSync, spawnSync } from 'node:child_process'
import { resolve } from 'node:path'
import { test } from 'node:test'
import { refusal } from '../../scripts/agent-guard.mjs'

const root = '/work/bytebite-code'
const worktree = '/work/trees/gen-1'
const check = (toolName, toolInput, cwd = root) =>
  refusal({ toolName, toolInput, cwd, repositoryRoot: root, isSharedCheckout: (directory) => directory === root })
const bash = (command, cwd) => check('Bash', { command }, cwd)

test('the shared checkout refuses stash, hard reset and branch changes', () => {
  for (const command of [
    'git stash',
    'git stash push -m wip',
    'git add -A && git stash',
    'git reset --hard HEAD~1',
    'git switch gen-12-queue',
    'git checkout -b gen-12-queue',
    'git checkout main',
    `git -C ${root} switch main`
  ])
    assert.match(bash(command, command.includes('-C') ? worktree : root) ?? '', /shared checkout/, command)
})

test('reads, file restores and ordinary work pass in the shared checkout', () => {
  for (const command of [
    'git stash list',
    'git stash show -p',
    'git reset HEAD docs/status.md',
    'git checkout -- docs/status.md',
    'git checkout HEAD -- docs/status.md',
    'git commit -m "docs: Explain git switch and git stash"',
    'git status -sb && git log --oneline | head',
    'pnpm check --quick'
  ])
    assert.equal(bash(command), null, command)
})

test('a linked worktree may change its own branch', () => {
  assert.equal(bash('git switch gen-12-queue', worktree), null)
  assert.equal(bash(`git -C ${worktree} reset --hard origin/main`), null)
  assert.equal(bash('git stash', worktree), null)
})

test('the reference checkouts cannot be edited from either harness', () => {
  assert.match(check('Edit', { file_path: '/work/t3code/src/app.ts' }), /read-only reference/)
  assert.match(check('Write', { file_path: '../orca/README.md' }), /read-only reference/)
  assert.match(
    check('apply_patch', {
      command: '*** Begin Patch\n*** Update File: ../t3code/package.json\n@@\n-a\n+b\n*** End Patch'
    }),
    /read-only reference/
  )
  assert.equal(check('Edit', { file_path: `${root}/docs/status.md` }), null)
  assert.equal(check('Write', { file_path: '/work/t3code-notes/a.md' }), null)
  assert.equal(check('apply_patch', { command: '*** Begin Patch\n*** Add File: docs/x.md\n+a\n*** End Patch' }), null)
})

test('the hook answers with a deny decision and stays silent otherwise', () => {
  const run = (input) =>
    spawnSync('node', ['scripts/agent-guard.mjs'], { input: JSON.stringify(input), encoding: 'utf8' }).stdout
  // The references live beside the main checkout even when checks run
  // from a linked worktree. Exercise the real reference from either cwd.
  const [main] = execFileSync('git', ['worktree', 'list', '--porcelain', '-z'], { encoding: 'utf8' }).split('\0')
  assert.ok(main.startsWith('worktree '))
  const reference = resolve(main.slice('worktree '.length), '../t3code/a.ts')
  const edit = (file_path) => run({ tool_name: 'Edit', tool_input: { file_path }, cwd: process.cwd() })
  const denied = JSON.parse(edit(reference))
  assert.equal(denied.hookSpecificOutput.permissionDecision, 'deny')
  if (resolve('../t3code/a.ts') !== reference) assert.equal(edit('../t3code/a.ts'), '')
  assert.equal(run({ tool_name: 'Bash', tool_input: { command: 'git status' }, cwd: process.cwd() }), '')
  assert.equal(spawnSync('node', ['scripts/agent-guard.mjs'], { input: 'not json', encoding: 'utf8' }).status, 0)
})

test('Git follows literal shell directories and per-call options', () => {
  assert.match(bash(`cd "${root}" && git switch main`, worktree) ?? '', /shared checkout/)
  assert.equal(bash(`cd '${worktree} with spaces' && git stash`), null)
  assert.match(
    bash(`cd "${worktree}"\ngit -c color.ui=false -C ../.. -C bytebite-code reset --hard`) ?? '',
    /shared checkout/
  )
  assert.match(bash('git checkout main --') ?? '', /shared checkout/)
  assert.equal(bash("echo 'hello; git stash'"), null)
})

test('shell writes to references are refused without blocking reads', () => {
  for (const cmd of [
    'cd ../orca && echo x >> "some file"',
    'cp a ../t3code/file',
    'rm ../orca/file',
    'echo x | tee ../orca/file',
    'mv ../orca/x .'
  ]) {
    assert.match(bash(cmd) ?? '', /read-only reference/, cmd)
  }
  assert.equal(bash('cp ../orca/file local && cat ../t3code/file'), null)
})

test('project settings parse and cover the expected hook events', () => {
  for (const [file, parse, editTools] of [
    ['.codex/config.toml', parseToml, ['apply_patch']],
    ['.claude/settings.json', JSON.parse, ['Edit', 'Write', 'NotebookEdit']]
  ]) {
    const { hooks } = parse(readFileSync(file, 'utf8'))
    const events = { SessionStart: ['compact'], PreToolUse: ['Bash', ...editTools] }
    for (const [event, inputs] of Object.entries(events)) {
      for (const input of inputs) {
        const matching = hooks[event]
          .filter((group) => new RegExp(group.matcher).test(input))
          .flatMap((group) => group.hooks)
        assert.ok(
          matching.some((h) => h.type === 'command' && typeof h.command === 'string' && h.command.trim()),
          file + ' ' + event + ' ' + input
        )
      }
    }
  }
})
