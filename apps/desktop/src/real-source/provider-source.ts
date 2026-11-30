import type {
  ProfileRevision,
  ProviderInput,
  ProviderInstance,
  ProviderSource,
  ProviderState,
  ProviderStatus
} from '../app-source/provider-source'
import type {
  Command,
  CommandReceipt,
  ModelSelection,
  ProviderCheck,
  ProviderProfile,
  ProviderProfileConfig,
  ProviderUpdates,
  ProviderUsageLimits,
  Snapshot
} from '../generated/contracts'

type Submit = (command: Command) => Promise<CommandReceipt>

/** Named accounts exist for Codex and Claude; Antigravity runs as its one installed CLI. */
type ProfileInput = ProviderInput & { provider: 'Codex' | 'Claude' }
const hasProfiles = (input: ProviderInput): input is ProfileInput => input.provider !== 'Antigravity'
const noProfiles = 'Antigravity accounts cannot be added yet.'

function config(input: ProfileInput): ProviderProfileConfig {
  return {
    driver: input.provider === 'Codex' ? 'codex' : 'claude',
    displayName: input.name,
    configHome: input.configDirectory,
    executablePath: input.command.trim() ? input.command : null
  }
}

function checkFailure(reason: string): ProviderStatus {
  if (reason.startsWith('Codex is not signed in.') || reason.startsWith('Claude Code is not signed in;'))
    return 'signed-out'
  if (
    reason.startsWith('Codex is not available in PATH') ||
    reason.startsWith('Codex is not available. Install Codex') ||
    reason.startsWith('Claude Code is not available in PATH') ||
    reason.startsWith('Claude Code is not available at ') ||
    reason.startsWith('Antigravity is not available in PATH') ||
    reason.startsWith('Antigravity is not available at ')
  )
    return 'missing'
  return 'failed'
}

function instance(id: string, check?: ProviderCheck, profile?: ProviderProfile): ProviderInstance | undefined {
  const provider = profile ? (profile.driver === 'codex' ? 'Codex' : 'Claude') : check?.provider
  if (provider !== 'Codex' && provider !== 'Claude' && provider !== 'Antigravity') return undefined
  const availability = check?.availability
  const compatibility = availability?.compatibility
  const lastCatalog = check?.lastSuccessfulCatalog
  const stale = !!lastCatalog && (!availability || !!check.checking || !!check.error)
  return {
    id,
    profile: profile
      ? { id: profile.id, revision: profile.revision, executablePath: profile.executablePath }
      : undefined,
    provider,
    canCheck: check?.checkRequired ?? false,
    name: profile?.displayName ?? 'Default',
    command:
      availability?.executable ??
      profile?.executablePath ??
      (provider === 'Antigravity' ? 'agy' : provider.toLowerCase()),
    configDirectory: profile?.configHome ?? '',
    status: check?.checking
      ? 'checking'
      : compatibility?.status === 'broken'
        ? 'incompatible'
        : check?.error
          ? checkFailure(check.error)
          : compatibility?.status === 'unsupported'
            ? 'unsupported'
            : availability
              ? 'ready'
              : 'unchecked',
    version: availability?.version ?? check?.lastSuccessfulCatalog?.version ?? null,
    models: (stale ? lastCatalog?.models : availability?.models) ?? [],
    catalogStale: stale,
    reason: check?.error ?? (compatibility && 'message' in compatibility ? compatibility.message : null),
    titleUnavailableReason: availability?.titleUnavailableReason,
    capabilities: {
      questions: check?.capabilities.questions ?? false,
      steer: check?.capabilities.steering ?? false,
      plan: check?.workModeCatalog?.supportsPlan ?? false
    },
    signIn: check?.signIn ?? undefined,
    runtimeModes: check?.workModeCatalog
      ? {
          modes: check.workModeCatalog.runtimeModes.map(({ id, label }) => ({ id, label })),
          defaultId: check.workModeCatalog.defaultModes.runtimeMode
        }
      : undefined
  }
}

/** Registered instances and the selected draft come only from engine snapshots. */
export class RealProviders implements ProviderSource {
  readonly namedProfiles = true
  private state: ProviderState = { selectedId: 'default', instances: [] }
  private checks?: Snapshot['providerChecks']
  private profiles?: Snapshot['providerProfiles']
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
    const selectedId = snapshot.draft?.providerInstance ?? 'default'
    if (
      selectedId === this.state.selectedId &&
      snapshot.providerChecks === this.checks &&
      snapshot.providerProfiles === this.profiles &&
      snapshot.providerUpdates === this.state.updates &&
      snapshot.usageLimits === this.state.usageLimits
    )
      return
    this.checks = snapshot.providerChecks
    this.profiles = snapshot.providerProfiles
    const profiles = new Map(this.profiles.map((profile) => [profile.providerInstance, profile]))
    const checks = new Map(this.checks.map((check) => [check.providerInstance, check]))
    // Match the engine snapshot order regardless of the order in which checks arrive.
    const ids = [...new Set([...checks.keys(), ...profiles.keys()])].sort()
    const instances = ids.flatMap((id) => {
      const row = instance(id, checks.get(id), profiles.get(id))
      return row ? [row] : []
    })
    this.state = { selectedId, instances, updates: snapshot.providerUpdates, usageLimits: snapshot.usageLimits }
    this.publish()
  }
  updateMaintenance(updates: ProviderUpdates) {
    if (this.closed || updates === this.state.updates) return
    this.state = { ...this.state, updates }
    this.publish()
  }
  /** A sequenced usage-limits update: one account's limits changed or went away. */
  updateUsageLimits(providerInstance: string, limits: ProviderUsageLimits | null) {
    if (this.closed) return
    const others = (this.state.usageLimits ?? []).filter((entry) => entry.providerInstance !== providerInstance)
    this.state = { ...this.state, usageLimits: limits ? [...others, limits] : others }
    this.publish()
  }
  async refreshUsageLimits(commandId: string) {
    if (this.closed) return this.refused(commandId, 'Provider connection is closed.')
    return this.submit({ kind: 'refreshUsageLimits', commandId, providerInstance: null })
  }
  async watchUsageLimits(watching: boolean, commandId: string) {
    if (this.closed) return this.refused(commandId, 'Provider connection is closed.')
    return this.submit({ kind: 'watchUsageLimits', commandId, watching })
  }
  private publish() {
    for (const listener of this.listeners) listener()
  }
  unavailableReason(instanceId: string) {
    if (this.closed) return 'Provider connection is closed.'
    const instance = this.state.instances.find((entry) => entry.id === instanceId)
    if (!instance) return 'Provider instance is unavailable.'
    if (instance.status === 'checking') return 'Checking provider availability.'
    if (instance.status === 'unchecked') return 'Provider availability has not been checked.'
    if (!['ready', 'unsupported'].includes(instance.status) || instance.catalogStale)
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
  async create(input: ProviderInput, commandId: string) {
    if (this.closed) return this.refused(commandId, 'Provider connection is closed.')
    if (!hasProfiles(input)) return this.refused(commandId, noProfiles)
    return this.submit({ kind: 'addProviderProfile', commandId, config: config(input) })
  }
  async edit(instanceId: string, patch: Partial<ProviderInput>, commandId: string, target?: ProfileRevision) {
    const current = this.state.instances.find((entry) => entry.id === instanceId)
    if (this.closed || !current?.profile || !target || current.profile.id !== target.id)
      return this.refused(commandId, 'Provider profile changed or is unavailable. Reopen it and try again.')
    const input = {
      provider: patch.provider ?? current.provider,
      name: patch.name ?? current.name,
      command: patch.command ?? current.profile.executablePath ?? '',
      configDirectory: patch.configDirectory ?? current.configDirectory
    }
    if (!hasProfiles(input)) return this.refused(commandId, noProfiles)
    return this.submit({
      kind: 'editProviderProfile',
      commandId,
      profileId: target.id,
      expectedRevision: target.revision,
      config: config(input)
    })
  }
  async remove(instanceId: string, commandId: string, target?: ProfileRevision) {
    const current = this.state.instances.find((entry) => entry.id === instanceId)
    if (this.closed || !current?.profile || !target || current.profile.id !== target.id)
      return this.refused(commandId, 'Provider profile changed or is unavailable. Reopen it and try again.')
    return this.submit({
      kind: 'removeProviderProfile',
      commandId,
      profileId: target.id,
      expectedRevision: target.revision
    })
  }
  async recheck(instanceId: string, commandId: string) {
    const instance = this.state.instances.find((entry) => entry.id === instanceId)
    if (this.closed || !instance) return this.refused(commandId, 'Provider instance is unavailable.')
    if (!instance.canCheck) return this.refused(commandId, 'This provider does not expose a passive check.')
    return this.submit({ kind: 'recheckProvider', commandId, providerInstance: instanceId })
  }
  async signIn(instanceId: string, email: string | null, commandId: string) {
    if (this.closed || !this.state.instances.some((entry) => entry.id === instanceId))
      return this.refused(commandId, 'Provider instance is unavailable.')
    return this.submit({ kind: 'signInProvider', commandId, providerInstance: instanceId, email })
  }
  async cancelSignIn(instanceId: string, commandId: string) {
    if (this.closed) return this.refused(commandId, 'Provider connection is closed.')
    return this.submit({ kind: 'cancelProviderSignIn', commandId, providerInstance: instanceId })
  }
  close() {
    this.closed = true
    this.listeners.clear()
  }
}
