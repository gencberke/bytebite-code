import type {
  ProviderCapabilities,
  ProviderDriver,
  ProviderInput,
  ProviderInstance,
  ProviderSource,
  ProviderState
} from '../app-source/provider-source'
import type { CommandReceipt, ModelInfo, ModelSelection, Session } from '../generated/contracts'
import type { MockClock } from './mock-clock'

export type ProviderProfile = 'ready' | 'missing' | 'signed-out' | 'incompatible' | 'untested' | 'failed-refresh'
type Context = { clock: MockClock; id(): string; sessions: Map<string, Session>; changed(): void }
type Catalog = { version: string; models: ModelInfo[] }

function capabilities(provider: ProviderDriver): ProviderCapabilities {
  return { steer: provider === 'Codex', questions: true, plan: true }
}

function catalog(provider: ProviderDriver, untested = false): Catalog {
  return {
    version: untested ? (provider === 'Codex' ? '0.999.0' : '99.0.0') : provider === 'Codex' ? '0.167.0' : '2.1.311',
    models: [
      {
        id: provider === 'Codex' ? 'gpt-6-luna' : 'claude-haiku-5-5',
        label: provider === 'Codex' ? 'GPT-6 Luna' : 'Claude Haiku 5.5',
        efforts: ['low', 'medium', 'high'],
        defaultEffort: 'medium',
        isDefault: true
      }
    ]
  }
}

function seeded(id: string, provider: ProviderDriver): ProviderInstance {
  return {
    id,
    provider,
    name: 'Default',
    command: provider === 'Codex' ? 'codex' : 'claude',
    configDirectory: '',
    status: 'ready',
    ...catalog(provider),
    catalogStale: false,
    reason: null,
    acknowledgedVersion: null,
    capabilities: capabilities(provider)
  }
}

/** Simulated provider checks and catalogs; no host processes, credentials, or filesystem access. */
export class MockProviders implements ProviderSource {
  private state: ProviderState = {
    selectedId: 'default',
    instances: [seeded('default', 'Codex'), seeded('claude-default', 'Claude')]
  }
  private listeners = new Set<() => void>()
  private receipts = new Map<string, CommandReceipt>()
  private profiles = new Map<string, ProviderProfile>()
  private generations = new Map<string, number>()
  private usedIds = new Set(['default', 'claude-default'])
  private catalogs = new Map<string, Catalog>([
    ['default', catalog('Codex')],
    ['claude-default', catalog('Claude')]
  ])
  private context: Context
  private live = true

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
  private notify() {
    this.context.changed()
    for (const listener of this.listeners) listener()
  }
  private find(id: string) {
    return this.state.instances.find((instance) => instance.id === id)
  }
  private replace(instance: ProviderInstance) {
    this.state = {
      ...this.state,
      instances: this.state.instances.map((current) => (current.id === instance.id ? instance : current))
    }
  }
  private fence(id: string) {
    const generation = (this.generations.get(id) ?? 0) + 1
    this.generations.set(id, generation)
    return generation
  }
  private receipt(commandId: string, error?: string) {
    const receipt: CommandReceipt = {
      commandId,
      sessionId: null,
      turnId: null,
      projectId: null,
      accepted: !error,
      error: error ?? null
    }
    this.receipts.set(commandId, receipt)
    return receipt
  }
  private inputError(input: ProviderInput) {
    if (input.provider !== 'Codex' && input.provider !== 'Claude') return 'Choose a supported provider.'
    if (typeof input.name !== 'string' || !input.name.trim()) return 'Enter an instance name.'
    if (typeof input.command !== 'string' || !input.command.trim()) return 'Enter a provider command.'
    if (typeof input.configDirectory !== 'string') return 'Enter a configuration directory or leave it empty.'
    return undefined
  }
  private check(id: string) {
    const instance = this.find(id)
    if (!this.live || !instance) return
    const generation = this.fence(id)
    const profile = this.profiles.get(id) ?? 'ready'
    this.replace({ ...instance, status: 'checking', reason: null })
    this.notify()
    this.context.clock.schedule(500, () => {
      if (!this.live || this.generations.get(id) !== generation) return
      const current = this.find(id)
      if (!current) return
      let result: ProviderInstance
      if (profile === 'ready' || profile === 'untested') {
        const found = catalog(current.provider, profile === 'untested')
        this.catalogs.set(id, found)
        result = {
          ...current,
          ...found,
          status: profile,
          catalogStale: false,
          reason: profile === 'untested' ? 'This provider version has not been tested.' : null
        }
      } else {
        const cached = profile === 'failed-refresh' ? this.catalogs.get(id) : undefined
        const reason = {
          missing: 'Provider command was not found. Install it and retry the check.',
          'signed-out': 'Provider is signed out. Sign in with the provider, then retry the check.',
          incompatible: 'Provider version is incompatible. Update it and retry the check.',
          'failed-refresh': 'Provider check failed. Retry the check before starting work.'
        }[profile]
        result = {
          ...current,
          status: profile === 'failed-refresh' ? 'failed' : profile,
          version: cached?.version ?? null,
          models: cached?.models ?? [],
          catalogStale: !!cached,
          reason
        }
      }
      this.replace(result)
      this.notify()
    })
  }
  checkAll() {
    for (const instance of this.state.instances) this.check(instance.id)
  }
  restartChecks() {
    if (!this.live) return
    this.state = {
      ...this.state,
      instances: this.state.instances.map((instance) => ({ ...instance, acknowledgedVersion: null }))
    }
    this.checkAll()
  }
  setProfile(instanceId: string, profile: ProviderProfile) {
    if (!this.live || !this.find(instanceId)) return
    this.profiles.set(instanceId, profile)
    this.check(instanceId)
  }
  profileFor(instanceId: string): ProviderProfile {
    return this.profiles.get(instanceId) ?? 'ready'
  }
  unavailableReason(instanceId: string) {
    const instance = this.find(instanceId)
    if (!instance) return 'Provider instance was removed; saved history remains available.'
    if (instance.status === 'checking') return 'Checking provider availability.'
    if (instance.status === 'untested' && instance.acknowledgedVersion !== instance.version)
      return 'Acknowledge the untested provider version before starting work.'
    if (instance.status !== 'ready' && instance.status !== 'untested')
      return instance.reason ?? 'Provider is unavailable.'
    return undefined
  }
  defaultSelection(instanceId: string): ModelSelection | undefined {
    const instance = this.find(instanceId)
    if (!instance || instance.catalogStale) return undefined
    const model = instance.models.find((entry) => entry.isDefault) ?? instance.models[0]
    return model ? { provider: instance.provider, model: model.id, effort: model.defaultEffort } : undefined
  }
  selectionReason(instanceId: string, selection: ModelSelection) {
    const unavailable = this.unavailableReason(instanceId)
    if (unavailable) return unavailable
    const instance = this.find(instanceId)!
    const model = instance.models.find((entry) => entry.id === selection.model)
    if (selection.provider !== instance.provider || !model) return 'Model is unavailable for this provider instance.'
    if (selection.effort !== null && !model.efforts.includes(selection.effort)) return 'Model effort is unavailable.'
    return undefined
  }
  async select(instanceId: string, commandId: string) {
    const prior = this.receipts.get(commandId)
    if (prior) return prior
    const error = !this.live
      ? 'Provider source is closed.'
      : !this.find(instanceId)
        ? 'Provider instance not found.'
        : undefined
    const receipt = this.receipt(commandId, error)
    if (!error) {
      this.state = { ...this.state, selectedId: instanceId }
      this.notify()
    }
    return receipt
  }
  async create(input: ProviderInput, commandId: string) {
    const prior = this.receipts.get(commandId)
    if (prior) return prior
    const error = !this.live ? 'Provider source is closed.' : this.inputError(input)
    if (error) return this.receipt(commandId, error)
    const id = this.context.id()
    if (this.usedIds.has(id)) return this.receipt(commandId, 'Provider instance ID is already in use.')
    this.usedIds.add(id)
    const instance: ProviderInstance = {
      ...input,
      id,
      status: 'checking',
      version: null,
      models: [],
      catalogStale: false,
      reason: null,
      acknowledgedVersion: null,
      capabilities: capabilities(input.provider)
    }
    this.state = { ...this.state, instances: [...this.state.instances, instance] }
    const receipt = this.receipt(commandId)
    this.check(id)
    return receipt
  }
  async edit(instanceId: string, patch: Partial<ProviderInput>, commandId: string) {
    const prior = this.receipts.get(commandId)
    if (prior) return prior
    const current = this.find(instanceId)
    if (!this.live || !current)
      return this.receipt(commandId, this.live ? 'Provider instance not found.' : 'Provider source is closed.')
    const input: ProviderInput = {
      provider: patch.provider ?? current.provider,
      name: patch.name ?? current.name,
      command: patch.command ?? current.command,
      configDirectory: patch.configDirectory ?? current.configDirectory
    }
    const identityChanged =
      input.provider !== current.provider ||
      input.command !== current.command ||
      input.configDirectory !== current.configDirectory
    const error =
      this.inputError(input) ??
      (identityChanged && [...this.context.sessions.values()].some((session) => session.providerInstance === instanceId)
        ? 'Sessions use this provider instance. Create a new instance to change its provider, command, or configuration.'
        : undefined)
    const receipt = this.receipt(commandId, error)
    if (error) return receipt
    this.fence(instanceId)
    if (identityChanged) this.catalogs.delete(instanceId)
    this.replace({
      ...current,
      ...input,
      ...(identityChanged ? { version: null, models: [], catalogStale: false, acknowledgedVersion: null } : {}),
      capabilities: capabilities(input.provider)
    })
    if (identityChanged || current.status === 'checking') this.check(instanceId)
    else this.notify()
    return receipt
  }
  async remove(instanceId: string, commandId: string) {
    const prior = this.receipts.get(commandId)
    if (prior) return prior
    const error = !this.live
      ? 'Provider source is closed.'
      : !this.find(instanceId)
        ? 'Provider instance not found.'
        : undefined
    const receipt = this.receipt(commandId, error)
    if (!error) {
      this.fence(instanceId)
      this.catalogs.delete(instanceId)
      this.profiles.delete(instanceId)
      this.state = { ...this.state, instances: this.state.instances.filter((instance) => instance.id !== instanceId) }
      this.notify()
    }
    return receipt
  }
  async recheck(instanceId: string, commandId: string) {
    const prior = this.receipts.get(commandId)
    if (prior) return prior
    const error = !this.live
      ? 'Provider source is closed.'
      : !this.find(instanceId)
        ? 'Provider instance not found.'
        : undefined
    const receipt = this.receipt(commandId, error)
    if (!error) this.check(instanceId)
    return receipt
  }
  async acknowledge(instanceId: string, version: string, commandId: string) {
    const prior = this.receipts.get(commandId)
    if (prior) return prior
    const instance = this.find(instanceId)
    const error = !this.live
      ? 'Provider source is closed.'
      : !instance
        ? 'Provider instance not found.'
        : instance.status !== 'untested' || instance.version !== version
          ? 'The untested provider version changed; check it again.'
          : undefined
    const receipt = this.receipt(commandId, error)
    if (!error && instance) {
      this.replace({ ...instance, acknowledgedVersion: version })
      this.notify()
    }
    return receipt
  }
  close() {
    this.live = false
    this.listeners.clear()
  }
}
