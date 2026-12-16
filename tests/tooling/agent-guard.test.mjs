import { copyFileSync, mkdtempSync, readFileSync, rmSync } from 'node:fs'
import { tmpdir } from 'node:os'
import { join } from 'node:path'
import { pathToFileURL } from 'node:url'
import { parse as parseToml } from 'smol-toml'
import assert from 'node:assert/strict'
import { execFileSync, spawnSync } from 'node:child_process'
import { resolve } from 'node:path'
import { test } from 'node:test'
import { refusal } from '../../scripts/agent-guard.mjs'

// These cases use POSIX path rules on every machine; the Windows rules have their own cases below.
const root = '/work/bytebite-code'
const worktree = '/work/trees/gen-1'
const check = (toolName, toolInput, cwd = root) =>
  refusal({
    toolName,
    toolInput,
    cwd,
    repositoryRoot: root,
    isSharedCheckout: (directory) => directory === root,
    platform: 'darwin'
  })
const bash = (command, cwd) => check('Bash', { command }, cwd)
const powerShell = (command, cwd) => check('PowerShell', { command }, cwd)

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
  // Codex reports every shell call as Bash; Claude Code's Windows shell tool is PowerShell.
  for (const [file, parse, tools] of [
    ['.codex/config.toml', parseToml, ['Bash', 'apply_patch']],
    ['.claude/settings.json', JSON.parse, ['Bash', 'PowerShell', 'Edit', 'Write', 'NotebookEdit']]
  ]) {
    const { hooks } = parse(readFileSync(file, 'utf8'))
    const events = { SessionStart: ['compact'], PreToolUse: tools }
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

test('PowerShell calls get the same shared-checkout refusals', () => {
  for (const [command, cwd] of [
    ['git stash', root],
    ['git add -A; git stash push -m wip', root],
    ['git reset --hard HEAD~1', root],
    ['git switch gen-12-queue', root],
    ['git checkout main', root],
    ['& git.exe stash', root],
    ['if ($dirty) { git stash }', root],
    [`Set-Location -Path "${root}"; git switch main`, worktree],
    [`cd '${root}'\ngit reset --hard`, worktree],
    [`Push-Location ${root}; git stash`, worktree],
    [`git -C ${root} switch main`, worktree],
    ['git status && git `\n  stash', root]
  ])
    assert.match(powerShell(command, cwd) ?? '', /shared checkout/, command)
  for (const command of [
    'git stash list',
    'git checkout -- docs/status.md',
    "git commit -m 'docs: Explain git switch and git stash'",
    "git commit -m @'\ngit stash\ngit reset --hard\n'@",
    'Write-Output "a; git stash"',
    '# git stash',
    'git status 2>&1 | Select-Object -First 5'
  ])
    assert.equal(powerShell(command), null, command)
  assert.equal(powerShell('git switch gen-12-queue', worktree), null)
})

test('PowerShell follows kept output, returned directories and expressions used as arguments', () => {
  for (const [command, cwd] of [
    ['$out = git stash 2>&1', root],
    ['$null=git stash', root],
    ['$log += git switch main', root],
    ['Write-Output (git stash)', root],
    [`Push-Location ${worktree}; git status; Pop-Location; git stash`, root],
    ['Write-Output x > > out.txt; git stash', root]
  ])
    assert.match(powerShell(command, cwd) ?? '', /shared checkout/, command)
  assert.equal(powerShell(`Push-Location ${root}; git status; Pop-Location; git stash`, worktree), null)
  for (const command of ['git checkout -- (git ls-files -m)', '$env:GIT_PAGER = "cat"; git stash list'])
    assert.equal(powerShell(command), null, command)
})

test('PowerShell writes to references are refused without blocking reads', () => {
  for (const command of [
    'Set-Content -Path ../orca/file -Value x',
    'Remove-Item -Recurse ../t3code/src',
    'Copy-Item local -Destination ../orca/file',
    'Copy-Item -Destination ../orca/file -Path local',
    'cp local ../t3code/file',
    'New-Item ../orca/notes -ItemType Directory',
    '"x" | Out-File ../orca/file',
    'Write-Output x > ../t3code/file',
    'Set-Location ../orca; ni file',
    'Add-Content ../orca/notes.md text',
    'Set-Content -Value x -Path ../orca/file'
  ])
    assert.match(powerShell(command) ?? '', /read-only reference/, command)
  for (const command of [
    'Copy-Item ../orca/file local',
    'Get-Content ../t3code/package.json',
    'git diff 2>&1 > out.txt',
    // The text written and a link's target are not paths written.
    "Add-Content notes.md '../orca/docs/x.md'",
    'New-Item -ItemType SymbolicLink -Path reference -Target ../orca',
    'New-Item -ItemType Junction -Path reference -Value ../orca'
  ])
    assert.equal(powerShell(command), null, command)
})

test('on Windows, paths take either separator, any case and Git Bash drive spelling', () => {
  const windowsRoot = 'C:\\work\\sphyrna-v2'
  const windowsTree = 'C:\\work\\trees\\gen-1'
  const windows = (toolName, toolInput, cwd = windowsRoot) =>
    refusal({
      toolName,
      toolInput,
      cwd,
      repositoryRoot: windowsRoot,
      isSharedCheckout: (directory) => directory === windowsRoot,
      platform: 'win32'
    })
  assert.match(windows('Edit', { file_path: 'c:\\WORK\\T3Code\\src\\app.ts' }) ?? '', /read-only reference/)
  assert.match(windows('Write', { file_path: 'C:/work/orca/README.md' }) ?? '', /read-only reference/)
  assert.match(windows('Bash', { command: 'rm -rf /c/work/orca/src' }) ?? '', /read-only reference/)
  assert.match(windows('PowerShell', { command: 'Remove-Item ..\\ORCA\\src' }) ?? '', /read-only reference/)
  assert.equal(windows('Edit', { file_path: 'C:\\work\\orca-notes\\a.md' }), null)
  assert.match(windows('Bash', { command: 'cd /c/work/sphyrna-v2 && git stash' }, windowsTree) ?? '', /shared checkout/)
  assert.match(
    windows('PowerShell', { command: 'git -C C:\\work\\sphyrna-v2 reset --hard' }, windowsTree) ?? '',
    /shared checkout/
  )
  // Codex names its PowerShell calls Bash.
  assert.match(
    windows('Bash', { command: 'Set-Location C:\\work\\sphyrna-v2; git stash' }, windowsTree) ?? '',
    /shared checkout/
  )
  assert.equal(windows('Bash', { command: 'git stash' }, windowsTree), null)
})

test('on Windows a Bash call is still read as PowerShell when the shell parser is missing', async () => {
  // A checkout without installed dependencies: the guard alone, beside no node_modules.
  const directory = mkdtempSync(join(tmpdir(), 'agent-guard-'))
  try {
    copyFileSync('scripts/agent-guard.mjs', join(directory, 'agent-guard.mjs'))
    const guard = await import(pathToFileURL(join(directory, 'agent-guard.mjs')).href)
    const call = (command) =>
      guard.refusal({
        toolName: 'Bash',
        toolInput: { command },
        cwd: 'C:\\work\\sphyrna-v2',
        repositoryRoot: 'C:\\work\\sphyrna-v2',
        isSharedCheckout: (path) => path === 'C:\\work\\sphyrna-v2',
        platform: 'win32'
      })
    assert.match(call('git stash') ?? '', /shared checkout/)
    assert.match(call('Set-Location C:\\work\\sphyrna-v2; git reset --hard') ?? '', /shared checkout/)
    assert.equal(call('git status'), null)
  } finally {
    rmSync(directory, { recursive: true, force: true })
  }
})

test('the configured hook line runs the guard through the platform shell', () => {
  const { hooks } = JSON.parse(readFileSync('.claude/settings.json', 'utf8'))
  const line = hooks.PreToolUse.flatMap((group) => group.hooks).find((hook) => hook.type === 'command').command
  const input = JSON.stringify({ tool_name: 'Edit', tool_input: { file_path: '../t3code/a.ts' }, cwd: process.cwd() })
  const shells = [{ shell: true }]
  // Claude Code runs hooks in PowerShell on Windows when Git Bash is missing.
  if (process.platform === 'win32')
    shells.push({ command: 'powershell.exe', args: ['-NoProfile', '-NonInteractive', '-Command', line] })
  for (const shell of shells) {
    const result = shell.command
      ? spawnSync(shell.command, shell.args, { input, encoding: 'utf8', timeout: 30_000 })
      : spawnSync(line, { shell: true, input, encoding: 'utf8', timeout: 30_000 })
    assert.equal(result.status, 0, result.stderr)
    assert.equal(JSON.parse(result.stdout).hookSpecificOutput.permissionDecision, 'deny', shell.command ?? 'shell')
  }
})
