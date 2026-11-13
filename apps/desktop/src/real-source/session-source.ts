import type { SessionSource } from '@/app-source/session-source'
import { connectEngine, dispatch } from './engine-connection'

export function createRealSessionSource(): SessionSource {
  return {
    commandId: () => crypto.randomUUID(),
    submit: dispatch,
    connect(observer) {
      const connection = connectEngine(observer.snapshot, observer.detail, observer.error, observer.removed)
      return { select: connection.select, items: connection.detailState, close: connection.close }
    }
  }
}
