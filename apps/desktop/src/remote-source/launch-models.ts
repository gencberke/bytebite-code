import type { DraftState, ModelSelection, RemoteHarness, RemoteModelCatalog } from '../generated/contracts'
import type { Reply, Request } from './history-reader'
import { canManageSessions, managementReason, type RemotePeer } from './peer.ts'
import { remoteModelSelection, validCatalog } from './session-models.ts'

/** A local choice for one new Session. It must never reconfigure its source. */
export type Launch = Reply<'sessionView'> & {
  catalog?: RemoteModelCatalog
  choice?: ModelSelection
  providers?: RemoteHarness[]
  harnessRevision?: string
}

export function selectHarness(launch: Launch, revision: string): Launch {
  const entry = launch.providers?.find((p) => p.catalog?.revision === revision)
  if (!entry?.catalog?.editable) return launch
  return {
    ...launch,
    catalog: entry.catalog,
    harnessRevision: entry.current ? undefined : revision,
    choice: entry.current ? undefined : entry.catalog.selection
  }
}

export async function readLaunch(
  request: Request,
  peer: RemotePeer,
  sessionId: string,
  previous?: Launch
): Promise<Launch> {
  const canChoose = canManageSessions(peer) && peer.features?.includes('launchProviders')
  const [view, options] = await Promise.all([
    request({ kind: 'sessionView', sessionId }, 'sessionView'),
    canChoose
      ? request({ kind: 'launchProviders', sessionId }, 'launchProviders').catch(() => undefined)
      : peer.features?.includes('catalog')
        ? request({ kind: 'models', sessionId }, 'models').catch(() => undefined)
        : undefined
  ])
  const source = options?.kind === 'models' ? validCatalog(sessionId, options.catalog) : undefined
  const providers =
    options?.kind === 'launchProviders' && options.revision === view.revision
      ? options.providers.map((p) => ({ ...p, catalog: p.catalog && validCatalog(sessionId, p.catalog) }))
      : undefined
  const harnessRevision = previous?.control.sessionId === sessionId ? previous.harnessRevision : undefined
  const alternate = harnessRevision
    ? providers?.find((p) => !p.current && p.catalog?.revision === harnessRevision)?.catalog
    : undefined
  if (harnessRevision && !alternate) throw new Error('Review the available harnesses on this computer before sending.')
  const catalog = alternate ?? providers?.find((p) => p.current)?.catalog ?? source
  const choice = previous?.control.sessionId === sessionId ? previous.choice : undefined
  const matching =
    !!alternate || (catalog?.revision === view.revision && catalog.provider === view.control.summary.provider)
  if (
    choice &&
    (!catalog ||
      !matching ||
      !canManageSessions(peer) ||
      !catalog.editable ||
      !remoteModelSelection(catalog, choice).ok)
  )
    throw new Error('Review the available models on this computer before sending.')
  return { ...view, providers, harnessRevision, catalog: matching ? catalog : undefined, choice }
}

// Only use the catalog paired with the reviewed revision. Never forward a
// provider diagnostic or switch an unsent draft to another source.
export function unavailableLaunch({ catalog }: Launch, host: string) {
  if (catalog && !catalog.editable && !catalog.models.length)
    return 'Check Settings → Providers on ' + host + ', then select this session again.'
  if (catalog?.editable && !catalog.truncated && !remoteModelSelection(catalog, catalog.selection).ok)
    return 'Choose an available model and effort in the source session on ' + host + ', then select it again.'
  return 'Choose another session or check the project and permissions on ' + host + '.'
}

export function draftRevision(launch: Launch) {
  const { revision, choice } = launch
  return choice ? JSON.stringify([launch.harnessRevision ?? revision, choice.model, choice.effort]) : revision
}

function harnessReason(entry: RemoteHarness, host: string) {
  if (entry.catalog?.editable) return undefined
  if (entry.failure === 'signedOut' || entry.failure === 'authenticationRejected')
    return 'Sign in to ' + entry.name + ' on ' + host + ', then choose the project again.'
  if (entry.failure === 'missing')
    return 'Install ' + entry.provider + ' on ' + host + ', then check Settings → Providers.'
  return 'Check this harness in Settings → Providers on ' + host + '.'
}

export function launchModels(launch: Launch, peer: RemotePeer, select: (id: string) => void) {
  const { catalog } = launch
  return {
    harness:
      launch.providers && canManageSessions(peer) && peer.features?.includes('launchProviders')
        ? {
            instanceId: launch.harnessRevision ?? launch.revision,
            instances: launch.providers.map((p, index) => ({
              id: p.catalog?.revision ?? 'unavailable-' + index,
              name: p.name,
              provider: p.provider,
              unavailableReason: harnessReason(p, peer.label)
            })),
            onChange: select
          }
        : undefined,
    models: catalog?.models,
    permission: catalog?.permission,
    supportsAttachments: canManageSessions(peer) && catalog?.supportsAttachments,
    modelDisabledReason:
      managementReason(peer) ??
      (!catalog || !catalog.editable
        ? (catalog?.reason ?? 'Choose the source session again to refresh its models.')
        : undefined)
  }
}

export function remoteDraft(launch: Launch): DraftState {
  const { control, template, choice } = launch
  if (!template || control.summary.archive) throw new Error('This session cannot be used to start another session.')
  const { providerInstance, projectId, nextModelSelection, latestModelSelection, nextWorkModes } = control.summary
  return {
    workModeRevision: draftRevision(launch),
    workModes: nextWorkModes,
    providerInstance: launch.harnessRevision ?? providerInstance,
    projectId,
    workspace: template.folder,
    provider: choice?.provider ?? template.provider,
    checking: false,
    availability: null,
    selection: choice ?? nextModelSelection ?? latestModelSelection,
    error: null,
    runtimeMode: launch.catalog?.permission?.label ?? template.mode
  }
}
