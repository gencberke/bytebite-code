import type { ChildWorkState, ChildWorkUnreportedFact, ChildWorkView } from './child-work-view'

export const missingChildDetail = 'Could not find this subagent in the conversation.'

/** Recover a short task heading for a one-word native name without guessing from progress or results. */
export function childWorkTitle(title: string, brief?: string): string {
  if (!brief || /\s/.test(title)) return title
  const first = brief.trimStart().split(/\r?\n|[.!?](?:\s|$)/, 1)[0]!.trim()
  const heading = first.replace(/^(?:#{1,6}\s+|(?:task|title|görev|başlık):\s*)/iu, '')
  const words = heading.split(/\s+/)
  if (heading.length > 52 || words.length < 2 || words.length > 6 || !/^[\p{L}\p{M}\p{N} '’_-]+$/u.test(heading))
    return title
  if (words[0]!.toLowerCase() === title.toLowerCase()) return heading
  if (first === heading) return title
  return title === 'Subagent' ? heading : `${title} · ${heading}`
}

/**
 * The muted kind before a child's title: its role when the provider reported one. A delegated
 * task's child has none: its title names it (owner, 2026-12-07).
 */
export const childWorkKind = (child: Pick<ChildWorkView, 'role' | 'delegated'>) =>
  child.delegated ? undefined : child.role

/** The four visible states shown on a subagent row (GEN-308). */
export type ChildWorkVisualState = 'running' | 'waiting' | 'done' | 'failed'

/**
 * The badge on a child's mark: the visual state, except that only a completed child is green; a
 * stopped, unreported or lost child reads "done" beside a neutral ring (owner, 2026-12-06).
 */
export type ChildWorkBadge =
  'running' | 'background' | 'needs-answer' | 'needs-approval' | 'done' | 'neutral' | 'failed'

export function childWorkBadge({ state, waitingFor, background }: ChildWorkView): ChildWorkBadge {
  if (state === 'waiting') return waitingFor === 'answer' ? 'needs-answer' : 'needs-approval'
  if (state === 'running') return background ? 'background' : 'running'
  return state === 'completed' ? 'done' : state === 'failed' ? 'failed' : 'neutral'
}

export function childWorkVisualState(state: ChildWorkState): ChildWorkVisualState {
  if (state === 'running') return 'running'
  if (state === 'waiting') return 'waiting'
  if (state === 'failed') return 'failed'
  return 'done'
}

/**
 * The state word at the row's end, following the 4-state model (GEN-308): "running",
 * "awaiting approval" / "awaiting answer", "done", or "failed". Stopped, unreported, and
 * restart-lost subagents show muted "done" on the row and explain the exact reason in the
 * right side panel. Never says "running in background".
 */
export function childWorkStateLabel(
  child: Pick<ChildWorkView, 'state' | 'waitingFor' | 'background' | 'stop'>
): string {
  if (child.state === 'running' || child.state === 'waiting') {
    if (child.stop === 'sent') return 'stopping'
    if (child.stop === 'unconfirmed') return 'stop not confirmed'
  }
  if (child.state === 'running') return 'running'
  if (child.state === 'waiting') return child.waitingFor === 'answer' ? 'awaiting answer' : 'awaiting approval'
  if (child.state === 'failed') return 'failed'
  return 'done'
}

/**
 * Quiet note shown in the right side panel when a settled subagent did not finish normally
 * (stopped, outcome not reported, or lost at restart).
 */
export function childWorkOutcomeNote(
  child: Pick<ChildWorkView, 'state' | 'lostAt' | 'unreported'>
): string | undefined {
  if (child.state === 'stopped') return 'Stopped before finishing.'
  if (child.state === 'unknown' && child.lostAt) return childWorkLostNote(child.lostAt)
  if (child.state === 'ended' && !child.unreported) return 'Ended without a reported outcome.'
  return undefined
}

/** Whether a state is over; a settled child shows how long it ran instead of a ticking time. */
export const childWorkSettled = (state: ChildWorkState) => state !== 'running' && state !== 'waiting'

/** Ended and unknown carry no duration: the provider never said when the child stopped. */
export const childWorkShowsElapsed = (state: ChildWorkState) => state !== 'ended' && state !== 'unknown'

const factWords = (settled: boolean): Record<ChildWorkUnreportedFact, string> => ({
  brief: 'its brief',
  messages: 'its messages',
  outcome: settled ? 'how it ended' : 'its outcome'
})

/**
 * "Antigravity does not report this subagent's messages or its outcome." while it runs, and
 * "… or how it ended." once settled.
 */
export function childWorkUnreportedNote(
  unreported: NonNullable<ChildWorkView['unreported']>,
  state: ChildWorkState
): string {
  const words = unreported.facts.map((fact) => factWords(childWorkSettled(state))[fact])
  const list = words.length > 1 ? `${words.slice(0, -1).join(', ')} or ${words.at(-1)}` : words[0]
  return `${unreported.providerName} does not report ${list?.replace(/^its /, "this subagent's ")}.`
}

/** Why a child shows "end not reported". */
export function childWorkLostNote(lostAt: NonNullable<ChildWorkView['lostAt']>): string {
  if (lostAt === 'restart') return 'The app lost track of this subagent at a restart, before it reported an end.'
  if (lostAt === 'turn') return 'Its turn ended before this subagent reported an end.'
  return 'Its provider process ended before this subagent reported an end.'
}

/**
 * The end line's words after the kind and title, split so only "failed" takes the destructive
 * step: "finished" + " after 4m 2s".
 */
export function childWorkEndPhrase(child: Pick<ChildWorkView, 'state' | 'elapsedLabel'>): {
  verb: string
  after: string
} {
  const after = child.elapsedLabel ? ` after ${child.elapsedLabel}` : ''
  switch (child.state) {
    case 'completed':
      return { verb: 'finished', after }
    case 'failed':
      return { verb: 'failed', after }
    case 'stopped':
      return { verb: 'stopped', after }
    case 'ended':
      return { verb: 'ended', after: ', outcome not reported' }
    case 'unknown':
      return { verb: 'end not reported', after: '' }
    default:
      return { verb: 'is running', after: '' }
  }
}

/** What a delegated child asked its parent, as its Request notice names it (GEN-69). */
export type ChildWorkAsk = 'approval' | 'question'

/** A Request notice's words after the title: neutral and past, since the line keeps no live state. */
export const childWorkAskedPhrase = (asked: ChildWorkAsk) =>
  asked === 'approval' ? 'asked for approval' : 'asked a question'

/** Whether a child's message reached its parent's agent, where it did not or may not have. */
export type ChildWorkReportDelivery = 'failed' | 'uncertain'

/**
 * A child's message to its parent on the way, after its title (GEN-69): "reported", or what
 * became of one its parent's provider refused or never confirmed.
 */
export const childWorkReportedPhrase = (delivery?: ChildWorkReportDelivery) =>
  delivery === 'failed'
    ? 'report not delivered'
    : delivery === 'uncertain'
      ? 'report sent, delivery unconfirmed'
      : 'reported'

/** A Request notice in one line, where the child itself is not at hand: "Fixture check asked for approval". */
export const childWorkAskedLine = (title: string, asked: ChildWorkAsk) => `${title} ${childWorkAskedPhrase(asked)}`

/** A group's header: "3 subagents". */
export function childWorkGroupSummary(children: Pick<ChildWorkView, 'state'>[]): string {
  return `${children.length} ${children.length === 1 ? 'subagent' : 'subagents'}`
}

/**
 * A group's counts, in the order a reader acts on them: "1 awaiting approval, 1 running, 1
 * finished" while any runs. A settled group names only what needs a look ("1 failed"), and
 * nothing when every child finished, as a clean settled tool run.
 */
export function childWorkGroupCounts(
  children: Pick<ChildWorkView, 'state' | 'waitingFor' | 'background' | 'stop'>[]
): string | undefined {
  const live = children.some((child) => !childWorkSettled(child.state))
  const counts = new Map<string, number>()
  for (const child of children) {
    if (!live && childWorkVisualState(child.state) === 'done') continue
    const label = child.state === 'running' && !child.stop ? 'running' : childWorkStateLabel(child)
    counts.set(label, (counts.get(label) ?? 0) + 1)
  }
  const rank = ['awaiting approval', 'awaiting answer', 'stop not confirmed', 'stopping', 'running', 'failed']
  const order = [...counts.keys()].sort((a, b) => (rank.indexOf(a) + 1 || 99) - (rank.indexOf(b) + 1 || 99))
  return order.length ? order.map((label) => `${counts.get(label)} ${label}`).join(', ') : undefined
}

/** A result or progress as one plain line, as T3 Code shows it: Markdown links, code marks and line breaks dropped. */
export const childWorkPlainLine = (text: string) =>
  text
    .replace(/\[([^\]]+)\]\([^)]*\)/g, '$1')
    .replace(/`/g, '')
    .replace(/\s+/g, ' ')
    .trim()

/** A resolved Claude id may name a version while the catalog lists only its alias. */
export function childModelName(model: string) {
  const version = /^claude-(opus|sonnet|haiku)-(\d{1,2}(?:-\d{1,2})*)(?:-\d{8})?$/i.exec(model)
  if (version) return `${version[1]![0]!.toUpperCase()}${version[1]!.slice(1)} ${version[2]!.replaceAll('-', '.')}`
  return model
}

/** A short excerpt of this task's work. Its full text remains in the detail. */
export function childWorkPreview(child: ChildWorkView): string | undefined {
  const latest = childWorkSettled(child.state)
    ? child.failure || child.result || (child.state === 'completed' ? child.progress : childWorkOutcomeNote(child))
    : child.progress
  const text = latest || (!childWorkSettled(child.state) && child.brief ? `Brief · ${child.brief}` : undefined)
  if (!text) return undefined
  const line = childWorkPlainLine(text)
  if (line.length <= 240) return line
  let excerpt = ''
  let count = 0
  for (const character of line) {
    if (count++ === 240) return `${excerpt}…`
    excerpt += character
  }
  return excerpt
}

/** The shared approval card's title for a child's Request names the child: "Ping: Run cargo test?". */
export const childRequestTitle = (childTitle: string, requestTitle: string) => `${childTitle}: ${requestTitle}`

export const childWorkWording = {
  showFullBrief: 'Show full brief',
  showLess: 'Show less',
  briefHeading: 'Brief',
  workHeading: 'Activity',
  notReported: 'Not reported',
  resultHeading: 'Result',
  failureHeading: 'Failure',
  openSessionLabel: 'Open session',
  backToList: 'Back to subagents',
  viewActivity: 'View activity',
  noSubagents: 'No subagents yet'
}

/** The Session popover's subagent counts: "1 active · 3 done", or "3 done" once none run. */
export function subagentCountsLabel(counts: { active: number; done: number }): string {
  if (!counts.active) return `${counts.done} done`
  return counts.done ? `${counts.active} active · ${counts.done} done` : `${counts.active} active`
}
