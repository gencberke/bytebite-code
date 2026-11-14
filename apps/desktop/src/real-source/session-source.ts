import type { SessionSource } from '@/app-source/session-source'
import { connectEngine, dispatch } from './engine-connection'
import { RealProviders } from './provider-source'

export function createRealSessionSource(): SessionSource {
  const providers = new RealProviders(dispatch)
  return {
    providers,
    commandId: () => crypto.randomUUID(),
    submit: dispatch,
    connect(observer) {
      const connection = connectEngine(
        (snapshot) => {
          providers.update(snapshot)
          observer.snapshot(snapshot)
        },
        observer.detail,
        observer.error,
        observer.removed
      )
      return {
        select: connection.select,
        items: connection.detailState,
        close: () => {
          providers.close()
          connection.close()
        }
      }
    }
  }
}
