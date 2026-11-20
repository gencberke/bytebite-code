import { useEffect, useState, useSyncExternalStore } from 'react'
import type { SessionController } from '@/app/session-controller'
import { Button } from '@/components/ui/button'
import type { MockProfile, MockWorld, PilotStage } from './mock-world'

/** Development controls sit outside product navigation and never perform host operations. */
export function MockDevelopmentPanel({
  world,
  controller,
  closeWindow,
  reset,
  reload
}: {
  world: MockWorld
  controller: SessionController
  closeWindow?: () => void
  reset: (stage: PilotStage, profile: MockProfile) => void
  reload(restart?: boolean): void
}) {
  useEffect(() => {
    const advanceTime = (event: KeyboardEvent) => {
      if (event.altKey && event.key === 'ArrowRight') {
        event.preventDefault()
        event.stopImmediatePropagation()
        world.clock.advance(event.shiftKey ? 500 : 2000)
      }
    }
    window.addEventListener('keydown', advanceTime, true)
    return () => window.removeEventListener('keydown', advanceTime, true)
  }, [world])
  const providers = useSyncExternalStore(
    world.providers?.subscribe ?? (() => () => {}),
    world.providers?.read ?? (() => undefined)
  )
  const changes = useSyncExternalStore(
    world.changes?.subscribe ?? (() => () => {}),
    world.changes?.read ?? (() => undefined)
  )
  const autoContinue = useSyncExternalStore(
    world.settings?.subscribe ?? (() => () => {}),
    () => world.settings?.read().draft.autoContinue ?? false
  )
  const snapshot = useSyncExternalStore(controller.subscribe, controller.read).selected
  const [providerId, setProviderId] = useState('default')
  // This is the development target, independent of the product's retained provider selection.
  const scenarioProviderId = providers?.instances.some((instance) => instance.id === providerId)
    ? providerId
    : (providers?.instances[0]?.id ?? '')
  const [open, setOpen] = useState(false)
  const [paused, setPaused] = useState(() => !world.clock.playing)
  return (
    <aside
      aria-label="Mock development"
      className={`fixed bottom-0.5 ${world.providers ? 'left-10' : 'left-2'} z-50 max-w-sm text-xs`}
    >
      {open ? (
        <div className="mb-2 max-h-[80vh] overflow-y-auto space-y-3 rounded-lg border bg-popover p-4 text-popover-foreground shadow-floating">
          <p className="font-medium">Mock world · run {world.runId}</p>
          <p className="text-muted-foreground">
            Simulated data. No files, provider or saved application data are opened.
          </p>
          <p className="text-muted-foreground">
            Option+Right advances 2s, including inside dialogs. Add Shift for 500ms.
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
          {world.providers && providers ? (
            <>
              <label className="flex flex-col gap-1">
                Provider instance
                <select
                  aria-label="Scenario provider instance"
                  className="w-full rounded-md border bg-input px-2 py-1"
                  value={scenarioProviderId}
                  onChange={(event) => setProviderId(event.target.value)}
                >
                  {providers.instances.map((instance) => (
                    <option key={instance.id} value={instance.id}>
                      {instance.provider} · {instance.name}
                    </option>
                  ))}
                </select>
              </label>
              <label className="flex flex-col gap-1">
                Provider scenario
                <select
                  aria-label="Provider scenario"
                  className="w-full rounded-md border bg-input px-2 py-1"
                  disabled={!scenarioProviderId}
                  value={world.providers.profileFor(scenarioProviderId)}
                  onChange={(event) =>
                    world.providers!.setProfile(
                      scenarioProviderId,
                      event.target.value as import('./mock-providers').ProviderProfile
                    )
                  }
                >
                  <option value="ready">Ready</option>
                  <option value="missing">Missing installation</option>
                  <option value="signed-out">Signed out</option>
                  <option value="incompatible">Incompatible version</option>
                  <option value="unsupported">Older version</option>
                  <option value="failed-refresh">Failed refresh; stale catalog</option>
                </select>
              </label>
            </>
          ) : null}
          {world.changes ? (
            <label className="flex flex-col gap-1">
              Changes in the selected Session
              <select
                aria-label="Changes scenario"
                className="w-full rounded-md border bg-input px-2 py-1"
                disabled={!snapshot}
                value={snapshot && changes ? world.changes.profileFor(snapshot) : 'ready'}
                onChange={(event) =>
                  snapshot &&
                  world.changes!.setProfile(snapshot, event.target.value as import('./mock-changes').ChangesProfile)
                }
              >
                <option value="ready">Ready changes</option>
                <option value="failure">Capture fails</option>
                <option value="no-git">No Git</option>
                <option value="large">Large diff</option>
                <option value="binary">Binary file</option>
                <option value="empty">No changes</option>
              </select>
            </label>
          ) : null}
          {world.revert ? (
            <label className="flex flex-col gap-1">
              Revert scenario
              <select
                aria-label="Revert scenario"
                className="w-full rounded-md border bg-input px-2 py-1"
                defaultValue={world.revert.profileFor()}
                onChange={(event) =>
                  world.revert!.setProfile(event.target.value as import('./mock-revert').RevertProfile)
                }
              >
                <option value="provider-default">Provider default</option>
                <option value="supported">Simulated support</option>
                <option value="unsupported">Unavailable</option>
              </select>
            </label>
          ) : null}
          {world.history ? (
            <>
              <label className="flex flex-col gap-1">
                History scenario
                <select
                  aria-label="History scenario"
                  className="w-full rounded-md border bg-input px-2 py-1"
                  defaultValue="ready"
                  onChange={(event) => {
                    const profile = event.target.value
                    world.history!.setProfile(
                      profile === 'older-failure' || profile === 'continuation-failure' ? profile : 'ready'
                    )
                    world.setRecoveryProfile(
                      profile === 'storage-failure' ||
                        profile === 'runtime-loss' ||
                        profile === 'read-only' ||
                        profile === 'provider-unavailable'
                        ? profile
                        : 'ready'
                    )
                  }}
                >
                  <option value="ready">Ready history</option>
                  <option value="older-failure">Older read fails</option>
                  <option value="continuation-failure">Continuation fails</option>
                  <option value="provider-unavailable">Provider unavailable; history readable</option>
                  <option value="read-only">Saved Session cannot continue</option>
                  <option value="storage-failure">History storage unavailable</option>
                  <option value="runtime-loss">Earlier runtime cleanup fails</option>
                </select>
              </label>
              <label className="flex items-center gap-2">
                <input
                  type="checkbox"
                  aria-label="Simulate auto-continue setting"
                  checked={autoContinue}
                  onChange={(event) => world.settings?.update({ autoContinue: event.target.checked })}
                />
                Auto-continue setting (mock scenario)
              </label>
              <div className="flex flex-wrap gap-2">
                <Button size="xs" variant="outline" onClick={() => reload()}>
                  Reload renderer
                </Button>
                <Button size="xs" variant="outline" onClick={() => reload(true)}>
                  Restart app
                </Button>
              </div>
            </>
          ) : null}
          {world.attachments ? (
            <>
              <label className="flex flex-col gap-1">
                Editor scenario
                <select
                  aria-label="Editor scenario"
                  className="w-full rounded-md border bg-input px-2 py-1"
                  defaultValue={world.attachments.editorProfileFor()}
                  onChange={(event) =>
                    world.attachments!.setEditorProfile(event.target.value as 'ready' | 'unavailable')
                  }
                >
                  <option value="ready">Editor opens target</option>
                  <option value="unavailable">Editor is unavailable</option>
                </select>
              </label>
              <Button
                size="xs"
                variant="outline"
                onClick={() => {
                  for (const item of controller.draftAttachments)
                    world.attachments!.setAttachmentProfile(controller.attachmentTarget, item.id, 'ready')
                }}
              >
                Make attachments readable
              </Button>
            </>
          ) : null}
          {world.settings ? (
            <>
              <label className="flex flex-col gap-1">
                Settings scenario
                <select
                  aria-label="Settings scenario"
                  className="w-full rounded-md border bg-input px-2 py-1"
                  defaultValue={world.settings.profileFor()}
                  onChange={(event) => world.settings!.setProfile(event.target.value as 'ready' | 'save-failure')}
                >
                  <option value="ready">Settings save succeeds</option>
                  <option value="save-failure">Settings save fails</option>
                </select>
              </label>
              <label className="flex flex-col gap-1">
                Local log scenario
                <select
                  aria-label="Local log scenario"
                  className="w-full rounded-md border bg-input px-2 py-1"
                  defaultValue={world.diagnostics?.profileFor()}
                  onChange={(event) => world.diagnostics?.setProfile(event.target.value as 'ready' | 'unavailable')}
                >
                  <option value="ready">Local log is readable</option>
                  <option value="unavailable">Local log is unavailable</option>
                </select>
              </label>
              {closeWindow ? (
                <Button size="xs" variant="outline" onClick={closeWindow}>
                  Close window
                </Button>
              ) : null}
            </>
          ) : null}
          {world.workControl ? (
            <label className="flex flex-col gap-1">
              Work controls scenario
              <select
                aria-label="Work controls scenario"
                className="w-full rounded-md border bg-input px-2 py-1"
                defaultValue="ready"
                onChange={(event) =>
                  world.workControl!.setProfile(event.target.value as import('./mock-work-control').WorkControlProfile)
                }
              >
                <option value="ready">Ready controls</option>
                <option value="steer-unavailable">Steering unavailable</option>
                <option value="steer-rejected">Steering rejected</option>
                <option value="steer-uncertain">Steering delivery uncertain</option>
                <option value="settings-rejected">Settings change rejected</option>
              </select>
            </label>
          ) : null}
          {world.workspaces ? (
            <label className="flex flex-col gap-1">
              Workspace scenario
              <select
                aria-label="Workspace scenario"
                className="w-full rounded-md border bg-input px-2 py-1"
                defaultValue="ready"
                onChange={(event) =>
                  world.workspaces!.setProfile(event.target.value as import('./mock-workspaces').WorkspaceProfile)
                }
              >
                <option value="ready">Ready workspace</option>
                <option value="missing-folder">Missing folder</option>
                <option value="move-failure">Move fails before changing files</option>
                <option value="continuation-unsupported">Move continuation unsupported</option>
                <option value="title-unavailable">Title model unavailable</option>
              </select>
            </label>
          ) : null}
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

/** Development-only representation; the actual browser/native window is never closed. */
export function MockClosedWindow({ onReopen }: { onReopen(): void }) {
  return (
    <div className="flex h-dvh flex-col items-center justify-center gap-4 bg-background p-8 text-foreground">
      <p className="font-medium">Mock window closed</p>
      <p className="max-w-md text-center text-sm text-muted-foreground">
        The simulated application is still open. Reopen the window to inspect your Sessions.
      </p>
      <Button variant="outline" onClick={onReopen}>
        Reopen window
      </Button>
    </div>
  )
}
