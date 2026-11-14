import { useState } from 'react'
import { Button } from '@/components/ui/button'
import type { MockProfile, MockWorld, PilotStage } from './mock-world'

/** Development controls sit outside product navigation and never perform host operations. */
export function MockDevelopmentPanel({
  world,
  reset
}: {
  world: MockWorld
  reset: (stage: PilotStage, profile: MockProfile) => void
}) {
  const [open, setOpen] = useState(false)
  const [paused, setPaused] = useState(() => !world.clock.playing)
  return (
    <aside aria-label="Mock development" className="fixed bottom-0.5 left-2 z-50 max-w-sm text-xs">
      {open ? (
        <div className="mb-2 space-y-3 rounded-lg border bg-popover p-4 text-popover-foreground shadow-floating">
          <p className="font-medium">Mock world · run {world.runId}</p>
          <p className="text-muted-foreground">
            Simulated data. No files, provider or saved application data are opened.
          </p>
          <label htmlFor="mock-stage">Pilot state</label>
          <select
            id="mock-stage"
            aria-label="Pilot state"
            className="w-full rounded-md border bg-input px-2 py-1"
            defaultValue="launch"
            onChange={(event) => reset(event.target.value as PilotStage, world.profile)}
          >
            <option value="launch">Ready launch</option>
            <option value="working">Working</option>
            <option value="approval">Awaiting approval</option>
            {world.conversation ? <option value="question">Awaiting answers</option> : null}
            {world.conversation ? <option value="finalizing">Finalizing changes</option> : null}
            <option value="settled">Settled</option>
          </select>
          <div className="flex flex-wrap gap-2">
            <Button
              size="xs"
              variant="outline"
              onClick={() => {
                if (paused) world.clock.play()
                else world.clock.pause()
                setPaused(!paused)
              }}
            >
              {paused ? 'Play time' : 'Pause time'}
            </Button>
            <Button size="xs" variant="outline" onClick={() => world.clock.advance(2000)}>
              Advance 2s
            </Button>
            <Button size="xs" variant="outline" onClick={() => world.clock.advance(500)}>
              Advance 500ms
            </Button>
            <Button size="xs" variant="outline" onClick={() => reset('launch', 'ready')}>
              Reset world
            </Button>
            <Button size="xs" variant="outline" onClick={() => reset('launch', 'unavailable')}>
              Provider unavailable
            </Button>
            <Button size="xs" variant="outline" onClick={() => reset('approval', 'failure')}>
              Failed work
            </Button>
          </div>
        </div>
      ) : null}
      <Button
        size="xs"
        variant="outline"
        aria-expanded={open}
        onClick={() => setOpen(!open)}
        className="flex bg-background shadow-xs"
      >
        Mock · {open ? 'Close tools' : 'Scenario tools'}
      </Button>
    </aside>
  )
}
