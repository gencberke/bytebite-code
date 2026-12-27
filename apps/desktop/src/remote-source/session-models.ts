import type { WorkOptions } from '../app-source/work-control-source'
import type { CommandReceipt, ModelSelection, RemoteModelCatalog } from '../generated/contracts'
import type { Request } from './history-reader'
import type { RemotePeer } from './peer'

export type RemoteModelState = {
  catalog?: RemoteModelCatalog
  loading: boolean
  configuring: boolean
  /** The host accepted a change and the next Models read carries the refreshed revision. */
  stale: boolean
  error?: string
}

export type RemoteModelsOptions = {
  request: Request
  peer: () => RemotePeer
  /** False after the pane closes or its connection changes. */
  alive?: () => boolean
  /** The open Session view's revision, when the pane has one. */
  revision?: (sessionId: string) => string | undefined
}

export interface RemoteModels {
  read(sessionId: string): RemoteModelState
  subscribe(listener: () => void): () => void
  /** Read the host's current provider catalog; never starts a provider check. */
  load(sessionId: string): Promise<RemoteModelCatalog | undefined>
  /**
   * Select the model and effort for the Session's next Turn. Only the Session's
   * current provider catalog is accepted; provider bindings and work modes are
   * never changed. An accepted change refreshes the catalog and its revision.
   */
  configure(sessionId: string, patch: Partial<WorkOptions>, commandId: string): Promise<CommandReceipt>
  /** Drop the cached revision so the next configure reads Models again. */
  invalidate(sessionId?: string): void
  forget(sessionId: string): void
  close(): void
}

const EMPTY: RemoteModelState = { loading: false, configuring: false, stale: false }

function refused(sessionId: string, commandId: string, error: string): CommandReceipt {
  return { sessionId, commandId, accepted: false, projectId: null, turnId: null, error }
}

function accepted(sessionId: string, commandId: string): CommandReceipt {
  return { sessionId, commandId, accepted: true, projectId: null, turnId: null, error: null }
}

function validIntentId(id: string): boolean {
  return /^[A-Za-z0-9_-]{1,128}$/.test(id)
}

export function validCatalog(sessionId: string, value: RemoteModelCatalog): RemoteModelCatalog {
  const catalog = value as RemoteModelCatalog | null | undefined
  if (
    !catalog ||
    typeof catalog !== 'object' ||
    catalog.sessionId !== sessionId ||
    typeof catalog.provider !== 'string' ||
    typeof catalog.revision !== 'string' ||
    !catalog.revision ||
    catalog.revision.length > 256 ||
    typeof catalog.editable !== 'boolean' ||
    !catalog.selection ||
    typeof catalog.selection.provider !== 'string' ||
    typeof catalog.selection.model !== 'string' ||
    (catalog.selection.effort !== null && typeof catalog.selection.effort !== 'string') ||
    (catalog.supportsAttachments !== undefined && typeof catalog.supportsAttachments !== 'boolean') ||
    (catalog.permission !== undefined &&
      (!catalog.permission ||
        typeof catalog.permission.id !== 'string' ||
        typeof catalog.permission.label !== 'string' ||
        typeof catalog.permission.description !== 'string' ||
        typeof catalog.permission.warning !== 'boolean' ||
        !['read-only', 'approval-required', 'auto', 'full-access'].includes(catalog.permission.level))) ||
    !Array.isArray(catalog.models) ||
    !catalog.models.every(
      (model) =>
        model &&
        typeof model.id === 'string' &&
        typeof model.label === 'string' &&
        Array.isArray(model.efforts) &&
        model.efforts.every((effort) => typeof effort === 'string') &&
        (model.defaultEffort === undefined || typeof model.defaultEffort === 'string') &&
        typeof model.isDefault === 'boolean'
    )
  ) {
    throw new Error('Unexpected response from the host computer.')
  }
  return {
    ...catalog,
    reason: typeof catalog.reason === 'string' ? catalog.reason : undefined,
    truncated: catalog.truncated === true
  }
}

/**
 * Keep a selection inside the host's current provider catalog. A missing effort
 * stays null so the host's canonical ConfigureSessionModel applies its own
 * default or remembered effort; a model without efforts accepts only null.
 */
export function remoteModelSelection(
  catalog: Pick<RemoteModelCatalog, 'selection' | 'models'>,
  requested: ModelSelection
): { ok: true; selection: ModelSelection } | { ok: false; error: string } {
  const provider = catalog.selection.provider
  if (requested.provider !== provider) {
    return { ok: false, error: 'Models for another provider cannot be selected remotely.' }
  }
  const model = catalog.models.find((entry) => entry.id === requested.model)
  if (!model) return { ok: false, error: 'This model is not available on the host computer.' }
  const effort = requested.effort ?? null
  if (!model.efforts.length) {
    if (effort !== null) return { ok: false, error: 'This model has no reasoning effort.' }
    return { ok: true, selection: { provider, model: model.id, effort: null } }
  }
  if (effort !== null && !model.efforts.includes(effort)) {
    return { ok: false, error: 'This reasoning effort is not available for the selected model.' }
  }
  return { ok: true, selection: { provider, model: model.id, effort } }
}

export function createRemoteModels(options: RemoteModelsOptions): RemoteModels {
  let closed = false
  const states = new Map<string, RemoteModelState>()
  const tokens = new Map<string, number>()
  const listeners = new Set<() => void>()
  const alive = () => !closed && (options.alive?.() ?? true)

  function publish() {
    if (closed) return
    for (const listener of listeners) listener()
  }

  function read(sessionId: string): RemoteModelState {
    return states.get(sessionId) ?? EMPTY
  }

  function setState(sessionId: string, next: RemoteModelState, notify = true) {
    const previous = states.get(sessionId)
    if (
      previous &&
      previous.catalog === next.catalog &&
      previous.loading === next.loading &&
      previous.configuring === next.configuring &&
      previous.stale === next.stale &&
      previous.error === next.error
    )
      return
    states.set(sessionId, next)
    if (notify) publish()
  }

  async function loadInternal(sessionId: string): Promise<RemoteModelCatalog | undefined> {
    if (!alive()) return undefined
    const current = options.peer()
    if (!current.online) {
      setState(sessionId, { ...read(sessionId), loading: false, error: 'Wait for this computer to reconnect.' })
      return undefined
    }
    if (!current.scopes.includes('read')) {
      setState(sessionId, {
        ...read(sessionId),
        loading: false,
        error: 'This connection cannot read session models.'
      })
      return undefined
    }
    const token = (tokens.get(sessionId) ?? 0) + 1
    tokens.set(sessionId, token)
    setState(sessionId, { ...read(sessionId), loading: true, error: undefined })
    try {
      const reply = await options.request({ kind: 'models', sessionId }, 'models')
      if (!alive() || tokens.get(sessionId) !== token) return undefined
      const catalog = validCatalog(sessionId, reply.catalog)
      setState(sessionId, {
        ...read(sessionId),
        catalog,
        loading: false,
        stale: false,
        error: undefined
      })
      return catalog
    } catch (cause) {
      if (!alive() || tokens.get(sessionId) !== token) return undefined
      const error =
        cause instanceof Error && cause.message ? cause.message : 'Could not read models from the host computer.'
      setState(sessionId, { ...read(sessionId), loading: false, stale: true, error })
      return undefined
    }
  }

  async function configure(sessionId: string, patch: Partial<WorkOptions>, commandId: string): Promise<CommandReceipt> {
    // Work modes and runtime permission levels are never changed from Remote.
    if (patch.runtimeMode !== undefined || patch.interactionMode !== undefined)
      return refused(sessionId, commandId, 'Work modes can only be changed on the host computer.')
    if (!patch.selection) return refused(sessionId, commandId, 'Choose a model or reasoning effort.')
    if (!validIntentId(commandId)) return refused(sessionId, commandId, 'Choose a new command ID for this change.')
    if (read(sessionId).configuring) return refused(sessionId, commandId, 'Wait for the model change to finish.')
    if (!alive()) return refused(sessionId, commandId, 'Session source is closed.')
    const currentPeer = options.peer()
    if (!currentPeer.online) return refused(sessionId, commandId, 'Wait for this computer to reconnect.')
    if (!currentPeer.scopes.includes('operate'))
      return refused(sessionId, commandId, 'This connection does not have permission for this action.')
    if (!currentPeer.scopes.includes('read'))
      return refused(sessionId, commandId, 'This connection cannot read session models.')

    setState(sessionId, { ...read(sessionId), configuring: true, error: undefined })
    try {
      const state = read(sessionId)
      let catalog = state.catalog
      const knownRevision = options.revision?.(sessionId)
      if (!catalog || state.stale || (knownRevision !== undefined && catalog.revision !== knownRevision)) {
        catalog = await loadInternal(sessionId)
      }
      if (!catalog)
        return refused(sessionId, commandId, read(sessionId).error ?? 'Could not read models from the host computer.')
      if (!alive()) return refused(sessionId, commandId, 'Session source is closed.')
      if (!catalog.editable)
        return refused(sessionId, commandId, catalog.reason ?? 'Models cannot be changed for this session.')
      const normalized = remoteModelSelection(catalog, patch.selection)
      if (!normalized.ok) return refused(sessionId, commandId, normalized.error)
      if (!alive()) return refused(sessionId, commandId, 'Session source is closed.')

      const beforeRevision = catalog.revision
      let failure: string | undefined
      try {
        await options.request(
          {
            kind: 'setModel',
            sessionId,
            revision: beforeRevision,
            intentId: commandId,
            selection: normalized.selection
          },
          'accepted'
        )
      } catch (cause) {
        failure = cause instanceof Error && cause.message ? cause.message : 'The model change could not be confirmed.'
      }
      if (!failure) {
        // An accepted change moves the Session revision. Read Models again so
        // the caller has the refreshed revision and effective selection.
        setState(sessionId, { ...read(sessionId), stale: true, error: undefined })
        if (alive()) await loadInternal(sessionId)
        const latest = read(sessionId)
        if (alive() && (!latest.catalog || latest.catalog.revision === beforeRevision))
          setState(sessionId, { ...latest, stale: true })
        return accepted(sessionId, commandId)
      }
      // Never resend with a new ID automatically after a lost response. Read
      // Models to reconcile the selection and revision the host actually has.
      if (alive()) await loadInternal(sessionId)
      const hint = /State changed/i.test(failure) ? ' The session settings were refreshed; choose the model again.' : ''
      return refused(sessionId, commandId, failure + hint)
    } finally {
      if (!closed && states.has(sessionId)) setState(sessionId, { ...read(sessionId), configuring: false })
    }
  }

  const source: RemoteModels = {
    read,
    subscribe(listener) {
      if (closed) return () => {}
      listeners.add(listener)
      return () => listeners.delete(listener)
    },
    load(sessionId) {
      return loadInternal(sessionId)
    },
    configure,
    invalidate(sessionId) {
      if (closed) return
      if (sessionId !== undefined) {
        const state = states.get(sessionId)
        if (state && !state.stale) setState(sessionId, { ...state, stale: true })
        return
      }
      let changed = false
      for (const [id, state] of states) {
        if (state.stale) continue
        states.set(id, { ...state, stale: true })
        changed = true
      }
      if (changed) publish()
    },
    forget(sessionId) {
      tokens.set(sessionId, (tokens.get(sessionId) ?? 0) + 1)
      if (!states.delete(sessionId)) return
      publish()
    },
    close() {
      if (closed) return
      closed = true
      tokens.clear()
      states.clear()
      listeners.clear()
    }
  }
  return source
}
