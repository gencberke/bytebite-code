import type { ChildWorkState, ChildWorkUnreportedFact, ChildWorkView } from './child-work-view'

/** The muted kind before a child's title: its role when the provider reported one. */
export const childWorkKind = (child: Pick<ChildWorkView, 'role'>) => child.role ?? 'Subagent'

const settledLabel: Record<Exclude<ChildWorkState, 'running' | 'waiting'>, string> = {
  completed: 'finished',
  failed: 'failed',
  stopped: 'stopped',
  ended: 'outcome not reported',
  unknown: 'end not reported'
}

/** The state word at the row's end, as a background task's meta: "running", "awaiting approval". */
export function childWorkStateLabel(child: Pick<ChildWorkView, 'state' | 'waitingFor'>): string {
  if (child.state === 'running') return 'running'
  if (child.state === 'waiting') return child.waitingFor === 'answer' ? 'awaiting answer' : 'awaiting approval'
  return settledLabel[child.state]
}

/** Whether a state is over; a settled child shows how long it ran instead of a ticking time. */
export const childWorkSettled = (state: ChildWorkState) => state !== 'running' && state !== 'waiting'

/** Ended and unknown carry no duration: the provider never said when the child stopped. */
export const childWorkShowsElapsed = (state: ChildWorkState) => state !== 'ended' && state !== 'unknown'

const factWords: Record<ChildWorkUnreportedFact, string> = {
  brief: 'its brief',
  messages: 'its messages',
  outcome: 'how it ended'
}

/** "Antigravity does not report this subagent's messages or how it ended." */
export function childWorkUnreportedNote(unreported: NonNullable<ChildWorkView['unreported']>): string {
  const words = unreported.facts.map((fact) => factWords[fact])
  const list = words.length > 1 ? `${words.slice(0, -1).join(', ')} or ${words.at(-1)}` : words[0]
  return `${unreported.providerName} does not report ${list?.replace(/^its /, "this subagent's ")}.`
}

/** The end line before a provider-origin Turn: "finished after 4m 2s". */
export function childWorkEndPhrase(child: Pick<ChildWorkView, 'state' | 'elapsedLabel'>): string {
  const after = child.elapsedLabel ? ` after ${child.elapsedLabel}` : ''
  switch (child.state) {
    case 'completed':
      return `finished${after}`
    case 'failed':
      return `failed${after}`
    case 'stopped':
      return `stopped${after}`
    case 'ended':
      return 'ended, outcome not reported'
    case 'unknown':
      return 'end not reported'
    default:
      return 'is running'
  }
}

/** A group's header sentence: "Running 3 subagents" while any runs, "Ran 3 subagents" after. */
export function childWorkGroupSummary(children: Pick<ChildWorkView, 'state'>[]): string {
  const live = children.some((child) => !childWorkSettled(child.state))
  const noun = children.length === 1 ? 'subagent' : 'subagents'
  return `${live ? 'Running' : 'Ran'} ${children.length} ${noun}`
}

/**
 * A group's counts, in the order a reader acts on them: "1 awaiting approval, 2 running, 1 failed".
 * A group whose every child finished says nothing more, as a clean settled tool run.
 */
export function childWorkGroupCounts(children: Pick<ChildWorkView, 'state' | 'waitingFor'>[]): string | undefined {
  const order: string[] = []
  const counts = new Map<string, number>()
  for (const child of children) {
    const label = childWorkStateLabel(child)
    if (!counts.has(label)) order.push(label)
    counts.set(label, (counts.get(label) ?? 0) + 1)
  }
  const rank = ['awaiting approval', 'awaiting answer', 'running', 'failed', 'stopped', 'finished']
  order.sort((a, b) => (rank.indexOf(a) + 1 || 99) - (rank.indexOf(b) + 1 || 99))
  if (order.length === 1 && order[0] === 'finished') return undefined
  return order.map((label) => `${counts.get(label)} ${label}`).join(', ')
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
  openSession: 'Open Session',
  open: (title: string) => `Open ${title}`,
  runsOnItsOwn: 'Runs on its own',
  backToParent: (parentTitle: string) => `Back to ${parentTitle}`,
  showWork: 'Show work',
  hideWork: 'Hide work'
}
