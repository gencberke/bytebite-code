import type {
  ChangeFile,
  ChangeScope,
  ChangesData,
  ChangesSource,
  ChangesSourceState,
  SessionChanges,
  TurnCapture
} from '../app-source/changes-source'
import type { Session } from '../generated/contracts'
import type { MockClock } from './mock-clock'

export type ChangesProfile = 'ready' | 'failure' | 'no-git' | 'large' | 'binary' | 'empty'
type Context = { clock: MockClock; sessions: Map<string, Session>; changed?: (sessionId: string) => void }

function filesFor(position: number, profile: ChangesProfile): ChangeFile[] {
  if (profile === 'empty') return []
  const number = position + 1
  const file: ChangeFile = {
    path: `src/workspace-${number}.ts`,
    change: 'modified',
    additions: number + 1,
    deletions: 1,
    hunks: [
      [
        { kind: 'context', oldNumber: 1, newNumber: 1, text: 'export function update() {' },
        { kind: 'removed', oldNumber: 2, text: '  return previous' },
        ...Array.from({ length: number + 1 }, (_, index) => ({
          kind: 'added' as const,
          newNumber: index + 2,
          text: `  snapshot${number}.step${index + 1}()`
        })),
        { kind: 'context', oldNumber: 3, newNumber: number + 3, text: '}' }
      ]
    ],
    availability: 'ready'
  }
  if (profile === 'large')
    return [
      file,
      {
        path: `data/snapshot-${number}.json`,
        change: 'modified',
        additions: 1200,
        deletions: 300,
        hunks: [],
        availability: 'large'
      }
    ]
  if (profile === 'binary')
    return [
      file,
      {
        path: `assets/image-${number}.png`,
        change: 'modified',
        additions: 0,
        deletions: 0,
        hunks: [],
        availability: 'binary'
      }
    ]
  return [file]
}

/** Deterministic, in-memory snapshot simulation; it does not access Git or the filesystem. */
export class MockChanges implements ChangesSource {
  private state: ChangesSourceState = { sessions: {} }
  private profiles = new Map<string, ChangesProfile>()
  private listeners = new Set<() => void>()
  private scopeGeneration = new Map<string, number>()
  private live = true
  private context: Context
  constructor(context: Context) {
    this.context = context
  }
  read = () => this.state
  subscribe = (listener: () => void) => {
    this.listeners.add(listener)
    return () => {
      this.listeners.delete(listener)
    }
  }
  profileFor(id: string) {
    return this.profile(id)
  }
  private profile(id: string) {
    return this.profiles.get(id) ?? (this.context.sessions.get(id)?.projectId ? 'ready' : 'no-git')
  }
  private files(id: string, position: number, profile: ChangesProfile) {
    const mode = this.context.sessions.get(id)?.turns[position]?.runtimeMode ?? ''
    return filesFor(position, /Read only|Plan/.test(mode) ? 'empty' : profile)
  }
  private ensure(id: string): SessionChanges | undefined {
    if (!this.live) return undefined
    const existing = this.state.sessions[id]
    if (existing) return existing
    const session = this.context.sessions.get(id)
    if (!session) return undefined
    const profile = this.profile(id)
    const available = profile !== 'no-git'
    const turns: TurnCapture[] = session.turns.map((turn, index) => ({
      turnId: turn.id,
      position: index,
      status: !available
        ? 'untracked'
        : turn.status === 'working' || turn.status === 'stopping'
          ? 'capturing'
          : profile === 'failure'
            ? 'failed'
            : 'ready',
      files:
        available && profile !== 'failure' && turn.status !== 'working' && turn.status !== 'stopping'
          ? this.files(id, index, profile)
          : []
    }))
    const initial: SessionChanges = {
      git: available ? 'available' : 'unavailable',
      baselinePosition: available ? 0 : null,
      selectedScope: 'all',
      turns,
      data: { kind: 'ready', files: [] }
    }
    this.save(id, initial)
    return this.state.sessions[id]
  }
  private data(state: SessionChanges): ChangesData {
    if (state.git !== 'available') return state.git === 'initializing' ? { kind: 'loading' } : { kind: 'no-git' }
    const turns =
      state.selectedScope === 'all' ? state.turns : state.turns.filter((turn) => turn.turnId === state.selectedScope)
    if (turns.some((turn) => turn.status === 'capturing')) return { kind: 'loading' }
    if (turns.some((turn) => turn.status === 'failed'))
      return { kind: 'error', message: 'Workspace changes could not be captured. Retry to recover the snapshot.' }
    if (state.selectedScope !== 'all' && turns.some((turn) => turn.status === 'untracked'))
      return { kind: 'error', message: 'This turn is before the available Git baseline.' }
    return { kind: 'ready', files: turns.flatMap((turn) => (turn.status === 'ready' ? turn.files : [])) }
  }
  private save(id: string, value: SessionChanges) {
    const next = { ...value, data: this.data(value) }
    this.state = { sessions: { ...this.state.sessions, [id]: next } }
    for (const listener of this.listeners) listener()
    this.context.changed?.(id)
  }
  private fence(id: string) {
    this.scopeGeneration.set(id, (this.scopeGeneration.get(id) ?? 0) + 1)
  }
  setProfile(id: string, profile: ChangesProfile) {
    if (!this.live || !this.context.sessions.has(id)) return
    this.profiles.set(id, profile)
    this.fence(id)
    const current = this.state.sessions[id] ?? this.ensure(id)
    if (!current) return
    if (profile === 'no-git') {
      this.save(id, {
        ...current,
        git: 'unavailable',
        baselinePosition: null,
        turns: current.turns.map((turn) => ({ ...turn, status: 'untracked', files: [] }))
      })
      return
    }
    // Presets replace tracked terminal snapshots for diagnostics; they do not
    // reconstruct turns that precede a Git baseline or interrupt a capture.
    const turns = current.turns.map((turn): TurnCapture =>
      turn.status === 'ready' || turn.status === 'failed'
        ? {
            ...turn,
            status: profile === 'failure' ? 'failed' : 'ready',
            files: profile === 'failure' ? [] : this.files(id, turn.position, profile)
          }
        : turn
    )
    this.save(id, { ...current, turns })
  }
  started(id: string, turnId: string) {
    const current = this.ensure(id)
    if (!current || current.turns.some((turn) => turn.turnId === turnId)) return
    const position = this.context.sessions.get(id)?.turns.findIndex((turn) => turn.id === turnId) ?? -1
    if (position < 0) return
    this.save(id, {
      ...current,
      turns: [
        ...current.turns,
        { turnId, position, status: current.git === 'available' ? 'capturing' : 'untracked', files: [] }
      ]
    })
  }
  settled(id: string, turnId: string) {
    const current = this.ensure(id)
    const turn = current?.turns.find((item) => item.turnId === turnId)
    if (!current || !turn || turn.status !== 'capturing') return
    const profile = this.profile(id)
    this.save(id, {
      ...current,
      turns: current.turns.map((item) =>
        item.turnId === turnId
          ? {
              ...item,
              status: profile === 'failure' ? 'failed' : 'ready',
              files: profile === 'failure' ? [] : this.files(id, item.position, profile)
            }
          : item
      )
    })
  }
  selectScope(id: string, scope: ChangeScope) {
    const current = this.ensure(id)
    if (!current || (scope !== 'all' && !current.turns.some((turn) => turn.turnId === scope))) return false
    this.fence(id)
    // Abandoned file loads return to their actionable state.
    const turns = current.turns.map((turn) => ({
      ...turn,
      files: turn.files.map((file) =>
        file.availability === 'loading' ? { ...file, availability: 'large' as const } : file
      )
    }))
    this.save(id, { ...current, selectedScope: scope, turns })
    return true
  }
  loadLargeFile(id: string, path: string) {
    const current = this.ensure(id)
    if (
      !current ||
      current.data.kind !== 'ready' ||
      !current.data.files.some((file) => file.path === path && file.availability === 'large')
    )
      return false
    const scope = current.selectedScope
    const generation = this.scopeGeneration.get(id) ?? 0
    const update = (state: SessionChanges, availability: ChangeFile['availability']) => ({
      ...state,
      turns: state.turns.map((turn) => ({
        ...turn,
        files: turn.files.map((file) =>
          file.path === path && (scope === 'all' || turn.turnId === scope)
            ? {
                ...file,
                availability,
                hunks:
                  availability === 'ready'
                    ? [
                        [
                          ...Array.from({ length: file.deletions }, (_, index) => ({
                            kind: 'removed' as const,
                            oldNumber: index + 1,
                            text:
                              index === 0
                                ? '{'
                                : index === file.deletions - 1
                                  ? '}'
                                  : `  "previous-${index}": ${index}${index === file.deletions - 2 ? '' : ','}`
                          })),
                          ...Array.from({ length: file.additions }, (_, index) => ({
                            kind: 'added' as const,
                            newNumber: index + 1,
                            text:
                              index === 0
                                ? '{ "snapshot": true,'
                                : index === file.additions - 1
                                  ? '}'
                                  : `  "entry-${index}": ${index}${index === file.additions - 2 ? '' : ','}`
                          }))
                        ]
                      ]
                    : file.hunks
              }
            : file
        )
      }))
    })
    this.save(id, update(current, 'loading'))
    this.context.clock.schedule(500, () => {
      if (!this.live || (this.scopeGeneration.get(id) ?? 0) !== generation) return
      const latest = this.state.sessions[id]
      if (latest && latest.selectedScope === scope) this.save(id, update(latest, 'ready'))
    })
    return true
  }
  retry(id: string) {
    const current = this.ensure(id)
    if (!current || current.git !== 'available') return false
    const selected = current.turns.filter(
      (turn) => turn.status === 'failed' && (current.selectedScope === 'all' || current.selectedScope === turn.turnId)
    )
    if (!selected.length) return false
    const ids = new Set(selected.map((turn) => turn.turnId))
    this.save(id, {
      ...current,
      turns: current.turns.map((turn) => (ids.has(turn.turnId) ? { ...turn, status: 'capturing' } : turn))
    })
    this.context.clock.schedule(500, () => {
      if (!this.live) return
      const latest = this.state.sessions[id]
      if (!latest || latest.git !== 'available') return
      this.save(id, {
        ...latest,
        turns: latest.turns.map((turn) =>
          ids.has(turn.turnId) && turn.status === 'capturing'
            ? {
                ...turn,
                status: 'ready',
                files: this.files(id, turn.position, this.profile(id) === 'failure' ? 'ready' : this.profile(id))
              }
            : turn
        )
      })
    })
    return true
  }
  initializeGit(id: string) {
    const current = this.ensure(id)
    if (!current || current.git !== 'unavailable') return false
    this.save(id, { ...current, git: 'initializing' })
    this.context.clock.schedule(500, () => {
      if (!this.live) return
      const latest = this.state.sessions[id]
      const session = this.context.sessions.get(id)
      if (!latest || !session || latest.git !== 'initializing') return
      this.profiles.set(id, 'ready')
      this.save(id, { ...latest, git: 'available', baselinePosition: session.turns.length })
    })
    return true
  }
  pruneTurns(id: string, removed: Set<string>) {
    const current = this.state.sessions[id]
    if (!current) return
    this.fence(id)
    const turns = current.turns
      .filter((turn) => !removed.has(turn.turnId))
      .map((turn) => ({
        ...turn,
        files: turn.files.map((file) =>
          file.availability === 'loading' ? { ...file, availability: 'large' as const } : file
        )
      }))
    this.save(id, {
      ...current,
      selectedScope: removed.has(current.selectedScope) ? 'all' : current.selectedScope,
      turns
    })
  }
  close() {
    this.live = false
    this.listeners.clear()
    this.scopeGeneration.clear()
  }
}
