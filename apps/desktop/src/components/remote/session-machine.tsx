import { Button } from '@/components/ui/button'
import { ComputerMark, connectionLabel, useSessionComputer, type SessionComputer } from './session-computer'

/** The other computer a Session runs on, at the end of the top row. A Session on this one shows nothing. */
export function SessionMachine({ computer, onOpen }: { computer?: SessionComputer; onOpen: () => void }) {
  if (!computer?.remote) return null
  const state = connectionLabel[computer.connection]
  return (
    <Button
      variant="ghost"
      size="sm"
      className="max-w-64 min-w-0 font-normal text-muted-foreground"
      aria-label={`Runs on ${computer.name}${state ? `, ${state}` : ''}. Open session details`}
      title="Session details"
      onClick={onOpen}
    >
      <ComputerMark computer={computer} />
      <bdi className="truncate">{computer.name}</bdi>
      {state && <span className="shrink-0 text-xs">{state}</span>}
    </Button>
  )
}

/** The same for the Sessions on screen. */
export function ConnectedSessionMachine({ onOpen }: { onOpen: () => void }) {
  return <SessionMachine computer={useSessionComputer()} onOpen={onOpen} />
}
