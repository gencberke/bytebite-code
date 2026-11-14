import type { ProviderInstance, ProviderSource, ProviderState } from '../app-source/provider-source'
import type { Command, CommandReceipt, ModelSelection, Snapshot } from '../generated/contracts'

type Submit = (command: Command) => Promise<CommandReceipt>

/** The default Codex instance only; all readiness comes from the engine connection. */
export class RealProviders implements ProviderSource {
  private state: ProviderState = { selectedId: 'default', instances: [] }
  private listeners = new Set<() => void>()
  private closed = false
  private submit: Submit

  constructor(submit: Submit) {
    this.submit = submit
  }
  read = () => this.state
  subscribe = (listener: () => void) => {
    this.listeners.add(listener)
    return () => {
      this.listeners.delete(listener)
    }
  }
  update(snapshot: Snapshot) {
    if (this.closed) return
    const check = snapshot.providerChecks.find(
      (entry) => entry.providerInstance === 'default' && entry.provider === 'Codex'
    )
    const setup = snapshot.setup
    const availability = check?.availability
    const untestedVersion = availability
      ? availability.tested
        ? null
        : availability.version
      : (setup?.untestedVersion ?? null)
    const version = availability?.version ?? untestedVersion ?? check?.lastSuccessfulCatalog?.version ?? null
    const stale = !availability && !!check?.lastSuccessfulCatalog
    const instance: ProviderInstance = {
      id: 'default',
      provider: 'Codex',
      name: 'Default',
      command: availability?.executable ?? 'codex',
      configDirectory: '',
      status: check?.checking
        ? 'checking'
        : untestedVersion
          ? 'untested'
          : check?.error
            ? 'failed'
            : availability
              ? 'ready'
              : 'unchecked',
      version,
      models: availability?.models ?? check?.lastSuccessfulCatalog?.models ?? [],
      catalogStale: stale,
      reason: check?.error ?? (untestedVersion ? 'This provider version has not been tested.' : null),
      acknowledgedVersion: setup?.acknowledgedVersion === version ? version : null,
      capabilities: {
        questions: check?.capabilities.questions ?? false,
        steer: check?.capabilities.steering ?? false,
        plan: false
      }
    }
    this.state = { selectedId: 'default', instances: [instance] }
    for (const listener of this.listeners) listener()
  }
  unavailableReason(instanceId: string) {
    if (this.closed) return 'Provider connection is closed.'
    const instance = this.state.instances.find((entry) => entry.id === instanceId)
    if (!instance) return 'Provider instance is unavailable.'
    if (instance.status === 'checking') return 'Checking provider availability.'
    if (instance.status === 'unchecked') return 'Provider availability has not been checked.'
    if (instance.status === 'untested' && instance.version !== instance.acknowledgedVersion)
      return 'Acknowledge the untested provider version before starting work.'
    if (instance.status === 'failed' || instance.catalogStale)
      return instance.reason ?? 'Check provider availability before starting work.'
    return undefined
  }
  defaultSelection(instanceId: string): ModelSelection | undefined {
    if (this.unavailableReason(instanceId)) return undefined
    const instance = this.state.instances.find((entry) => entry.id === instanceId)!
    const model = instance.models.find((entry) => entry.isDefault) ?? instance.models[0]
    return model ? { provider: instance.provider, model: model.id, effort: model.defaultEffort } : undefined
  }
  selectionReason(instanceId: string, selection: ModelSelection) {
    const unavailable = this.unavailableReason(instanceId)
    if (unavailable) return unavailable
    const instance = this.state.instances.find((entry) => entry.id === instanceId)!
    const model = instance.models.find((entry) => entry.id === selection.model)
    if (selection.provider !== instance.provider || !model) return 'Model is unavailable for this provider instance.'
    if (selection.effort !== null && !model.efforts.includes(selection.effort)) return 'Model effort is unavailable.'
    return undefined
  }
  private refused(commandId: string, error: string): CommandReceipt {
    return { commandId, accepted: false, sessionId: null, turnId: null, projectId: null, error }
  }
  async select(instanceId: string, commandId: string) {
    if (this.closed || instanceId !== 'default') return this.refused(commandId, 'Provider instance is unavailable.')
    // Selecting the sole installed adapter changes no engine state.
    return { commandId, accepted: true, sessionId: null, turnId: null, projectId: null, error: null }
  }
  async recheck(instanceId: string, commandId: string) {
    if (this.closed || instanceId !== 'default') return this.refused(commandId, 'Provider instance is unavailable.')
    return this.submit({ kind: 'recheckProvider', commandId, providerInstance: instanceId })
  }
  async acknowledge(instanceId: string, version: string, commandId: string) {
    if (this.closed || instanceId !== 'default') return this.refused(commandId, 'Provider instance is unavailable.')
    return this.submit({ kind: 'acknowledgeVersion', commandId, providerInstance: instanceId, version })
  }
  close() {
    this.closed = true
    this.listeners.clear()
  }
}
