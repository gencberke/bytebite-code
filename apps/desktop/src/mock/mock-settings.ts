import type {
  SettingsPatch,
  SettingsSource,
  SettingsState,
  SettingsValues,
  TitleModelSelection
} from '../app-source/settings-source'
import type { MockClock } from './mock-clock'

export type SettingsProfile = 'ready' | 'save-failure'
type Context = {
  clock: MockClock
  validateTitle?(selection: TitleModelSelection): string | undefined
  onCommitted?(values: SettingsValues): void
}

const defaults: SettingsValues = {
  autoContinue: false,
  keepRunning: false,
  detail: { reasoning: 'folded', toolCalls: 'folded', commandOutput: 'folded' },
  titleModel: { providerInstance: 'default', model: 'gpt-6-luna', effort: 'medium' },
  editor: 'system'
}

function sameTitle(a: TitleModelSelection, b: TitleModelSelection) {
  return a.providerInstance === b.providerInstance && a.model === b.model && a.effort === b.effort
}
function sameValues(a: SettingsValues, b: SettingsValues) {
  return (
    a.autoContinue === b.autoContinue &&
    a.keepRunning === b.keepRunning &&
    a.detail.reasoning === b.detail.reasoning &&
    a.detail.toolCalls === b.detail.toolCalls &&
    a.detail.commandOutput === b.detail.commandOutput &&
    sameTitle(a.titleModel, b.titleModel) &&
    a.editor === b.editor
  )
}

/** In-memory autosave simulation; committed settings live only for this mock world. */
export class MockSettings implements SettingsSource {
  private state: SettingsState = {
    draft: structuredClone(defaults),
    committed: structuredClone(defaults),
    status: 'saved',
    error: null
  }
  private listeners = new Set<() => void>()
  private generation = 0
  private profile: SettingsProfile = 'ready'
  private closed = false
  private context: Context

  constructor(context: Context) {
    this.context = context
  }
  read = () => this.state
  subscribe = (listener: () => void) => {
    if (!this.closed) this.listeners.add(listener)
    return () => {
      this.listeners.delete(listener)
    }
  }
  private notify() {
    for (const listener of this.listeners) listener()
  }
  private titleError(draft: SettingsValues) {
    return sameTitle(draft.titleModel, this.state.committed.titleModel)
      ? undefined
      : this.context.validateTitle?.({ ...draft.titleModel })
  }
  private save() {
    const error = this.titleError(this.state.draft)
    if (error) {
      this.generation++
      this.state = { ...this.state, status: 'error', error }
      this.notify()
      return
    }
    const generation = ++this.generation
    this.state = { ...this.state, status: 'saving', error: null }
    this.notify()
    this.context.clock.schedule(300, () => {
      if (this.closed || this.generation !== generation) return
      const error = this.titleError(this.state.draft)
      if (error || this.profile === 'save-failure') {
        this.state = { ...this.state, status: 'error', error: error ?? 'Could not save settings. Try again.' }
        this.notify()
        return
      }
      const committed = structuredClone(this.state.draft)
      this.state = { draft: structuredClone(committed), committed, status: 'saved', error: null }
      this.context.onCommitted?.(structuredClone(committed))
      this.notify()
    })
  }
  update(patch: SettingsPatch) {
    if (this.closed) return
    const draft: SettingsValues = {
      ...this.state.draft,
      ...patch,
      detail: { ...this.state.draft.detail, ...patch.detail },
      titleModel: { ...(patch.titleModel ?? this.state.draft.titleModel) }
    }
    if (sameValues(draft, this.state.draft)) return
    this.state = { ...this.state, draft }
    if (sameValues(draft, this.state.committed)) {
      this.generation++
      this.state = { ...this.state, status: 'saved', error: null }
      this.notify()
      return
    }
    this.save()
  }
  retry() {
    if (this.closed || this.state.status !== 'error') return
    this.save()
  }
  setProfile(profile: SettingsProfile) {
    if (!this.closed) this.profile = profile
  }
  profileFor() {
    return this.profile
  }
  restart() {
    if (this.closed) return
    this.generation++
    this.state = { ...this.state, draft: structuredClone(this.state.committed), status: 'saved', error: null }
    this.notify()
  }
  close() {
    this.closed = true
    this.generation++
    this.listeners.clear()
  }
}
