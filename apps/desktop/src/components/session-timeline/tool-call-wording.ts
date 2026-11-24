// The words of tool runs: the verb before each call's target and the sentence over a run
// ("Listed 1 directory, ran 1 command, and read 1 file"). The fixtures' samples use the same forms.
import type { ToolCallKind, ToolCallView } from './timeline-view'

type Status = ToolCallView['status']
type Family = Exclude<ToolCallKind, 'mcp'>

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

const plural = (n: number, one: string, many: string) => `${n} ${n === 1 ? one : many}`
const times = (n: number) => (n === 1 ? 'once' : `${n} times`)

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

/** The counted object after a family's verb: "3 files", "code twice". */
const counted: Record<Family, (n: number) => string> = {
  command: (n) => plural(n, 'command', 'commands'),
  read: (n) => plural(n, 'file', 'files'),
  list: (n) => plural(n, 'directory', 'directories'),
  search: (n) => `code ${times(n)}`,
  edit: (n) => plural(n, 'file', 'files'),
  create: (n) => plural(n, 'file', 'files'),
  web: (n) => `the web ${times(n)}`,
  other: (n) => plural(n, 'tool', 'tools')
}

function sentence(parts: string[]) {
  const text =
    parts.length > 2
      ? `${parts.slice(0, -1).join(', ')}, and ${parts.at(-1)}`
      : parts.length === 2
        ? `${parts[0]} and ${parts[1]}`
        : (parts[0] ?? '')
  return text.charAt(0).toUpperCase() + text.slice(1)
}

/** One sentence over a run of calls: "Running 2 commands" while live, "Ran 1 command and read 1 file" after. */
export function toolRunSummary(calls: Pick<ToolCallView, 'kind' | 'status' | 'target'>[], live: boolean) {
  const only = calls.length === 1 ? calls[0] : undefined
  if (only?.status === 'unknown') return `Outcome unconfirmed · ${only.target}`
  const unconfirmed = calls.filter((call) => call.status === 'unknown').length
  // A declined call did nothing, so a settled run counts it only when nothing else ran;
  // the run reports its declined calls on their own line.
  const acted = live ? calls : calls.filter((call) => call.status !== 'declined')
  const counting = acted.length ? acted : calls
  const tense = acted.length ? 'succeeded' : 'declined'
  const tally = new Map<Family, number>()
  for (const call of counting) tally.set(family(call.kind), (tally.get(family(call.kind)) ?? 0) + 1)
  const kinds = [...tally.keys()]
  const liveKind = kinds.length === 1 ? kinds[0]! : 'other'
  const text = live
    ? `${verbs[liveKind].running} ${counted[liveKind](calls.length)}`
    : sentence(kinds.map((kind) => `${verbs[kind][tense].toLowerCase()} ${counted[kind](tally.get(kind)!)}`))
  return unconfirmed ? `${text} · ${unconfirmed} outcome unconfirmed` : text
}
