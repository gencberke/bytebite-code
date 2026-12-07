import { useSyncExternalStore } from 'react'
import type { SessionController } from '@/app/session-controller'
import { DelegatedArchiveDialog } from '@/components/session-list/delegated-archive-dialog'
import { usePresentationTime } from '@/lib/presentation-clock'
import { delegatedArchiveView } from './delegated-archive-mapping'

/**
 * The choice Archive offers while a Session's delegated tasks run (GEN-69, dialog A): its actions
 * send the engine's two archives; Cancel and Escape send nothing.
 */
export function SessionArchiveChoice({ controller }: { controller: SessionController }) {
  const flow = controller.archiveChoice
  const choice = useSyncExternalStore(flow.subscribe, flow.read)
  const session = useSyncExternalStore(controller.sidebar.subscribe, () =>
    choice ? controller.sidebar.read().sessions.find((row) => row.id === choice.sessionId) : undefined
  )
  const nowMs = usePresentationTime('tick', choice !== undefined)
  return choice ? (
    <DelegatedArchiveDialog
      open
      onOpenChange={(open) => {
        if (!open) flow.close()
      }}
      view={delegatedArchiveView(choice, session, nowMs)}
      onArchiveWhenTheyEnd={() => void flow.choose('afterTheyEnd')}
      onStopAndArchive={() => void flow.choose('stopThem')}
      returnFocus={flow.returnFocus}
    />
  ) : null
}
