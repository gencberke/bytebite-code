import { useContext, useEffect, useState } from 'react'
import { CheckLgIcon } from '@/components/ui/icons'
import { PendingIcon } from '@/components/ui/pending-icon'
import { cn } from '@/lib/class-names'
import { EnvironmentContext } from './environment'
import { deviceIcon, type DeviceKind } from './remote-view'
import { RemoteSessionContext } from './session-context'

/** `restored` lasts a moment after a reconnection, then the healthy state says nothing. */
export type ComputerConnection = 'connected' | 'reconnecting' | 'offline' | 'restored'

/** The computer the Sessions on screen run on. */
export type SessionComputer = { name: string; kind?: DeviceKind; remote: boolean; connection: ComputerConnection }

export const connectionLabel: Record<ComputerConnection, string | undefined> = {
  connected: undefined,
  reconnecting: 'Reconnecting…',
  offline: 'Offline',
  restored: 'Reconnected'
}

const restoredMs = 3000

/** True for a moment after `online` comes back, never for a connection that was there from the start. */
function useRestored(id: string | undefined, online: boolean) {
  const [seen, setSeen] = useState({ id, online, wasOnline: online })
  const [restored, setRestored] = useState(false)
  if (seen.id !== id || seen.online !== online) {
    setSeen({ id, online, wasOnline: online || (seen.id === id && seen.wasOnline) })
    // Another computer that is simply there did not reconnect.
    setRestored(online && seen.id === id && seen.wasOnline)
  }
  useEffect(() => {
    if (!restored) return
    const timer = setTimeout(() => setRestored(false), restoredMs)
    return () => clearTimeout(timer)
  }, [restored])
  return restored
}

export function useSessionComputer(): SessionComputer | undefined {
  const menu = useContext(EnvironmentContext)
  const peer = useContext(RemoteSessionContext)?.peer
  const online = peer?.online ?? true
  const restored = useRestored(menu?.id ?? peer?.grantId, online)
  const name = menu?.name ?? peer?.label
  if (name === undefined) return undefined
  return {
    name,
    kind: menu?.kind,
    remote: !!peer,
    connection: online ? (restored ? 'restored' : 'connected') : menu?.offline ? 'offline' : 'reconnecting'
  }
}

/** A computer as its device icon, or what its connection is going through in the icon's place. */
export function ComputerMark({ computer, className }: { computer: SessionComputer; className?: string }) {
  const { connection } = computer
  const Icon =
    connection === 'reconnecting' ? PendingIcon : connection === 'restored' ? CheckLgIcon : deviceIcon(computer.kind)
  return (
    <Icon
      data-slot="computer-mark"
      data-connection={connection}
      aria-hidden="true"
      className={cn(
        'size-3.5 shrink-0',
        connection === 'restored' && 'text-status-success',
        connection === 'offline' && 'opacity-50',
        className
      )}
    />
  )
}
