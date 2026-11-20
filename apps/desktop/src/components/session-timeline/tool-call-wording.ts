// The words of tool runs: the verb before each call's target and the sentence over a run
// ("Ran 2 commands and edited 1 file"). The fixtures' samples use the same forms.
import type { ToolCallKind, ToolCallView } from './timeline-view'

type Status = ToolCallView['status']

const verbs: Record<'command' | 'edit' | 'other', Record<Exclude<Status, 'unknown'>, string>> = {
  command: {
    running: 'Running',
    succeeded: 'Ran',
    failed: 'Tried to run',
    interrupted: 'Ran',
    declined: 'Did not run'
  },
  edit: {
    running: 'Editing',
    succeeded: 'Edited',
    failed: 'Tried to edit',
    interrupted: 'Edited',
    declined: 'Did not edit'
  },
  other: { running: 'Using', succeeded: 'Used', failed: 'Tried to use', interrupted: 'Used', declined: 'Did not use' }
}

const webVerbs: Record<Exclude<Status, 'unknown'>, string> = {
  running: 'Searching',
  succeeded: 'Searched',
  failed: 'Tried to search',
  interrupted: 'Searched',
  declined: 'Did not search'
}

const family = (kind: ToolCallKind) => (kind === 'command' || kind === 'edit' ? kind : 'other')

/** The verb before a call's target. An unconfirmed outcome says so instead of guessing a verb. */
export function toolCallVerb(kind: ToolCallKind, status: Status) {
  if (status === 'unknown') return 'Outcome unconfirmed'
  return kind === 'web' ? webVerbs[status] : verbs[family(kind)][status]
}

const nouns = {
  command: ['command', 'commands'],
  edit: ['file', 'files'],
  other: ['tool', 'tools']
} as const

const count = (n: number, kind: keyof typeof nouns) => `${n} ${nouns[kind][n === 1 ? 0 : 1]}`

function sentence(parts: string[]) {
  const text = parts.length > 1 ? `${parts.slice(0, -1).join(', ')} and ${parts.at(-1)}` : (parts[0] ?? '')
  return text.charAt(0).toUpperCase() + text.slice(1)
}

/** One sentence over a run of calls: "Running 2 commands" while live, "Ran 1 command and edited 1 file" after. */
export function toolRunSummary(calls: Pick<ToolCallView, 'kind' | 'status' | 'target'>[], live: boolean) {
  const only = calls.length === 1 ? calls[0] : undefined
  if (only?.status === 'unknown') return `Outcome unconfirmed · ${only.target}`
  const tally = new Map<keyof typeof nouns, number>()
  for (const call of calls) tally.set(family(call.kind), (tally.get(family(call.kind)) ?? 0) + 1)
  const unconfirmed = calls.filter((call) => call.status === 'unknown').length
  const kinds = [...tally.keys()]
  const text = live
    ? `${verbs[kinds.length === 1 ? kinds[0]! : 'other'].running} ${count(calls.length, kinds.length === 1 ? kinds[0]! : 'other')}`
    : sentence(kinds.map((kind) => `${verbs[kind].succeeded.toLowerCase()} ${count(tally.get(kind)!, kind)}`))
  return unconfirmed ? `${text} · ${unconfirmed} outcome unconfirmed` : text
}
