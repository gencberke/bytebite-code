// PreToolUse hook for Claude Code and Codex (.claude/settings.json, .codex/config.toml).
// It refuses the few actions no task in this repository needs: changing what the
// shared main checkout stands on, and editing the read-only reference checkouts.
// Everything else passes, and any failure of the guard itself passes too.
import { spawnSync } from 'node:child_process'
import { readFileSync } from 'node:fs'
import { dirname, resolve, sep } from 'node:path'
import { fileURLToPath } from 'node:url'

const REFERENCES = ['t3code', 'orca']

const SHARED_CHECKOUT = [
  // `stash list` and `stash show` only read.
  [/^stash(?!\s+(list|show)\b)/, 'git stash hides work other sessions left in the shared checkout'],
  [/^reset\b.*--hard\b/, 'git reset --hard discards work other sessions left in the shared checkout'],
  [/^switch\b/, 'other sessions stand on the branch of the shared checkout'],
  // With `--` it restores files; without it, it may move the checkout to another branch.
  [
    /^checkout\b(?!.*\s--(\s|$))/,
    'other sessions stand on the branch of the shared checkout (use git restore for files)'
  ]
]

/** The git subcommands in a shell command, each with the directory `-C` names, if any. */
function gitCalls(command) {
  return command
    .split(/&&|\|\||[;|\n]/)
    .map((part) => part.trim().match(/^(?:\S+=\S+\s+)*git\s+(?:-C\s+(\S+)\s+)?(.*)$/s))
    .filter(Boolean)
    .map(([, directory, rest]) => ({ directory, rest }))
}

/**
 * Returns why a tool call is refused, or null. `isSharedCheckout(directory)` says
 * whether a directory is the main checkout rather than a linked worktree.
 */
export function refusal({ toolName, toolInput, cwd, repositoryRoot, isSharedCheckout }) {
  const references = REFERENCES.map((name) => resolve(repositoryRoot, '..', name))
  const inReference = (path) => references.some((root) => path === root || path.startsWith(root + sep))
  const readOnly = 'is a read-only reference checkout; copy what you need into this repository instead'

  if (toolName === 'Bash') {
    for (const { directory, rest } of gitCalls(String(toolInput?.command ?? ''))) {
      const where = resolve(cwd, directory?.replace(/^["']|["']$/g, '') ?? '.')
      const rule = SHARED_CHECKOUT.find(([pattern]) => pattern.test(rest))
      if (rule && isSharedCheckout(where))
        return `${rule[1]}. Do this in your own worktree (git worktree add), or with git -C <that worktree>.`
    }
    return null
  }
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
            permissionDecisionReason: `Sphyrna guard: ${reason}`
          }
        })
      )
  } catch {
    // A guard that cannot read its input must not stop the work.
  }
}
