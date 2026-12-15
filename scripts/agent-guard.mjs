// PreToolUse hook for Claude Code and Codex (.claude/settings.json, .codex/config.toml).
// It refuses the few actions no task in this repository needs: changing what the
// shared main checkout stands on, and editing the read-only reference checkouts.
// Everything else passes, and any failure of the guard itself passes too.
import { spawnSync } from 'node:child_process'
import { readFileSync } from 'node:fs'
import { createRequire } from 'node:module'
import { basename, dirname, resolve, sep } from 'node:path'
import { fileURLToPath } from 'node:url'

const REFERENCES = ['t3code', 'orca']

const SHARED_CHECKOUT = [
  // `stash list` and `stash show` only read.
  [/^stash(?!\s+(list|show)\b)/, 'git stash hides work other sessions left in the shared checkout'],
  [/^reset\b.*--hard\b/, 'git reset --hard discards work other sessions left in the shared checkout'],
  [/^switch\b/, 'other sessions stand on the branch of the shared checkout'],
  // A trailing -- without a path still permits a branch switch.
  [/^checkout\b(?!.*\s--\s+\S)/, 'other sessions stand on the branch of the shared checkout']
]

// Parse literal commands only. Never evaluate shell expressions from a hook.
// A linked worktree may not have installed dependencies yet.
function* commands(command, root) {
  const local = createRequire(import.meta.url)
  const { parse } = local(local.resolve('shell-quote', { paths: [dirname(fileURLToPath(import.meta.url)), root] }))
  for (const line of command.split('\n')) {
    let words = []
    const tokens = parse(line, (name) => '$' + name)
    for (const token of tokens) {
      if (typeof token === 'string') words.push(token)
      else if (token.op === 'glob') words.push(token.pattern)
      else if (['>', '>>', '>|'].includes(token.op)) words.push(token)
      else {
        yield words
        words = []
      }
    }
    yield words
  }
}

function shellRefusal(command, cwd, root, isSharedCheckout, inReference, readOnly) {
  for (const tokens of commands(command, root)) {
    const args = []
    const writes = []
    for (let i = 0; i < tokens.length; i++) {
      if (typeof tokens[i] !== 'string') writes.push(tokens[++i])
      else args.push(tokens[i])
    }
    while (/^[A-Za-z_]\w*=/.test(args[0])) args.shift()
    const name = basename(args.shift() ?? '')
    const paths = args.filter((word) => !word.startsWith('-'))
    if (['mv', 'rm', 'mkdir', 'rmdir', 'touch', 'tee', 'chmod', 'truncate'].includes(name)) writes.push(...paths)
    if (['cp', 'ln', 'install'].includes(name)) writes.push(paths.at(-1))
    if (name === 'sed' && args.some((arg) => arg.startsWith('-i'))) writes.push(...paths)
    const blocked = writes
      .filter(Boolean)
      .map((path) => resolve(cwd, path))
      .find(inReference)
    if (blocked) return blocked + ' ' + readOnly + '.'
    if (name === 'cd' && paths[0]) cwd = resolve(cwd, paths[0])
    if (name !== 'git') continue

    let where = cwd
    while (args[0]?.startsWith('-')) {
      const option = args.shift()
      if (option === '-C') where = resolve(where, args.shift() ?? '.')
      else if (option.startsWith('-C')) where = resolve(where, option.slice(2))
      else if (['-c', '--git-dir', '--work-tree', '--namespace', '--config-env'].includes(option)) args.shift()
    }
    const rest = args.join(' ')
    const rule = SHARED_CHECKOUT.find(([pattern]) => pattern.test(rest))
    if (rule && isSharedCheckout(where))
      return `${rule[1]}. Do this in your own worktree (git worktree add), or with git -C <that worktree>.`
  }
  return null
}

/**
 * Returns why a tool call is refused, or null. `isSharedCheckout(directory)` says
 * whether a directory is the main checkout rather than a linked worktree.
 */
export function refusal({ toolName, toolInput, cwd, repositoryRoot, isSharedCheckout }) {
  const references = REFERENCES.map((name) => resolve(repositoryRoot, '..', name))
  const inReference = (path) => references.some((root) => path === root || path.startsWith(root + sep))
  const readOnly = 'is a read-only reference checkout; copy what you need into this repository instead'

  if (toolName === 'Bash')
    return shellRefusal(String(toolInput?.command ?? ''), cwd, repositoryRoot, isSharedCheckout, inReference, readOnly)
  const edited =
    toolName === 'apply_patch'
      ? [
          ...String(toolInput?.command ?? '').matchAll(
            /^\*\*\* (?:Add|Update|Delete) File: (.+)$|^\*\*\* Move to: (.+)$/gm
          )
        ].map((match) => match[1] ?? match[2])
      : [toolInput?.file_path ?? toolInput?.notebook_path].filter(Boolean)
  const blocked = edited.map((path) => resolve(cwd, path.trim())).find(inReference)
  return blocked ? `${blocked} ${readOnly}.` : null
}

/** The main checkout's root: the reference checkouts sit beside it, not beside a linked worktree. */
function mainCheckoutRoot() {
  const here = dirname(fileURLToPath(import.meta.url))
  const result = spawnSync('git', ['-C', here, 'rev-parse', '--path-format=absolute', '--git-common-dir'], {
    encoding: 'utf8'
  })
  return result.status === 0 ? dirname(result.stdout.trim()) : resolve(here, '..')
}

function isSharedCheckout(directory) {
  const result = spawnSync(
    'git',
    ['-C', directory, 'rev-parse', '--path-format=absolute', '--git-dir', '--git-common-dir'],
    {
      encoding: 'utf8'
    }
  )
  const [gitDir, commonDir] = result.stdout?.trim().split('\n') ?? []
  // A linked worktree has its own git directory under the common one.
  return result.status === 0 && gitDir === commonDir
}

if (process.argv[1] === fileURLToPath(import.meta.url)) {
  try {
    const input = JSON.parse(readFileSync(0, 'utf8'))
    const reason = refusal({
      toolName: input.tool_name,
      toolInput: input.tool_input,
      cwd: input.cwd ?? process.cwd(),
      repositoryRoot: mainCheckoutRoot(),
      isSharedCheckout
    })
    if (reason)
      console.log(
        JSON.stringify({
          hookSpecificOutput: {
            hookEventName: 'PreToolUse',
            permissionDecision: 'deny',
            permissionDecisionReason: `ByteBite Code guard: ${reason}`
          }
        })
      )
  } catch {
    // A guard that cannot read its input must not stop the work.
  }
}
