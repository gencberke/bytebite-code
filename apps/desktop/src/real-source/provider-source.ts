import type {
  ProfileRevision,
  ProviderDriver,
  ProviderInput,
  ProviderInstance,
  ProviderSource,
  ProviderState,
  ProviderStatus
} from '../app-source/provider-source'
import type {
  Command,
  CommandCatalog,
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

/** Named accounts exist for Codex and Claude; Antigravity and OpenCode run as their one installed CLI. */
type ProfileInput = ProviderInput & { provider: 'Codex' | 'Claude' }
const hasProfiles = (input: ProviderInput): input is ProfileInput =>
  input.provider === 'Codex' || input.provider === 'Claude'
const noProfiles = (provider: ProviderDriver) => `${provider} accounts cannot be added yet.`

/** Each provider's command before a check has found its executable. */
const fallbackCommand: Record<ProviderDriver, string> = {
  Codex: 'codex',
  Claude: 'claude',
  Antigravity: 'agy',
  OpenCode: 'opencode'
}
const providerOrder: ProviderDriver[] = ['Codex', 'Claude', 'Antigravity', 'OpenCode']
const preference = (entry: ProviderInstance) =>
  entry.profile ? providerOrder.length : providerOrder.indexOf(entry.provider)

// An older but usable CLI is the last choice once all checks have settled.
function initialProvider(instances: ProviderInstance[], allowUnavailable: boolean) {
  const ready = instances.find((entry) => entry.status === 'ready' && !entry.catalogStale)
  if (
    ready ||
    instances.some((entry) => entry.status === 'checking' || (entry.status === 'unchecked' && entry.canCheck))
  )
    return ready
  return (
    instances.find((entry) => entry.status === 'unsupported' && !entry.catalogStale) ??
    (allowUnavailable ? instances[0] : undefined)
  )
}

const isDriver = (provider: string | undefined): provider is ProviderDriver =>
  provider !== undefined && Object.keys(fallbackCommand).includes(provider)

function config(input: ProfileInput): ProviderProfileConfig {
  return {
    driver: input.provider === 'Codex' ? 'codex' : 'claude',
    displayName: input.name,
    configHome: input.configDirectory,
    executablePath: input.command.trim() ? input.command : null
  }
}

function checkFailure(failure: ProviderCheck['failure']): ProviderStatus {
  if (failure === 'signedOut') return 'signed-out'
  if (failure === 'missing') return 'missing'
  return 'failed'
}

function instance(id: string, check?: ProviderCheck, profile?: ProviderProfile): ProviderInstance | undefined {
  const provider = profile ? (profile.driver === 'codex' ? 'Codex' : 'Claude') : check?.provider
  if (!isDriver(provider)) return undefined
  const availability = check?.availability
  const compatibility = availability?.compatibility
  const lastCatalog = check?.lastSuccessfulCatalog
  const stale = !!lastCatalog && (!availability || !!check.checking || !!check.error)
  // A fresh check can confirm a terminal login after the browser attempt failed.
  // Older releases warn but remain usable. Only a broken release blocks work.
  const ready = !!availability && !check?.checking && !check?.error && compatibility?.status !== 'broken'
  return {
    id,
    profile: profile
      ? { id: profile.id, revision: profile.revision, executablePath: profile.executablePath }
      : undefined,
    provider,
    canCheck: check?.checkRequired ?? false,
    authenticationRejected: check?.failure === 'authenticationRejected',
    name: profile?.displayName ?? 'Default',
    command: availability?.executable ?? profile?.executablePath ?? fallbackCommand[provider],
    configDirectory: profile?.configHome ?? '',
    status: check?.checking
      ? 'checking'
      : compatibility?.status === 'broken'
        ? 'incompatible'
        : check?.error
          ? checkFailure(check.failure)
          : compatibility?.status === 'unsupported'
            ? 'unsupported'
            : availability
              ? 'ready'
              : 'unchecked',
    version: availability?.version ?? check?.lastSuccessfulCatalog?.version ?? null,
    models: (stale ? lastCatalog?.models : availability?.models) ?? [],
    catalogStale: stale,
    reason: check?.error ?? (compatibility && 'message' in compatibility ? compatibility.message : null),
    titleGeneration:
      ready &&
      check?.capabilities.titleGeneration === true &&
      !!check.catalogRevision &&
      availability.titleUnavailableReason == null,
    dashboardGeneration: check?.capabilities.dashboardGeneration,
    titleUnavailableReason: availability?.titleUnavailableReason,
    capabilities: {
      questions: check?.capabilities.questions ?? false,
      steer: check?.capabilities.steering ?? false,
      plan: check?.workModeCatalog?.supportsPlan ?? false
    },
    signIn: ready && !check?.signIn?.running ? undefined : (check?.signIn ?? undefined),
    install: check?.install ?? undefined,
    runtimeModes: check?.workModeCatalog
      ? {
          modes: check.workModeCatalog.runtimeModes.map(({ id, label, level }) => ({ id, label, level })),
          defaultId: check.workModeCatalog.defaultModes.runtimeMode
        }
      : undefined
  }
}

/** Window focus rechecks accounts that cannot start work at most this often (GEN-245). */
export const focusRecheckFloorMs = 10_000
/** A check that ended here may change once the user acts outside the app: signs in, installs, updates. */
const actionable = new Set<ProviderStatus>(['missing', 'signed-out', 'failed', 'incompatible'])

/** The engine's catalog read: like the branch list, a read and not a saved command. */
export type CommandCatalogReader = (request: {
  providerInstance: string
  workspace: string
  force: boolean
}) => Promise<void>

type Options = {
  /** Reads a slash menu catalog; without it the composer shows no slash menu. */
  readCatalog?: CommandCatalogReader
  /** Window focus; a headless source has no window to watch. */
  onFocus?: (listener: () => void) => () => void
  now?: () => number
  commandId?: () => string
}

/** Registered instances and the selected draft come only from engine snapshots. */
export class RealProviders implements ProviderSource {
  private state: ProviderState = { selectedId: 'default', instances: [] }
  private checks?: Snapshot['providerChecks']
  private profiles?: Snapshot['providerProfiles']
  private removed?: Snapshot['removedProviders']
  private listeners = new Set<() => void>()
  private catalogs: CommandCatalog[] = []
  private catalogListeners = new Set<() => void>()
  private closed = false
  private submit: Submit
  private readonly now: () => number
  private readonly commandId: () => string
  private readonly stopFocus?: () => void
  private focusRecheckAt?: number
  /**
   * The first-run draft's instance (the engine's primary) while the draft may still move off it:
   * cleared once the user picks a provider, the primary is usable, or the move is sent.
   */
  private fallbackFrom?: string | null
  /** The removed instance the draft is being moved off, so one removal sends one move. */
  private leaving?: string

  readonly readCommandCatalog?: (instanceId: string, workspace: string, force: boolean) => Promise<void>

  constructor(
    submit: Submit,
    { readCatalog, onFocus, now = Date.now, commandId = () => crypto.randomUUID() }: Options = {}
  ) {
    this.submit = submit
    this.now = now
    this.commandId = commandId
    if (readCatalog)
      this.readCommandCatalog = async (providerInstance, workspace, force) => {
        if (this.closed) throw new Error('Provider connection is closed.')
        await readCatalog({ providerInstance, workspace, force })
      }
    this.stopFocus = onFocus?.(() => this.recheckOnFocus())
  }
  /**
   * Someone who signed in or installed from a terminal comes back to the window: check again the
   * accounts that could not start work, once per burst of focus and at most every ten seconds.
   */
  private recheckOnFocus() {
    if (this.closed) return
    const now = this.now()
    if (this.focusRecheckAt !== undefined && now - this.focusRecheckAt < focusRecheckFloorMs) return
    // A passive login check can still say signed in after a prompt was
    // rejected. Leave that evidence visible until an explicit check or login.
    const stale = this.state.instances.filter(
      (entry) =>
        entry.canCheck &&
        actionable.has(entry.status) &&
        !entry.signIn?.running &&
        !entry.install?.running &&
        !entry.authenticationRejected
    )
    if (!stale.length) return
    this.focusRecheckAt = now
    for (const entry of stale) void this.recheck(entry.id, this.commandId()).catch(() => undefined)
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
      snapshot.removedProviders === this.removed &&
      snapshot.providerUpdates === this.state.updates &&
      snapshot.usageLimits === this.state.usageLimits
    ) {
      this.adoptCommandCatalogs(snapshot.commandCatalogs)
      return
    }
    this.checks = snapshot.providerChecks
    this.profiles = snapshot.providerProfiles
    this.removed = snapshot.removedProviders
    const profiles = new Map(this.profiles.map((profile) => [profile.providerInstance, profile]))
    const checks = new Map(this.checks.map((check) => [check.providerInstance, check]))
    // Match the engine snapshot order regardless of the order in which checks arrive.
    const ids = [...new Set([...checks.keys(), ...profiles.keys()])].sort()
    const instances = ids.flatMap((id) => {
      const row = instance(id, checks.get(id), profiles.get(id))
      return row ? [row] : []
    })
    this.state = {
      selectedId,
      instances,
      removed: (this.removed ?? []).flatMap(({ providerInstance, provider }) =>
        isDriver(provider) ? [{ id: providerInstance, provider }] : []
      ),
      updates: snapshot.providerUpdates,
      usageLimits: snapshot.usageLimits
    }
    this.adoptCommandCatalogs(snapshot.commandCatalogs)
    this.publish()
    if (snapshot.draft && !this.leaveRemovedInstance()) this.fallBackFromUnusablePrimary()
  }
  /**
   * A New session draft whose provider was removed has nothing to run on. Move it to the first ready
   * instance, or once every check has settled to the first one left, whose own state says what it
   * needs. Returns whether the draft's instance is gone.
   */
  private leaveRemovedInstance() {
    const { selectedId, instances } = this.state
    if (instances.some((entry) => entry.id === selectedId)) {
      this.leaving = undefined
      return false
    }
    const preferred = [...instances].sort((a, b) => preference(a) - preference(b))
    const next = initialProvider(preferred, true)
    if (!next || this.leaving === selectedId) return true
    this.leaving = selectedId
    void this.submit({ kind: 'selectProvider', commandId: this.commandId(), providerInstance: next.id }).catch(
      () => undefined
    )
    return true
  }
  /**
   * T3 Code's first-run choice (D-50, GEN-245): until the user picks a provider, a draft on the
   * primary instance moves to the first ready instance once the primary's own check has settled
   * unusable. A primary that is checking or was ready once keeps the draft. The engine's draft
   * stays the one truth; this sends the same SelectProvider a user's pick sends, once.
   */
  private fallBackFromUnusablePrimary() {
    if (this.fallbackFrom === undefined) this.fallbackFrom = this.state.selectedId
    const primary = this.fallbackFrom
    if (primary === null || this.state.selectedId !== primary) return
    const current = this.state.instances.find((entry) => entry.id === primary)
    if (!current || current.status === 'ready' || current.status === 'unsupported') {
      if (current) this.fallbackFrom = null
      return
    }
    // A folder the draft cannot use is fixed where it is chosen, not by another provider.
    if (
      !actionable.has(current.status) ||
      this.checks?.find((check) => check.providerInstance === primary)?.failure === 'invalidWorkspace'
    )
      return
    const ready = initialProvider(this.state.instances, false)
    if (!ready) return
    this.fallbackFrom = null
    void this.submit({ kind: 'selectProvider', commandId: this.commandId(), providerInstance: ready.id }).catch(
      () => undefined
    )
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
  async refreshUsageLimits(commandId: string, reason: 'open' | 'manual') {
    if (this.closed) return this.refused(commandId, 'Provider connection is closed.')
    if (reason === 'open') return this.submit({ kind: 'openUsageLimits', commandId })
    return this.submit({ kind: 'refreshUsageLimits', commandId, providerInstance: null })
  }
  async watchUsageLimits(watching: boolean, commandId: string) {
    if (this.closed) return this.refused(commandId, 'Provider connection is closed.')
    return this.submit({ kind: 'watchUsageLimits', commandId, watching })
  }
  /** A sequenced catalog update: one instance and folder's commands and Skills changed or went away. */
  updateCommandCatalog(providerInstance: string, workspace: string, catalog: CommandCatalog | null) {
    if (this.closed) return
    const others = this.catalogs.filter(
      (entry) => entry.providerInstance !== providerInstance || entry.workspace !== workspace
    )
    this.catalogs = catalog ? [...others, catalog] : others
    this.publishCommandCatalogs()
  }
  readCommandCatalogs = () => this.catalogs
  subscribeCommandCatalogs = (listener: () => void) => {
    this.catalogListeners.add(listener)
    return () => {
      this.catalogListeners.delete(listener)
    }
  }
  /**
   * A snapshot's catalogs. The connection rebuilds its array for each catalog event, which
   * `updateCommandCatalog` has already applied: the same catalogs publish nothing.
   */
  private adoptCommandCatalogs(catalogs: CommandCatalog[] | undefined) {
    const next = catalogs ?? []
    if (next === this.catalogs) return
    const same = next.length === this.catalogs.length && next.every((catalog) => this.catalogs.includes(catalog))
    this.catalogs = next
    if (!same) this.publishCommandCatalogs()
  }
  private publishCommandCatalogs() {
    for (const listener of this.catalogListeners) listener()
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
    // The user's own pick is never overridden by the first-run fallback.
    this.fallbackFrom = null
    return this.submit({ kind: 'selectProvider', commandId, providerInstance: instanceId })
  }
  async create(input: ProviderInput, commandId: string) {
    if (this.closed) return this.refused(commandId, 'Provider connection is closed.')
    if (!hasProfiles(input)) return this.refused(commandId, noProfiles(input.provider))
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
    if (!hasProfiles(input)) return this.refused(commandId, noProfiles(input.provider))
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
    if (this.closed || !current) return this.refused(commandId, 'This provider is already gone.')
    if (!current.profile && !target)
      return this.submit({ kind: 'removeProvider', commandId, providerInstance: instanceId })
    if (!target || current.profile?.id !== target.id)
      return this.refused(commandId, 'This account changed. Close this window and try again.')
    return this.submit({
      kind: 'removeProviderProfile',
      commandId,
      profileId: target.id,
      expectedRevision: target.revision
    })
  }
  async restore(instanceId: string, commandId: string) {
    if (this.closed) return this.refused(commandId, 'Provider connection is closed.')
    return this.submit({ kind: 'restoreProvider', commandId, providerInstance: instanceId })
  }
  async recheck(instanceId: string, commandId: string) {
    const instance = this.state.instances.find((entry) => entry.id === instanceId)
    if (this.closed || !instance) return this.refused(commandId, 'Provider instance is unavailable.')
    if (!instance.canCheck) return this.refused(commandId, 'This provider does not expose a passive check.')
    return this.submit({ kind: 'recheckProvider', commandId, providerInstance: instanceId })
  }
  async install(instanceId: string, commandId: string) {
    if (this.closed || !this.state.instances.some((entry) => entry.id === instanceId))
      return this.refused(commandId, 'Provider instance is unavailable.')
    return this.submit({ kind: 'installProvider', commandId, providerInstance: instanceId })
  }
  async cancelInstall(instanceId: string, commandId: string) {
    if (this.closed) return this.refused(commandId, 'Provider connection is closed.')
    return this.submit({ kind: 'cancelProviderInstall', commandId, providerInstance: instanceId })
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
    this.stopFocus?.()
    this.listeners.clear()
    this.catalogListeners.clear()
  }
}
