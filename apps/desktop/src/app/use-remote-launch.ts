import { useEffect, useSyncExternalStore } from 'react'
import type { SessionController } from './session-controller'

export function useRemoteLaunch(controller: SessionController, initial: boolean) {
  const { error: failure } = useSyncExternalStore(controller.selectedSession.subscribe, controller.selectedSession.read)
  useEffect(() => {
    if (initial) void controller.prepareRemoteDraft('initial')
  }, [controller, initial])
  return {
    failure,
    onSelect(id: string) {
      void controller.prepareRemoteDraft({ id })
    }
  }
}
