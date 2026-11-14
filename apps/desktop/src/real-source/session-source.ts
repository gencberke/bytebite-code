import type { SessionSource } from '@/app-source/session-source'
import type { Command, CommandReceipt } from '@/generated/contracts'
import { connectEngine, dispatch } from './engine-connection'
import { RealProviders } from './provider-source'
import { createRealConversationSource } from './conversation-source'
import { createRealWorkControlSource } from './work-control-source'

export function createRealSessionSource(): SessionSource {
  let closed = false
  const submit = (command: Command): Promise<CommandReceipt> =>
    closed
      ? Promise.resolve({
          commandId: command.commandId,
          accepted: false,
          sessionId: 'sessionId' in command ? command.sessionId : null,
          turnId: null,
          projectId: null,
          error: 'Session source is closed.'
        })
      : dispatch(command)
  const providers = new RealProviders(submit)
  const conversation = createRealConversationSource(submit)
  const workControl = createRealWorkControlSource(submit)
  return {
    providers,
    conversation,
    workControl,
    commandId: () => crypto.randomUUID(),
    submit,
    connect(observer) {
      if (closed) throw new Error('Session source is closed.')
      const connection = connectEngine(
        (snapshot) => {
          providers.update(snapshot)
          // Publish only after the observer has adopted the corresponding Session snapshot.
          workControl.update(snapshot, false)
          conversation.updateSnapshot(snapshot, false)
          observer.snapshot(snapshot)
          workControl.publish()
          conversation.publish()
        },
        observer.detail,
        observer.error,
        observer.removed,
        conversation
      )
      return {
        select: (id) => (closed ? Promise.resolve() : connection.select(id)),
        items: connection.detailState,
        close: () => {
          if (closed) return
          closed = true
          connection.close()
          providers.close()
          workControl.close()
          conversation.close()
        }
      }
    }
  }
}
