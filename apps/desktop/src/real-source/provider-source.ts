import type { ProviderInstance, ProviderSource, ProviderState } from '../app-source/provider-source'
import type { Command, CommandReceipt, ModelSelection, Snapshot } from '../generated/contracts'

type Submit = (command: Command) => Promise<CommandReceipt>

/** Registered instances and the selected draft come only from engine snapshots. */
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
    const setup = snapshot.setup
    const selectedId = setup?.providerInstance ?? 'default'
    const instances = snapshot.providerChecks.flatMap((check): ProviderInstance[] => {
      if (check.provider !== 'Codex' && check.provider !== 'Claude') return []
      const selectedSetup = check.providerInstance === selectedId ? setup : undefined
      const availability = check.availability
      const untestedVersion = availability
        ? availability.tested
          ? null
          : availability.version
        : (selectedSetup?.untestedVersion ?? null)
      const version = availability?.version ?? untestedVersion ?? check.lastSuccessfulCatalog?.version ?? null
      return [
        {
          id: check.providerInstance,
          provider: check.provider,
          name: 'Default',
          command: availability?.executable ?? check.provider.toLowerCase(),
          configDirectory: '',
          status: check.checking
            ? 'checking'
            : untestedVersion
              ? 'untested'
              : check.error
                ? 'failed'
                : availability
                  ? 'ready'
                  : 'unchecked',
          version,
          models: availability?.models ?? check.lastSuccessfulCatalog?.models ?? [],
          catalogStale: !availability && !!check.lastSuccessfulCatalog,
          reason: check.error ?? (untestedVersion ? 'This provider version has not been tested.' : null),
          acknowledgedVersion:
            version && (check.acknowledgedVersions?.includes(version) || selectedSetup?.acknowledgedVersion === version)
              ? version
              : null,
          capabilities: {
            questions: check.capabilities.questions,
            steer: check.capabilities.steering,
            plan: check.workModeCatalog?.supportsPlan ?? false
          }
        }
      ]
    })
    this.state = { selectedId, instances }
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
    if (this.closed || !this.state.instances.some((entry) => entry.id === instanceId))
      return this.refused(commandId, 'Provider instance is unavailable.')
    return this.submit({ kind: 'selectProvider', commandId, providerInstance: instanceId })
  }
  async recheck(instanceId: string, commandId: string) {
    if (this.closed || !this.state.instances.some((entry) => entry.id === instanceId))
      return this.refused(commandId, 'Provider instance is unavailable.')
    return this.submit({ kind: 'recheckProvider', commandId, providerInstance: instanceId })
  }
  async acknowledge(instanceId: string, version: string, commandId: string) {
    if (this.closed || !this.state.instances.some((entry) => entry.id === instanceId))
      return this.refused(commandId, 'Provider instance is unavailable.')
    return this.submit({ kind: 'acknowledgeVersion', commandId, providerInstance: instanceId, version })
  }
  close() {
    this.closed = true
    this.listeners.clear()
  }
}
