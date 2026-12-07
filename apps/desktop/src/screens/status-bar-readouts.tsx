import { useSyncExternalStore } from 'react'
import type { SessionController } from '@/app/session-controller'
import { KeepAwakeMenu } from '@/components/status-bar/keep-awake-menu'
import { keepAwakeView } from './keep-awake-mapping'

const unsubscribe = () => () => undefined

/**
 * Keep awake's cup in the status bar (GEN-44), shown once the host reports its status. It reads
 * its own source, so a status change re-renders only the cup.
 */
export function KeepAwakeReadout({ controller }: { controller: SessionController }) {
  const source = controller.source.keepAwake
  const status = useSyncExternalStore(source?.subscribe ?? unsubscribe, () => source?.read())
  if (!status) return null
  return <KeepAwakeMenu keepAwake={keepAwakeView(status)} onModeChange={(mode) => void controller.setKeepAwake(mode)} />
}
