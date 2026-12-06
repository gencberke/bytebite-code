import type { ChildWorkState, ChildWorkUnreportedFact, ChildWorkView } from './child-work-view'

/** The muted kind before a child's title: its role when the provider reported one. */
export const childWorkKind = (child: Pick<ChildWorkView, 'role'>) => child.role ?? 'Subagent'

const settledLabel: Record<Exclude<ChildWorkState, 'running' | 'waiting'>, string> = {
  completed: 'finished',
  failed: 'failed',
  stopped: 'stopped',
  ended: 'ended, outcome not reported',
  unknown: 'end not reported'
}

/**
 * The state word at the row's end, always shown, as a background task's meta: "running",
 * "running in background", "stopping", "awaiting approval".
 */
export function childWorkStateLabel(
  child: Pick<ChildWorkView, 'state' | 'waitingFor' | 'background' | 'stop'>
): string {
  if (child.state === 'running' || child.state === 'waiting') {
    if (child.stop === 'sent') return 'stopping'
    if (child.stop === 'unconfirmed') return 'stop not confirmed'
  }
  if (child.state === 'running') return child.background ? 'running in background' : 'running'
  if (child.state === 'waiting') return child.waitingFor === 'answer' ? 'awaiting answer' : 'awaiting approval'
  return settledLabel[child.state]
}

/** Whether a state is over; a settled child shows how long it ran instead of a ticking time. */
export const childWorkSettled = (state: ChildWorkState) => state !== 'running' && state !== 'waiting'

/** Ended and unknown carry no duration: the provider never said when the child stopped. */
export const childWorkShowsElapsed = (state: ChildWorkState) => state !== 'ended' && state !== 'unknown'

/** A progress the provider gave as a bare tool name ("Bash") reads as what the child last used. */
export const childWorkToolProgress = (toolName: string) => `Last used ${toolName}`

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
  return lostAt === 'restart'
    ? 'The app lost track of this subagent at a restart, before it reported an end.'
    : 'Its provider process ended before this subagent reported an end.'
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
    if (!live && child.state === 'completed') continue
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

/** The shared approval card's title for a child's Request names the child: "Ping: Run cargo test?". */
export const childRequestTitle = (childTitle: string, requestTitle: string) => `${childTitle}: ${requestTitle}`

export const childWorkWording = {
  stop: (title: string) => `Stop ${title}`,
  stopAgain: (title: string) => `Stop ${title} again`,
  openSession: (title: string) => `Open ${title} in its Session`,
  open: (title: string) => `Open ${title}`,
  newWork: 'New work:',
  showFullBrief: 'Show full brief',
  showLess: 'Show less',
  runsOnItsOwn: 'Runs on its own',
  backToParent: (parentTitle: string) => `Back to ${parentTitle}`,
  showWork: 'Show work',
  hideWork: 'Hide work'
}
