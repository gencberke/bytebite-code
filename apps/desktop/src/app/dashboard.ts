import {
  dashboardLayouts,
  dashboardProject,
  type DashboardDisplay,
  type DashboardLayout
} from '../lib/dashboard-layout.ts'
import { ViewStore } from './view-store.ts'
import type { SessionController } from './session-controller'
import type { DashboardSource } from '../app-source/dashboard-source'
import type { Command, DashboardQuery, SessionSummary, UsageHistory } from '../generated/contracts'

export const recapMinutes = [0, 5, 10, 20, 30, 60, 180, 300, 1440] as const
export type SummaryInput = {
  projectId: string
  name: string
  sessions: { id: string; title: string; time: number; status: string; preview: string }[]
}
type Delivery = Extract<Command, { kind: 'queueMessage' | 'sendMessage' }>
type Recap = { text: string; revision: string }
type Saved = DashboardDisplay & {
  model: string
  effort?: string
  interval: number
  notes: string[]
  lastAttempt: number
  attempted?: Record<string, string>
  recaps: Record<string, Recap>
  suggestions: string[]
}
type ChatTurn = {
  model: string
  question: string
  answer: string
  atMs: number
  notes?: string[]
  /** The Session to open or message about this answer, when it concerns one project. */
  sessionId?: string
}
/** A recap shown in the conversation, before the exchange at this index. */
type OpenedRecap = { projectId: string; before: number }
type State = Saved & {
  prompt: string
  target: string
  draft: string
  turns: ChatTurn[]
  opened: OpenedRecap[]
  /** The question being answered. The prompt keeps it until the answer arrives. */
  asking?: string
  busy?: string
  error?: string
  storageError?: string
  pending?: Delivery
  receipt?: { id: string; label: string }
  undo?: string
  history?: UsageHistory
  usageError?: string
}
const empty: Saved = {
  layout: 'overview',
  model: '',
  interval: 0,
  notes: [],
  lastAttempt: 0,
  recaps: {},
  suggestions: []
}
function restore(key: string): Saved {
  try {
    const s = JSON.parse(window.localStorage.getItem(key) ?? 'null')
    if (
      s &&
      typeof s.model === 'string' &&
      (s.effort === undefined || typeof s.effort === 'string') &&
      recapMinutes.includes(s.interval) &&
      Number.isFinite(s.lastAttempt) &&
      Array.isArray(s.notes) &&
      Array.isArray(s.suggestions) &&
      [...s.notes, ...s.suggestions].every((v) => typeof v === 'string') &&
      s.recaps &&
      Object.values(s.recaps as Record<string, Recap>).every(
        (r) => typeof r.text === 'string' && typeof r.revision === 'string'
      )
    ) {
      // Balanced, Priorities and Focus were saved before the two layouts.
      const { focusProject, ...saved } = s
      const layout = dashboardLayouts.includes(s.layout) ? s.layout : 'overview'
      const selected = s.selectedProject ?? focusProject
      return {
        ...saved,
        recaps: Object.fromEntries(
          Object.entries(s.recaps as Record<string, Recap>).map(([id, recap]) => [
            id,
            { ...recap, text: dashboardExcerpt(recap.text, 8000) }
          ])
        ),
        suggestions: boundedSuggestions(s.suggestions),
        layout,
        // Overview starts across projects: the conversation that opened a recap does not outlive the window.
        selectedProject: layout === 'reading' && typeof selected === 'string' ? selected : undefined,
        usageFolded: s.usageFolded === true
      }
    }
  } catch {
    /* An unreadable preference must never enable automatic requests. */
  }
  return empty
}
// Never split a UTF-16 pair at the context boundary. The host parses the
// serialized JSON again before matching it to a provider conversation.
export function dashboardExcerpt(text: string, limit: number) {
  return text.slice(0, limit).replace(/[\uD800-\uDBFF]$/, '')
}
function boundedSuggestions(values: string[]) {
  return values
    .filter((s) => s.trim())
    .slice(0, 3)
    .map((s) => dashboardExcerpt(s.trim(), 300))
}

/** Whether the text names the project as a word, so `api` is not found in `rapid`. */
function names(text: string, project: string) {
  const name = project.toLowerCase().replace(/[.*+?^${}()|[\]\\]/g, '\\$&')
  return new RegExp(`(?<![\\p{L}\\p{N}_-])${name}(?![\\p{L}\\p{N}_-])`, 'u').test(text.toLowerCase())
}

export function revision(project: SummaryInput) {
  return JSON.stringify(project.sessions.map((s) => [s.id, s.time, s.status]))
}
export function due(state: Pick<Saved, 'interval' | 'lastAttempt' | 'model'>, now: number) {
  return !!state.model && state.interval > 0 && now - state.lastAttempt >= state.interval * 60_000
}
export function dashboardFocused() {
  return document.visibilityState === 'visible' && document.hasFocus()
}
export class DashboardFlow {
  readonly view: ViewStore<State>
  private readonly key: string
  private requestId?: string
  private previousRequestId?: string
  private stopping = false
  private automatic = false
  private readonly undos: { label: string; action: () => void; expire: () => void }[] = []
  private reading = false
  private readonly controller: SessionController
  private readonly source: DashboardSource
  constructor(controller: SessionController, source: DashboardSource) {
    this.controller = controller
    this.source = source
    this.key = 'bytebite.dashboard.' + (controller.frame.read().storage?.path ?? 'default')
    let pending: Delivery | undefined
    try {
      const saved = JSON.parse(window.localStorage.getItem(this.key + '.delivery') ?? 'null')
      if (
        (saved?.kind === 'sendMessage' || saved?.kind === 'queueMessage') &&
        typeof saved.sessionId === 'string' &&
        typeof saved.text === 'string' &&
        typeof saved.commandId === 'string'
      )
        pending = saved
    } catch {
      /* No recoverable receipt. */
    }
    this.view = new ViewStore<State>({
      ...restore(this.key),
      turns: [],
      opened: [],
      prompt: '',
      draft: '',
      target: '',
      pending
    })
  }
  private patch(change: Partial<State>) {
    this.view.publish({ ...this.view.read(), ...change })
  }
  private save(change: Partial<Saved>) {
    const {
      model,
      effort,
      interval,
      notes,
      recaps,
      suggestions,
      lastAttempt,
      attempted,
      layout,
      selectedProject,
      usageFolded
    } = {
      ...this.view.read(),
      ...change
    }
    try {
      window.localStorage.setItem(
        this.key,
        JSON.stringify({
          model,
          effort,
          interval,
          notes,
          recaps,
          suggestions,
          lastAttempt,
          attempted,
          layout,
          selectedProject,
          usageFolded
        })
      )
      this.patch({ ...change, storageError: undefined })
      return true
    } catch {
      this.patch({ storageError: 'Dashboard preferences could not be saved.' })
      return false
    }
  }
  private display(change: Partial<DashboardDisplay>) {
    if (!this.save(change)) this.patch(change)
  }
  setLayout = (layout: DashboardLayout) => {
    this.display({ layout })
  }
  foldUsage = (usageFolded: boolean) => {
    this.display({ usageFolded })
  }
  /** Browsing replaces a recap nobody has asked about yet, so the conversation keeps only those that led somewhere. */
  selectProject = (selectedProject?: string) => {
    const { turns, asking, opened } = this.view.read()
    const before = turns.length + (asking === undefined ? 0 : 1)
    this.display({ selectedProject })
    this.patch({
      opened: [
        ...opened.filter((recap) => recap.before < before),
        ...(selectedProject ? [{ projectId: selectedProject, before }] : [])
      ]
    })
  }
  configure = (interval: number) => {
    if (recapMinutes.some((value) => value === interval)) this.save({ interval, lastAttempt: Date.now() })
  }
  update = (change: Partial<Pick<State, 'model' | 'target' | 'prompt' | 'draft'>>) => {
    if (this.view.read().busy) return
    if (change.model !== undefined) {
      if (change.model !== this.view.read().model)
        this.save({
          model: change.model,
          effort: undefined,
          attempted: {},
          recaps: {},
          suggestions: [],
          lastAttempt: Date.now()
        })
      return
    }
    this.patch({ ...change, ...(change.target !== undefined ? { draft: '' } : {}), error: undefined })
  }
  setEffort = (effort: string) => {
    if (!this.view.read().busy && this.view.read().model) this.save({ effort })
  }
  private offer(label: string, action: () => void) {
    const expire = () => {
      clearTimeout(timer)
      this.undos.splice(this.undos.indexOf(entry), 1)
      this.patch({ undo: this.undos.at(-1)?.label })
    }
    const entry = { label, action, expire }
    const timer = setTimeout(expire, 10000)
    this.undos.push(entry)
    this.patch({ undo: label })
  }
  undo = () => {
    const entry = this.undos.at(-1)
    entry?.expire()
    entry?.action()
  }
  clear = () => {
    if (this.view.read().busy) return
    const { turns, opened, layout, selectedProject } = this.view.read()
    this.previousRequestId = undefined
    this.patch({ turns: [], opened: [], prompt: '', error: undefined })
    // The reader keeps its project. In Overview the project was part of the conversation.
    if (layout === 'overview') this.display({ selectedProject: undefined })
    this.offer('Undo clear', () => {
      // A post-Clear conversation cannot know the exchanges restored here.
      this.previousRequestId = undefined
      const current = this.view.read()
      this.patch({
        turns: [...turns, ...current.turns],
        opened: [...opened, ...current.opened.map((r) => ({ ...r, before: r.before + turns.length }))]
      })
      if (!current.selectedProject) this.display({ selectedProject })
    })
  }
  addNote = (value: string) => {
    const text = value.trim()
    const { notes } = this.view.read()
    if (text.length > 1000 || notes.join('').length + text.length > 6000) {
      this.patch({ error: 'Keep Dashboard notes within 6,000 characters in total.' })
      return false
    }
    return !!text && !notes.includes(text) && this.save({ notes: [...notes, text] })
  }
  // Notes are immutable and unique, so their text is also their persistent identity.
  removeNote = (note: string) => {
    const { notes } = this.view.read()
    const index = notes.indexOf(note)
    if (index >= 0 && this.save({ notes: notes.filter((_, i) => i !== index) }))
      this.offer('Undo delete', () => {
        const next = [...this.view.read().notes]
        if (!next.includes(note)) {
          next.splice(index, 0, note)
          this.save({ notes: next })
        }
      })
  }
  private lastUsageReadAt = 0
  usage = async (force = true) => {
    if (this.reading) return
    if (!force && this.view.read().history && Date.now() - this.lastUsageReadAt < 30_000) return
    this.reading = true
    this.patch({ usageError: undefined })
    try {
      this.patch({ history: await this.source.usage() })
      this.lastUsageReadAt = Date.now()
    } catch {
      this.patch({ usageError: 'Could not read usage history.' })
    } finally {
      this.reading = false
    }
  }
  cancel = () => {
    const id = this.requestId
    if (!id) return
    this.stopping = true
    this.patch({ busy: 'Stopping…', error: undefined })
    void this.source.cancel(id).catch(() => {
      if (this.requestId === id) this.patch({ error: 'Could not confirm cancellation. Try Stop again.' })
    })
  }
  cancelAutomatic = () => {
    if (this.automatic && !this.stopping) this.cancel()
  }
  private async generate(
    selection: DashboardQuery['selection'],
    task: string,
    input: object,
    apply: (result: Awaited<ReturnType<DashboardSource['request']>>, requestId: string) => void | Promise<void>,
    {
      automatic = false,
      previousRequestId,
      asking
    }: { automatic?: boolean; previousRequestId?: string; asking?: string } = {}
  ) {
    if (this.view.read().busy || this.view.read().storageError) return
    this.automatic = automatic
    const requestId = this.controller.commandId()
    this.requestId = requestId
    this.patch({ busy: task, asking, error: undefined })
    try {
      const result = await this.source.request({
        requestId,
        previousRequestId,
        selection,
        input: JSON.stringify(input)
      })
      if (this.stopping) return
      this.requestId = undefined
      await apply(result, requestId)
    } catch (error) {
      if (!this.stopping) this.patch({ error: String(error) })
    } finally {
      this.requestId = undefined
      this.automatic = false
      this.stopping = false
      const current = this.view.read()
      const maxBefore = current.turns.length
      const opened = current.opened.some((entry) => entry.before > maxBefore)
        ? current.opened.map((entry) => (entry.before > maxBefore ? { ...entry, before: maxBefore } : entry))
        : current.opened
      this.patch({ busy: undefined, asking: undefined, opened })
    }
  }
  refresh = (selection: DashboardQuery['selection'], recent: SummaryInput[], auto = false) => {
    const state = this.view.read()
    if (state.busy || !recent.length) return
    const changed = recent.filter(
      (p) => (auto ? state.attempted?.[p.projectId] : state.recaps[p.projectId]?.revision) !== revision(p)
    )
    if (
      auto &&
      (!changed.length || !due(state, Date.now()) || !dashboardFocused() || !this.controller.frame.read().dashboard)
    )
      return
    const projects = (changed.length ? changed : recent).slice(0, 8)
    // Record attempts before starting a paid request. An incomplete response, stop
    // or reload must not schedule the same input over and over.
    const attempted: Record<string, string> = {}
    for (const p of recent) {
      const previous = state.attempted?.[p.projectId]
      if (previous) attempted[p.projectId] = previous
    }
    for (const p of projects) attempted[p.projectId] = revision(p)
    if (!this.save({ lastAttempt: Date.now(), attempted })) return
    return this.generate(
      selection,
      'Updating recap…',
      { task: 'recap', projects, notes: state.notes },
      (result) => {
        const recaps: Saved['recaps'] = {}
        for (const project of recent) {
          const previous = state.recaps[project.projectId]
          if (previous) recaps[project.projectId] = previous
        }
        let incomplete = false
        for (const p of projects) {
          const summary = result.recaps.find((r) => r.projectId === p.projectId)?.text.trim()
          if (!summary) {
            incomplete = true
            continue
          }
          recaps[p.projectId] = { text: dashboardExcerpt(summary, 8000), revision: revision(p) }
        }
        if (incomplete) this.patch({ error: 'Incomplete recap. Refresh to try missing projects again.' })
        this.save({ recaps, suggestions: boundedSuggestions(result.suggestions) })
      },
      { automatic: auto }
    )
  }
  ask = (
    selection: DashboardQuery['selection'],
    question: string,
    projects: SummaryInput[],
    {
      focusSuggestion,
      resume,
      recent = projects.filter((p) => p.sessions[0]!.time >= Date.now() - 7 * 86400000)
    }: { focusSuggestion?: boolean; resume?: boolean; recent?: SummaryInput[] } = {}
  ) => {
    const state = this.view.read()
    if (!question.trim()) return
    const named = projects.filter((p) => question.toLowerCase().includes(p.name.toLowerCase()))
    const projectId = dashboardProject(
      state,
      recent.map((p) => p.projectId)
    )
    const focused = recent.find((p) => p.projectId === projectId)
    const context = focused && (focusSuggestion || !named.length) ? [focused] : named.length ? named : recent
    const history: { question: string; answer: string }[] = []
    const recap = focused && state.recaps[focused.projectId]?.text
    const input = {
      task: 'ask',
      notes: state.notes,
      projects: context.slice(0, 8),
      ...(focused && context.includes(focused)
        ? { reading: { projectId: focused.projectId, recap: recap && dashboardExcerpt(recap, 8000) } }
        : {}),
      history,
      question
    }
    // On a failed or invalidated resume the engine must restart from confirmed
    // exchanges only. Fit the newest ones inside the host's UTF-16 budget.
    const budget = () => 96 * 1024 - JSON.stringify(input).length
    let remaining = budget()
    if (remaining < 0 && input.reading) {
      input.reading.recap = undefined
      remaining = budget()
    }
    while (remaining < 0 && input.projects.length) {
      const last = input.projects.at(-1)!
      if (input.projects.length === 1 && last.sessions.length > 1) {
        input.projects[0] = { ...last, sessions: last.sessions.slice(0, -1) }
      } else input.projects.pop()
      remaining = budget()
    }
    if (remaining < 0) {
      this.patch({ error: 'Shorten the question or Dashboard notes and try again.' })
      return
    }
    for (let i = state.turns.length - 1; i >= 0 && (resume || history.length < 4); i--) {
      const t = state.turns[i]!
      if (t.model !== state.model) continue
      const turn = { question: dashboardExcerpt(t.question, 800), answer: dashboardExcerpt(t.answer, 1200) }
      remaining -= JSON.stringify(turn).length + (history.length ? 1 : 0)
      if (remaining < 0) break
      history.push(turn)
    }
    history.reverse()
    return this.generate(
      selection,
      'Thinking…',
      input,
      (result, requestId) => {
        const answer = dashboardExcerpt(result.answer.trim(), 24000)
        if (!answer) throw new Error('The model returned no answer.')
        const notes = state.notes.filter((_, index) => result.usedNotes.includes(index))
        const turns = this.view.read().turns
        const mentioned = input.projects.filter((p) => names(answer, p.name))
        const about = mentioned.length === 1 ? mentioned : input.projects
        // Undo may have changed the transcript while this answer was running.
        this.previousRequestId = turns === state.turns ? requestId : undefined
        this.patch({
          turns: [
            ...turns,
            {
              model: state.model,
              question,
              answer,
              notes,
              atMs: Date.now(),
              sessionId: about.length === 1 ? about[0]!.sessions[0]!.id : undefined
            }
          ],
          asking: undefined,
          prompt: state.prompt === question ? '' : state.prompt
        })
      },
      { previousRequestId: resume ? this.previousRequestId : undefined, asking: question }
    )
  }
  private target(id: string) {
    return this.controller.sidebar.read().sessions.find((s) => s.id === id && !s.archive)
  }
  write = (selection: DashboardQuery['selection'], direct: boolean) => {
    const { target, prompt } = this.view.read()
    const row = this.target(target)
    if (this.view.read().pending || !row || !prompt.trim()) return
    // A directly authorized message sees only the user's instruction, never other sessions or notes.
    return this.generate(selection, 'Writing message…', { task: 'draft', instruction: prompt }, async (result) => {
      const draft = dashboardExcerpt(result.draft.trim(), 16000)
      if (!draft || draft.startsWith('/')) throw new Error('No usable message was generated.')
      this.patch({ draft })
      if (direct) await this.deliver(row, draft)
    })
  }
  send = async () => {
    const { target, draft, busy } = this.view.read()
    const row = this.target(target)
    if (this.view.read().pending || busy || !draft.trim() || !row) return
    try {
      await this.deliver(row, draft)
    } finally {
      this.patch({ busy: undefined })
    }
  }
  private async deliver(original: SessionSummary, text: string) {
    const row = this.target(original.id)
    if (
      !row ||
      row.providerInstance !== original.providerInstance ||
      row.latestTurnStatus === 'stopping' ||
      text.trim().startsWith('/')
    ) {
      this.patch({ error: 'Check the target and message before sending.' })
      return
    }
    const queued = row.latestTurnStatus === 'working' || row.queue.entries.length > 0 || row.queue.paused
    const common = { sessionId: row.id, text, commandId: this.controller.commandId() }
    const command: Delivery = queued
      ? { ...common, kind: 'queueMessage', modelSelection: row.nextModelSelection ?? row.latestModelSelection }
      : { ...common, kind: 'sendMessage' }
    try {
      window.localStorage.setItem(this.key + '.delivery', JSON.stringify(command))
    } catch {
      this.patch({ error: 'Could not save the pending message. Nothing was sent.' })
      return
    }
    await this.dispatch(command)
  }
  retry = async () => {
    const { pending, busy } = this.view.read()
    if (!pending || busy) return
    try {
      await this.dispatch(pending)
    } finally {
      this.patch({ busy: undefined })
    }
  }
  private async dispatch(command: Delivery) {
    const id = command.sessionId
    const title = this.target(id)?.title ?? id
    this.patch({ busy: 'Sending…', error: undefined })
    let result
    try {
      result = await this.controller.source.submit(command)
    } catch {
      this.patch({ pending: command, receipt: { id, label: title }, target: '', draft: '', prompt: '' })
      return
    }
    const key = this.key + '.delivery'
    try {
      window.localStorage.removeItem(key)
    } catch {
      try {
        window.localStorage.setItem(key, 'null')
      } catch {
        this.patch({ storageError: 'Could not clear the saved delivery. Its status may appear pending after reload.' })
      }
    }
    if (!result.accepted) {
      this.patch({ pending: undefined, error: result.error ?? 'Message refused.', target: id, draft: command.text })
      return
    }
    this.patch({
      pending: undefined,
      receipt: { id, label: (command.kind === 'queueMessage' ? 'Queued for ' : 'Sent to ') + title },
      target: '',
      draft: '',
      prompt: ''
    })
  }
}

const flows = new WeakMap<SessionController, DashboardFlow>()
export function dashboardFor(controller: SessionController, source: DashboardSource) {
  let flow = flows.get(controller)
  if (!flow) {
    flow = new DashboardFlow(controller, source)
    flows.set(controller, flow)
  }
  return flow
}
