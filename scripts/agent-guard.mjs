// PreToolUse hook for Claude Code and Codex (.claude/settings.json, .codex/config.toml).
// It refuses the few actions no task in this repository needs: changing what the
// shared main checkout stands on, and editing the read-only reference checkouts.
// Everything else passes, and any failure of the guard itself passes too.
import { spawnSync } from 'node:child_process'
import { readFileSync } from 'node:fs'
import { createRequire } from 'node:module'
import { dirname, posix, resolve, win32 } from 'node:path'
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

// What changes the directory and what writes, per command language: the commands
// that write every path they name, and those that write only their destination.
const SHELL = {
  directory: ['cd'],
  writesAll: ['mv', 'rm', 'mkdir', 'rmdir', 'touch', 'tee', 'chmod', 'truncate'],
  writesDestination: ['cp', 'ln', 'install'],
  command: (args) => {
    while (/^[A-Za-z_]\w*=/.test(args[0])) args.shift()
  },
  named: (args) => args.filter((word) => !word.startsWith('-'))
}
// PowerShell compares command names without case; the aliases are those of Windows PowerShell 5.1.
const POWERSHELL = {
  directory: ['cd', 'chdir', 'sl', 'set-location', 'pushd', 'push-location'],
  remembersDirectory: ['pushd', 'push-location'],
  returnsToDirectory: ['popd', 'pop-location'],
  writesAll: [
    ...['set-content', 'add-content', 'clear-content', 'out-file', 'tee-object', 'new-item', 'remove-item'],
    ...['clear-item', 'rename-item', 'move-item', 'sc', 'ac', 'clc', 'cli', 'ni', 'ri', 'rm', 'rmdir', 'del'],
    ...['erase', 'rd', 'md', 'mkdir', 'rni', 'ren', 'mi', 'mv', 'move', 'tee']
  ],
  writesDestination: ['copy-item', 'cpi', 'copy', 'cp'],
  // These write their first path; the words after it are the content.
  writesFirst: ['set-content', 'add-content', 'sc', 'ac'],
  // -Destination names the target wherever it stands; otherwise the last path is.
  destination: (args) => {
    const option = args.findIndex((arg) => /^-dest/i.test(arg))
    return option === -1 ? undefined : args[option + 1]
  },
  // `$out = git stash` and `$out=git stash` run the command whose output they keep.
  command: (args) => {
    for (;;) {
      while (/^[A-Za-z_]\w*=/.test(args[0])) args.shift()
      const glued = /^\$[^\s=]+?[-+*/%]?=(.*)$/.exec(args[0] ?? '')
      if (glued) args.splice(0, 1, ...(glued[1] ? [glued[1]] : []))
      else if (/^\$[^\s=]+$/.test(args[0] ?? '') && /^[-+*/%]?=/.test(args[1] ?? '')) {
        const rest = args[1].replace(/^[-+*/%]?=/, '')
        args.splice(0, 2, ...(rest ? [rest] : []))
      } else return
    }
  },
  // The value of these parameters is content, a link's target or a kind, not a path written.
  named: (args) =>
    args.filter(
      (word, index) => !word.startsWith('-') && !/^-(value|target|itemtype|type|encoding)$/i.test(args[index - 1] ?? '')
    ),
  caseless: true
}

// Parse literal commands only. Never evaluate shell expressions from a hook.
// A linked worktree may not have installed dependencies yet.
function shellCommands(command, root) {
  const local = createRequire(import.meta.url)
  const { parse } = local(local.resolve('shell-quote', { paths: [dirname(fileURLToPath(import.meta.url)), root] }))
  const segments = []
  for (const line of command.split('\n')) {
    let words = []
    const tokens = parse(line, (name) => '$' + name)
    for (const token of tokens) {
      if (typeof token === 'string') words.push(token)
      else if (token.op === 'glob') words.push(token.pattern)
      else if (['>', '>>', '>|'].includes(token.op)) words.push(token)
      else {
        segments.push(words)
        words = []
      }
    }
    segments.push(words)
  }
  return segments
}

/**
 * Splits a PowerShell script into literal command words, as `shellCommands` does
 * for a POSIX shell: quotes, here-strings, the backtick escape and comments are
 * read; variables and subexpressions are kept as text, never evaluated.
 */
function powerShellCommands(script) {
  const segments = []
  let words = []
  let word = null
  const endWord = () => {
    if (word !== null) words.push(word)
    word = null
  }
  const endCommand = () => {
    endWord()
    segments.push(words)
    words = []
  }
  for (let index = 0; index < script.length; index += 1) {
    const character = script[index]
    const next = script[index + 1]
    if (character === '`') {
      // A backtick before the line end continues the line; otherwise it escapes one character.
      const rest = script.slice(index + 1)
      const continuation = /^\r?\n/.exec(rest)
      if (continuation) index += continuation[0].length
      else if (next !== undefined) {
        word = (word ?? '') + next
        index += 1
      }
    } else if (
      word === null &&
      character === '@' &&
      (next === "'" || next === '"') &&
      /^\r?\n/.test(script.slice(index + 2))
    ) {
      // A here-string ends at its quote and @ at the start of a line.
      const close = script.indexOf(`\n${next}@`, index + 2)
      const end = close === -1 ? script.length : close
      word = script.slice(script.indexOf('\n', index) + 1, end).replace(/\r$/, '')
      index = close === -1 ? script.length : close + 2
    } else if (character === "'") {
      let text = ''
      for (index += 1; index < script.length; index += 1) {
        if (script[index] === "'" && script[index + 1] === "'") text += script[++index]
        else if (script[index] === "'") break
        else text += script[index]
      }
      word = (word ?? '') + text
    } else if (character === '"') {
      let text = ''
      for (index += 1; index < script.length; index += 1) {
        if (script[index] === '`' && index + 1 < script.length) text += script[++index]
        else if (script[index] === '"' && script[index + 1] === '"') text += script[++index]
        else if (script[index] === '"') break
        else text += script[index]
      }
      word = (word ?? '') + text
    } else if (word === null && character === '<' && next === '#') {
      const close = script.indexOf('#>', index + 2)
      index = close === -1 ? script.length : close + 1
    } else if (word === null && character === '#') {
      const close = script.indexOf('\n', index)
      index = close === -1 ? script.length : close - 1
    } else if (character === '>') {
      // `2>`, `*>` and `>>` write a file; `2>&1` only merges streams.
      if (/^[1-6*]$/.test(word ?? '')) word = null
      endWord()
      if (next === '>') index += 1
      if (script[index + 1] === '&' && /\d/.test(script[index + 2] ?? '')) index += 2
      else words.push({ op: '>' })
    } else if (character === '&') {
      if (next === '&') index += 1
      endWord()
      // `& git ...` is the call operator; `&&` and a trailing `&` end the command.
      if (next === '&' || words.length) endCommand()
    } else if (character === '\n' || ';|{}()'.includes(character)) {
      if (character === '|' && next === '|') index += 1
      // An expression in parentheses is an argument of the command before it.
      endWord()
      if (character === '(' && words.length) words.push('()')
      endCommand()
    } else if (character === ',' || /\s/.test(character)) endWord()
    else word = (word ?? '') + character
  }
  endCommand()
  return segments
}

function commandRefusal(segments, language, context) {
  const { paths, hostPath, isSharedCheckout, inReference, readOnly } = context
  let cwd = context.cwd
  const remembered = []
  const at = (base, path) => paths.resolve(base, hostPath(path))
  for (const tokens of segments) {
    const args = []
    const writes = []
    for (let i = 0; i < tokens.length; i++) {
      if (typeof tokens[i] === 'string') args.push(tokens[i])
      // A redirection writes the word after it; two operators in a row name no file.
      else if (typeof tokens[i + 1] === 'string') writes.push(tokens[++i])
    }
    language.command(args)
    const name = context.commandName(args.shift() ?? '', language.caseless)
    const named = language.named(args)
    if (language.writesFirst?.includes(name)) writes.push(named[0])
    else if (language.writesAll.includes(name)) writes.push(...named)
    if (language.writesDestination.includes(name)) writes.push(language.destination?.(args) ?? named.at(-1))
    if (name === 'sed' && args.some((arg) => arg.startsWith('-i'))) writes.push(...named)
    const blocked = writes
      .filter(Boolean)
      .map((path) => at(cwd, path))
      .find(inReference)
    if (blocked) return blocked + ' ' + readOnly + '.'
    if (language.remembersDirectory?.includes(name)) remembered.push(cwd)
    if (language.directory.includes(name) && named[0]) cwd = at(cwd, named[0])
    if (language.returnsToDirectory?.includes(name)) cwd = remembered.pop() ?? cwd
    if (name !== 'git') continue

    let where = cwd
    while (args[0]?.startsWith('-')) {
      const option = args.shift()
      if (option === '-C') where = at(where, args.shift() ?? '.')
      else if (option.startsWith('-C')) where = at(where, option.slice(2))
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
 * `platform` decides path rules: Windows paths take either separator and ignore case.
 */
export function refusal({ toolName, toolInput, cwd, repositoryRoot, isSharedCheckout, platform = process.platform }) {
  const windows = platform === 'win32'
  const paths = windows ? win32 : posix
  // Git Bash spells C:\x as /c/x.
  const hostPath = (path) =>
    windows ? path.replace(/^\/([a-z])(?=\/|$)/i, (_, drive) => `${drive.toUpperCase()}:`) : path
  const comparable = (path) => (windows ? path.toLowerCase() : path)
  const references = REFERENCES.map((name) => comparable(paths.resolve(repositoryRoot, '..', name)))
  const inReference = (path) =>
    references.some((root) => comparable(path) === root || comparable(path).startsWith(root + paths.sep))
  const readOnly = 'is a read-only reference checkout; copy what you need into this repository instead'
  const here = paths.resolve(hostPath(cwd))
  // Windows finds `GIT.exe` for `git`; PowerShell also takes module-qualified names.
  const commandName = (word, caseless) => {
    const name = caseless ? word.split(/[\\/]/).at(-1) : paths.basename(word)
    return windows || caseless ? name.toLowerCase().replace(/\.exe$/, '') : name
  }

  if (toolName === 'Bash' || toolName === 'PowerShell') {
    const command = String(toolInput?.command ?? '')
    // Codex names every shell call Bash, and on Windows its shell is PowerShell, so
    // a Bash call there is read both ways; a refusal from either reading stands.
    const shell = [() => shellCommands(command, repositoryRoot), SHELL]
    const powerShell = [() => powerShellCommands(command), POWERSHELL]
    const readings = toolName === 'PowerShell' ? [powerShell] : windows ? [shell, powerShell] : [shell]
    const context = { cwd: here, paths, hostPath, commandName, isSharedCheckout, inReference, readOnly }
    for (const [read, language] of readings) {
      let reason = null
      try {
        reason = commandRefusal(read(), language, context)
      } catch {
        // A reading that cannot be made refuses nothing; the other reading still counts.
      }
      if (reason) return reason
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
  const blocked = edited.map((path) => paths.resolve(here, hostPath(path.trim()))).find(inReference)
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
  const [gitDir, commonDir] = result.stdout?.trim().split(/\r?\n/) ?? []
  // A linked worktree has its own git directory under the common one.
  return result.status === 0 && gitDir === commonDir
}

const invoked = process.argv[1] ? resolve(process.argv[1]) : ''
const self = fileURLToPath(import.meta.url)
if (process.platform === 'win32' ? invoked.toLowerCase() === self.toLowerCase() : invoked === self) {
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
