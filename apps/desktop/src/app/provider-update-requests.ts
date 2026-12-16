import type { ProviderState } from '@/app-source/provider-source'
import type { Command, ProviderUpdate } from '@/generated/contracts'

type Dispatch = (command: Command) => Promise<boolean>

/** The key of an Update all request: it covers every provider kind. */
const everyProvider = '*'
const releaseCheck = 'refresh'

/**
 * The provider update and dismiss requests the user started, from click until the engine's
 * receipt (GEN-146). While one is pending its buttons are disabled and a repeated click sends
 * nothing, from the status bar and from Settings alike, like T3 Code's ref guard
 * (`ProviderSettingsPanel.tsx` `updatingInstanceIdsRef`, `ProviderUpdatesAction.tsx` `pending`).
 * One update covers every instance of a provider kind, so requests are keyed by kind, and
 * trying again sends one request per kind, not one per instance.
 */
export class ProviderUpdateRequests {
  private pending: ReadonlySet<string> = new Set()
  private readonly listeners = new Set<() => void>()
  private readonly dispatch: Dispatch
  private readonly commandId: () => string
  private readonly providers: () => ProviderState | undefined

  constructor(dispatch: Dispatch, commandId: () => string, providers: () => ProviderState | undefined) {
    this.dispatch = dispatch
    this.commandId = commandId
    this.providers = providers
  }

  read = () => this.pending
  subscribe = (listener: () => void) => {
    this.listeners.add(listener)
    return () => void this.listeners.delete(listener)
  }

  /** Whether an update covering this instance's provider waits for its receipt; without an instance, any update. */
  updatePending = (providerInstance?: string) => {
    if (providerInstance === undefined)
      return [...this.pending].some((key) => key !== releaseCheck && !key.startsWith('dismiss:'))
    return this.pending.has(everyProvider) || this.pending.has(this.kind(providerInstance))
  }

  dismissPending = () => [...this.pending].some((key) => key.startsWith('dismiss:'))

  refreshPending = () => this.pending.has(releaseCheck) || this.providers()?.updates?.checkState === 'checking'

  /** Check release channels once, even with automatic checks off. Admission may precede the result. */
  refresh = async () => {
    if (this.refreshPending() || this.updatePending() || this.entries().some((entry) => entry.state === 'updating'))
      return false
    return this.hold([releaseCheck], () =>
      this.dispatch({ kind: 'refreshProviderUpdates', commandId: this.commandId() })
    )
  }

  /** Updates one instance's provider, or every runnable one without an instance. */
  update = async (providerInstance: string | null) => {
    if ((providerInstance === null && this.refreshPending()) || this.updatePending(providerInstance ?? undefined))
      return false
    return this.hold([providerInstance === null ? everyProvider : this.kind(providerInstance)], () =>
      this.dispatch({ kind: 'updateProviders', commandId: this.commandId(), providerInstance })
    )
  }

  /** Tries the failed and still-outdated updates again whose installer ByteBite Code runs: one request per provider kind. */
  retry = async () => {
    const byKind = new Map<string, ProviderUpdate>()
    for (const entry of this.entries())
      if ((entry.state === 'failed' || entry.state === 'outdated') && !entry.manualCommand) {
        const kind = this.kind(entry.providerInstance)
        if (!byKind.has(kind)) byKind.set(kind, entry)
      }
    const kinds = [...byKind.keys()].filter((kind) => !this.pending.has(everyProvider) && !this.pending.has(kind))
    return this.hold(kinds, async () => {
      for (const kind of kinds) {
        const entry = byKind.get(kind)!
        const accepted = await this.dispatch({
          kind: 'updateProviders',
          commandId: this.commandId(),
          providerInstance: entry.providerInstance
        })
        if (!accepted) return false
      }
      return true
    })
  }

  /** Puts away the results in these states; an available release stays offered. */
  dismiss = (states: ReadonlyArray<ProviderUpdate['state']>) => {
    const entries = this.entries().filter(
      (entry) => states.includes(entry.state) && !this.pending.has(`dismiss:${entry.providerInstance}`)
    )
    return this.hold(
      entries.map((entry) => `dismiss:${entry.providerInstance}`),
      async () => {
        for (const entry of entries) {
          const accepted = await this.dispatch({
            kind: 'dismissProviderUpdate',
            commandId: this.commandId(),
            providerInstance: entry.providerInstance
          })
          if (!accepted) return false
        }
        return true
      }
    )
  }

  private entries() {
    return this.providers()?.updates?.entries ?? []
  }

  private kind(providerInstance: string) {
    return (
      this.providers()?.instances.find((instance) => instance.id === providerInstance)?.provider ?? providerInstance
    )
  }

  /** Runs a request under its keys; a key already held means a request is pending, so nothing is sent. */
  private async hold(keys: string[], run: () => Promise<boolean>) {
    if (!keys.length || keys.some((key) => this.pending.has(key))) return false
    this.set(new Set([...this.pending, ...keys]))
    try {
      return await run()
    } finally {
      this.set(new Set([...this.pending].filter((key) => !keys.includes(key))))
    }
  }

  private set(pending: ReadonlySet<string>) {
    this.pending = pending
    for (const listener of this.listeners) listener()
  }
}
