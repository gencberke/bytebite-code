// Proposed words for the pending GEN-250 Turn designs (not approved). Today's wording stays in
// `tool-call-wording.ts` and `turn-bar.tsx`; an accepted proposal replaces it there.
import type { TurnBarView } from './timeline-view'
import type { CalmToolCallView, TurnChangedFileView } from './pending-turn-view'

/** The Turn line's words before its duration: "Worked for 22s", "Failed after 2s". */
export const turnLineText: Record<TurnBarView['status'], string> = {
  working: 'Working for',
  stopping: 'Stopping after',
  completed: 'Worked for',
  interrupted: 'Interrupted after',
  failed: 'Failed after'
}

/** Whole numbers with thousands separators, so large counts stay readable: "12,408". */
export const countLabel = (n: number) => n.toLocaleString('en-US')

const plural = (n: number, one: string, many: string) => `${countLabel(n)} ${n === 1 ? one : many}`

/**
 * The verb and object of a Turn's changes line. One file names its path; every file created or
 * every file deleted says so; anything else is "Edited".
 */
export function turnChangesLabel(files: TurnChangedFileView[]): string {
  const verb = files.every((file) => file.change === 'added')
    ? 'Created'
    : files.every((file) => file.change === 'deleted')
      ? 'Deleted'
      : 'Edited'
  return files.length === 1 ? `${verb} ${files[0]!.path}` : `${verb} ${plural(files.length, 'file', 'files')}`
}

type Family = 'read' | 'list' | 'search' | 'web' | 'create' | 'edit' | 'command' | 'other'

const familyOf = (kind: CalmToolCallView['kind']): Family => (kind === 'mcp' ? 'other' : kind)

const past: Record<Family, (n: number) => string> = {
  read: (n) => `read ${plural(n, 'file', 'files')}`,
  list: (n) => `listed ${plural(n, 'folder', 'folders')}`,
  search: (n) => (n === 1 ? 'searched once' : `searched ${countLabel(n)} times`),
  web: (n) => (n === 1 ? 'searched the web' : `searched the web ${countLabel(n)} times`),
  create: (n) => `created ${plural(n, 'file', 'files')}`,
  edit: (n) => `edited ${plural(n, 'file', 'files')}`,
  command: (n) => `ran ${plural(n, 'command', 'commands')}`,
  other: (n) => `used ${plural(n, 'tool', 'tools')}`
}

const present: Record<Family, (n: number) => string> = {
  read: (n) => `reading ${plural(n, 'file', 'files')}`,
  list: (n) => `listing ${plural(n, 'folder', 'folders')}`,
  search: () => 'searching',
  web: () => 'searching the web',
  create: (n) => `creating ${plural(n, 'file', 'files')}`,
  edit: (n) => `editing ${plural(n, 'file', 'files')}`,
  command: (n) => (n === 1 ? 'running a command' : `running ${countLabel(n)} commands`),
  other: (n) => (n === 1 ? 'using a tool' : `using ${countLabel(n)} tools`)
}

const capitalize = (text: string) => text.charAt(0).toUpperCase() + text.slice(1)

/**
 * Proposed sentence over a run of tools: finished work in the past tense, in the order it began,
 * joined by commas without a closing "and"; what still runs follows in the present tense.
 * "Read 4 files, ran 2 commands" settled; "Read 4 files, running a command" while live.
 * Failures and declines keep their own trailing counts, as today.
 */
export function calmToolRunSummary(calls: CalmToolCallView[]): string {
  const done = new Map<Family, number>()
  const running = new Map<Family, number>()
  for (const call of calls) {
    if (call.status === 'declined') continue
    const tally = call.status === 'running' ? running : done
    tally.set(familyOf(call.kind), (tally.get(familyOf(call.kind)) ?? 0) + 1)
  }
  const parts = [
    ...[...done].map(([family, n]) => past[family](n)),
    ...[...running].map(([family, n]) => present[family](n))
  ]
  return capitalize(parts.join(', '))
}

const wrappers = /^(?:(?:pnpm|npm|yarn|bun)\s+(?:exec|dlx|x)|npx|bunx|uv\s+run|poetry\s+run|env|time|sudo)\s+/
const shells = /^(?:\/bin\/)?(?:ba|z)?sh\s+-l?c\s+(['"])([\s\S]*)\1$/
const assignment = /^[A-Za-z_][A-Za-z0-9_]*=\S*\s+/
const interpreters = /^(?:node|python3?|ruby|deno\s+run|tsx|bash|sh)\s+(?:-\S+\s+)*/

/**
 * Proposed title of a command line: the program or script it runs, with the wrapping that does
 * not say what happens taken off ("pnpm exec vite build --mode production" is "vite build").
 * A pipeline or a chain is titled by its first command. The full command shows when the line opens.
 */
export function commandTitle(command: string): string {
  let text = command.trim()
  const shell = shells.exec(text)
  if (shell) text = shell[2]!.trim()
  const steps = text.split(/\s*(?:&&|\|\||;|\|)\s*/)
  // A leading change of folder says where, not what.
  text = steps.find((step) => !/^cd\s/.test(step)) ?? steps[0] ?? text
  for (let changed = true; changed;) {
    const before = text
    text = text.replace(assignment, '').replace(wrappers, '')
    changed = text !== before
  }
  const script = text.replace(interpreters, '')
  const words = script.split(/\s+/)
  // A package manager's script keeps its verb ("npm run dev", "pnpm test"); a program keeps one
  // subcommand ("vite build", "cargo test"); flags and paths after that are left to the full command.
  const kept = words.filter((word, index) => index < 3 && !word.startsWith('-'))
  const runner = /^(?:npm|pnpm|yarn|bun)$/.test(kept[0] ?? '') && kept[1] === 'run'
  return kept.slice(0, runner ? 3 : 2).join(' ')
}
