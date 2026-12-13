import { createContext, useContext, useSyncExternalStore } from 'react'
import type { SessionController } from '@/app/session-controller'
import { MessageSender } from '@/components/session-timeline/message-sender'

export const SenderSessions = createContext<SessionController | null>(null)

/** Subscribe only the attribution, not the transcript, to the sender's current title. */
export function SenderLine({ id }: { id: string }) {
  const controller = useContext(SenderSessions)
  if (!controller) return <MessageSender />
  return <LinkedSender controller={controller} id={id} />
}

function LinkedSender({ controller, id }: { controller: SessionController; id: string }) {
  const { sidebar, select } = controller
  const title = useSyncExternalStore(sidebar.subscribe, () => sidebar.read().sessions.find((s) => s.id === id)?.title)
  return <MessageSender title={title} onOpen={title === undefined ? undefined : () => void select(id)} />
}
