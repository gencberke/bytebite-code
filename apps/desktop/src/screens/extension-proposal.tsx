import { useSyncExternalStore } from 'react'
import type { SessionController } from '@/app/session-controller'
import type { SessionSource } from '@/app-source/session-source'
import { ExtensionProposalCard } from '@/components/extensions/proposal-card'
import type { ExtensionProposal } from '@/generated/contracts'
import { useExtensionLibrary } from './extension-library'

const idle = () => () => {}

/** Connects an agent's proposal to the local files it would change. */
export function SessionExtensionProposal({
  controller,
  source,
  proposal,
  workspace
}: {
  controller: SessionController
  source: NonNullable<SessionSource['extensions']>
  proposal: ExtensionProposal
  workspace: string
}) {
  const store = controller.source.providers
  const providers = useSyncExternalStore(store?.subscribe ?? idle, () => store?.read())
  const { library, loading, error, refresh, projects, harnesses } = useExtensionLibrary(controller, source, providers)
  return (
    <ExtensionProposalCard
      id={proposal.id}
      change={proposal.change}
      agent={harnesses.find((p) => p.id === proposal.providerInstance)?.name ?? 'The agent'}
      reason={proposal.reason ?? undefined}
      library={library}
      projects={projects}
      loading={loading}
      error={error}
      refresh={refresh}
      resolve={(accepted) => void source.resolveProposal?.(proposal.sessionId, proposal.id, accepted)}
      view={(item) =>
        controller.paneNavigation?.manageExtensions?.(item.target.harnesses[0]!.id, workspace, item.name, false)
      }
    />
  )
}
