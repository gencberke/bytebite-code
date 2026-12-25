// The words of tool runs: the verb before each call's target and the sentence over a run
// ("Listed 1 folder, ran 1 command, read 1 file"). The fixtures' samples use the same forms.
import { turnDurationLabel } from './turn-wording'
import type { ToolCallKind, ToolCallView } from './timeline-view'

type Status = ToolCallView['status']
type Family = Exclude<ToolCallKind, 'mcp'> | 'webPage'

const tenses = (running: string, done: string, verb: string): Record<Exclude<Status, 'unknown'>, string> => ({
  running,
  succeeded: done,
  failed: `Tried to ${verb}`,
  interrupted: done,
  declined: `Did not ${verb}`
})

const verbs: Record<Family, Record<Exclude<Status, 'unknown'>, string>> = {
  command: tenses('Running', 'Ran', 'run'),
  read: tenses('Reading', 'Read', 'read'),
  webPage: tenses('Reading', 'Read', 'read'),
  list: tenses('Listing', 'Listed', 'list'),
  search: tenses('Searching', 'Searched', 'search'),
  edit: tenses('Editing', 'Edited', 'edit'),
  create: tenses('Creating', 'Created', 'create'),
  web: tenses('Searching', 'Searched', 'search'),
  other: tenses('Using', 'Used', 'use')
}

const family = (kind: ToolCallKind): Family => (kind === 'mcp' ? 'other' : kind)

/** The verb before a call's target. An unconfirmed outcome says so instead of guessing a verb. */
export function toolCallVerb(kind: ToolCallKind, status: Status) {
  if (status === 'unknown') return 'Outcome unconfirmed'
  return verbs[family(kind)][status]
}

const countLabel = (n: number) => n.toLocaleString('en-US')
const plural = (n: number, one: string, many: string) => `${countLabel(n)} ${n === 1 ? one : many}`
const times = (n: number) => (n === 1 ? 'once' : `${countLabel(n)} times`)

export function toolCallTarget(
  action: Pick<ToolCallView, 'kind' | 'target'> | undefined,
  title: string,
  fileCount?: number
) {
  if (fileCount !== undefined) {
    if (fileCount > 1) return plural(fileCount, 'file', 'files')
    return action?.target || 'file'
  }
  return action?.target || (action?.kind === 'command' ? 'command' : title)
}

const spacedName = (name: string) =>
  name
    .replace(/([a-z0-9])([A-Z])/g, '$1 $2')
    .replace(/[_-]+/g, ' ')
    .trim()

/** Inputs that tell one call of a tool from the next, most telling first. */
const tellingInputs = ['query', 'q', 'pattern', 'title', 'name', 'url', 'path', 'command', 'id']
const mcpTargetChars = 96
const secretMarks = ['bearer ', 'ghp_', 'gho_', 'github_pat_', 'glpat-', 'sk-', 'xox', 'akia', 'eyj']

function mayBeSecret(text: string) {
  const lower = text.toLowerCase()
  if (text.includes('=') || secretMarks.some((mark) => lower.includes(mark))) return true
  return text.split(/[^A-Za-z0-9]+/).some((run) => run.length >= 20 && /\d/.test(run) && /[A-Za-z]/.test(run))
}

/** An MCP call as "linear · list issues · open bugs" instead of "linear.list_issues". */
export function mcpCallTarget(name: string, input?: string) {
  const parts = /^([\w-]+)\.([\w-]+)$/.exec(name)
  const label = parts ? `${spacedName(parts[1]!.replace(/^claude_ai_/, ''))} · ${spacedName(parts[2]!)}` : name
  let values: unknown
  try {
    values = input ? JSON.parse(input) : undefined
  } catch {
    return label
  }
  if (typeof values !== 'object' || values === null) return label
  for (const key of tellingInputs) {
    const value = (values as Record<string, unknown>)[key]
    const line = typeof value === 'string' ? value.trim().split(/\r?\n/, 1)[0]?.trim() : undefined
    if (!line) continue
    // Strip URL credentials and query strings anywhere in the line, then drop secret-bearing values.
    const cleaned = line.replace(/(\w+:\/\/)(?:[^\s/@]*@)?([^\s?#]*)(?:[?#]\S*)?/g, '$1$2')
    if (mayBeSecret(cleaned)) continue
    const shown = cleaned.length > mcpTargetChars ? `${cleaned.slice(0, mcpTargetChars - 1)}…` : cleaned
    return `${label} · ${shown}`
  }
  return label
}

/** "12ms", "3.2s" or "1m 5s", from the time a provider reported. */
export function toolCallDuration(ms: number | undefined) {
  if (ms === undefined) return undefined
  if (ms < 1000) return `${Math.round(ms)}ms`
  return ms < 10_000 ? `${(Math.floor(ms / 100) / 10).toFixed(1)}s` : turnDurationLabel(Math.floor(ms / 1000))
}

const fileKinds: ReadonlySet<ToolCallKind> = new Set(['read', 'edit', 'create'])

/** A file link needs a path supplied by the provider adapter. */
export function toolCallPath(action: Pick<ToolCallView, 'kind' | 'path'> | undefined, fileCount?: number) {
  if (!action || !fileKinds.has(action.kind) || (fileCount ?? 0) > 1) return undefined
  const path = action.path?.trim()
  if (!path || /^[a-z][a-z0-9+.-]*:\/\//i.test(path)) return undefined
  return path
}

/** The counted object after a family's verb: "3 files", "the web 2 times". */
const counted: Record<Family, (n: number) => string> = {
  command: (n) => plural(n, 'command', 'commands'),
  read: (n) => plural(n, 'file', 'files'),
  webPage: (n) => plural(n, 'web page', 'web pages'),
  list: (n) => plural(n, 'folder', 'folders'),
  search: times,
  edit: (n) => plural(n, 'file', 'files'),
  create: (n) => plural(n, 'file', 'files'),
  web: (n) => (n === 1 ? 'the web' : `the web ${times(n)}`),
  other: (n) => plural(n, 'tool', 'tools')
}

const activeObjects: Partial<Record<Family, (n: number) => string>> = {
  command: (n) => (n === 1 ? 'a command' : counted.command(n)),
  search: () => '',
  web: () => 'the web',
  other: (n) => (n === 1 ? 'a tool' : counted.other(n))
}

/** The parts joined by commas, with no closing "and" (D-62). */
function sentence(parts: string[]) {
  const text = parts.join(', ')
  return text.charAt(0).toUpperCase() + text.slice(1)
}

/** Finished work precedes active work, with each family ordered by its first appearance. */
export function toolRunSummary(calls: Pick<ToolCallView, 'kind' | 'status' | 'target' | 'path'>[], live: boolean) {
  const only = calls.length === 1 ? calls[0] : undefined
  if (only?.status === 'unknown') return `Outcome unconfirmed · ${only.target}`
  const unconfirmed = calls.filter((call) => call.status === 'unknown').length

  // Declines have their own count. The sentence names them only when every call was declined.
  const allDeclined = calls.every((call) => call.status === 'declined')
  const finished = new Map<Family, number>()
  const active = new Map<Family, number>()
  const finishedPaths = new Set<string>()
  const activePaths = new Set<string>()
  for (const call of calls) {
    if (call.status === 'declined' && !allDeclined) continue
    const kind = call.kind === 'read' && /^https?:\/\//i.test(call.target) ? 'webPage' : family(call.kind)
    const tally = live && call.status === 'running' ? active : finished
    let added = 1
    if (call.path) {
      // Reading one file three times is one file.
      const seen = tally === active ? activePaths : finishedPaths
      const key = `${kind}:${call.path}`
      if (seen.has(key)) continue
      seen.add(key)
    } else if (kind === 'read') {
      // One command can read several files; its target lists them.
      added = call.target.split(', ').length
    }
    tally.set(kind, (tally.get(kind) ?? 0) + added)
  }

  const tense = allDeclined ? 'declined' : 'succeeded'
  const text = sentence([
    ...[...finished].map(([kind, n]) => `${verbs[kind][tense].toLowerCase()} ${counted[kind](n)}`),
    ...[...active].map(([kind, n]) => {
      const object = (activeObjects[kind] ?? counted[kind])(n)
      return `${verbs[kind].running.toLowerCase()} ${object}`.trimEnd()
    })
  ])
  return unconfirmed
    ? `${text} · ${countLabel(unconfirmed)} ${unconfirmed === 1 ? 'outcome' : 'outcomes'} unconfirmed`
    : text
}
