import type { DraftState, ModelSelection, RemoteModelCatalog } from '../generated/contracts'
import type { Reply, Request } from './history-reader'
import { canManageSessions, managementReason, type RemotePeer } from './peer.ts'
import { remoteModelSelection, validCatalog } from './session-models.ts'

/** A local choice for one new Session. It must never reconfigure its source. */
export type Launch = Reply<'sessionView'> & { catalog?: RemoteModelCatalog; choice?: ModelSelection }

export async function readLaunch(
  request: Request,
  peer: RemotePeer,
  sessionId: string,
  previous?: Launch
): Promise<Launch> {
  const [view, catalog] = await Promise.all([
    request({ kind: 'sessionView', sessionId }, 'sessionView'),
    peer.features?.includes('catalog')
      ? request({ kind: 'models', sessionId }, 'models')
          .then((reply) => validCatalog(sessionId, reply.catalog))
          .catch(() => undefined)
      : undefined
  ])
  const choice = previous?.control.sessionId === sessionId ? previous.choice : undefined
  const matching = catalog?.revision === view.revision && catalog.provider === view.control.summary.provider
  if (
    choice &&
    (!matching || !canManageSessions(peer) || !catalog.editable || !remoteModelSelection(catalog, choice).ok)
  )
    throw new Error('Review the available models on this computer before sending.')
  return { ...view, catalog: matching ? catalog : undefined, choice }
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
  return choice ? JSON.stringify([revision, choice.model, choice.effort]) : revision
}

export function launchModels(launch: Launch, peer: RemotePeer) {
  const { catalog } = launch
  return {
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
    providerInstance,
    projectId,
    workspace: template.folder,
    provider: template.provider,
    checking: false,
    availability: null,
    selection: choice ?? nextModelSelection ?? latestModelSelection,
    error: null,
    runtimeMode: template.mode
  }
}
