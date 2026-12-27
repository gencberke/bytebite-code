import { useState, type ReactNode } from 'react'
import { RequestCardFrame, useCanRespond } from '@/components/session-requests/request-card-frame'
import { Button } from '@/components/ui/button'
import { PluginIcon, ShieldCheckIcon } from '@/components/ui/icons'
import { ResourceIcon } from './extension-artwork'
import type { InstalledExtension, LocalLibrary, ProposedExtension } from './extension-view'
import type { LibraryOption } from './extension-library'
import { listed } from './server-listing'
import { pasted } from './server-add-dialog'
import { serverDirectory } from './server-directory'
import { harnessNames, joined } from './server-products'
import { ServerDestinations, ServerResults, useServerSetup } from './server-setup'
import { useServerSignIns } from './server-sign-in'

type Props = {
  id: string
  agent: string
  reason?: string
  library?: LocalLibrary
  projects: LibraryOption[]
  loading: boolean
  error: boolean
  refresh: () => void
  /** The card is finished. Declining keeps every file as it is. */
  resolve: (accepted: boolean) => void
  /** Opens the changed server on the Extensions page. */
  view: (item: InstalledExtension) => void
}

/** An agent's extension change. It waits for the user in every work mode. */
export function ExtensionProposalCard({ change, ...props }: Props & { change: ProposedExtension }) {
  const canRespond = useCanRespond()
  const { library, loading, error, refresh, resolve, agent } = props
  if (library && canRespond)
    return change.kind === 'addServer' ? (
      <AddCard {...props} library={library} change={change} />
    ) : (
      <ChangeCard {...props} library={library} change={change} />
    )
  return (
    <Card title={title(agent, change)} onCancel={canRespond ? () => resolve(false) : undefined}>
      <Body>
        {loading ? (
          <p role="status" className="text-muted-foreground">
            Reading local extensions…
          </p>
        ) : (
          error && <p role="alert">Could not read local extensions.</p>
        )}
      </Body>
      <Actions>
        <Button disabled={loading} onClick={refresh}>
          Try again
        </Button>
        <Button variant="outline" disabled={!canRespond} onClick={() => resolve(false)}>
          Not now
        </Button>
      </Actions>
    </Card>
  )
}

function title(agent: string, change: ProposedExtension) {
  if (change.kind === 'changeServer')
    return agent + (change.action === 'remove' ? ' wants to remove ' : ' wants to change ') + serverName(change.name)
  const known = serverDirectory.find((entry) => entry.source === change.url)
  return agent + ' wants to add ' + (known?.name ?? change.name)
}

function serverName(name: string) {
  return serverDirectory.find((entry) => entry.id === name.toLowerCase())?.name ?? name
}

function Card({
  title,
  busy,
  onCancel,
  children
}: {
  title: string
  busy?: boolean
  onCancel?: () => void
  children: ReactNode
}) {
  return (
    <RequestCardFrame
      label="Extension request"
      icon={<PluginIcon />}
      title={title}
      view={title}
      busy={busy}
      onCancel={onCancel}
    >
      {children}
    </RequestCardFrame>
  )
}

function Body({ children }: { children: ReactNode }) {
  return <div className="flex max-h-96 flex-col gap-3 overflow-y-auto px-4 pt-2 text-row">{children}</div>
}

function Actions({ children }: { children: ReactNode }) {
  return <div className="flex flex-wrap gap-2 px-4 pt-3 pb-4">{children}</div>
}

function AddCard({
  id,
  agent,
  reason,
  library,
  projects,
  loading,
  refresh,
  resolve,
  view,
  change
}: Props & { library: LocalLibrary; change: Extract<ProposedExtension, { kind: 'addServer' }> }) {
  const signIns = useServerSignIns()
  const link = pasted(change.url)
  const server = link && (link.listing ? listed(link.listing) : { ...link, name: change.name })
  const targets = library.targets.filter((target) => target.add)
  const setup = useServerSetup({
    server,
    targets,
    items: library.items,
    projects,
    refresh,
    name: change.name,
    preferred: change.instances,
    proposal: id
  })
  const { reviewing, working, chosen, failures } = setup
  // A restored card can find its work already done.
  const present =
    reviewing &&
    targets.some((target) => !target.project && target.harnesses.some((p) => change.instances.includes(p.id))) &&
    targets
      .filter((target) => !target.project && target.harnesses.some((p) => change.instances.includes(p.id)))
      .every(setup.has)
  const finished = (!reviewing && !working) || (present && !chosen.length)
  const saved = setup.saved()
  const done = failures.length < Object.keys(setup.results ?? {}).length || present
  if (!server) return <Unavailable agent={agent} change={change} resolve={resolve} />
  return (
    <Card
      title={
        reviewing && !present
          ? title(agent, change)
          : working
            ? 'Setting up ' + server.name
            : failures.length
              ? 'Some harnesses need attention'
              : server.name + ' is added'
      }
      busy={working}
      onCancel={reviewing ? () => resolve(present) : undefined}
    >
      <Body>
        {reviewing ? (
          <>
            {reason && <p className="wrap-anywhere">{reason}</p>}
            <div className="flex items-center gap-3">
              <ResourceIcon item={server} />
              <span className="flex min-w-0 flex-col">
                {server.listing && <span>{server.listing.description}</span>}
                <span className="inline-flex items-center gap-1 text-muted-foreground">
                  {server.listing && <ShieldCheckIcon className="size-3.5 shrink-0" />}
                  {server.listing ? 'Verified address' : 'Not reviewed by ByteBite'}
                </span>
                <span className="break-all text-muted-foreground">{change.url}</span>
              </span>
            </div>
            <ServerDestinations setup={setup} />
            {!server.listing && (
              <p className="text-status-warning-text">
                Only add this if you trust its publisher. It can receive what an agent sends to its tools.
              </p>
            )}
          </>
        ) : (
          <>
            <p className="text-muted-foreground">New sessions can use it. Restart open sessions to use it there.</p>
            <ServerResults setup={setup} signIns={signIns} reloading={loading} />
          </>
        )}
      </Body>
      <Actions>
        {finished ? (
          <>
            <Button onClick={() => resolve(done)}>Done</Button>
            {saved && (
              <Button
                variant="outline"
                onClick={() => {
                  resolve(true)
                  view(saved)
                }}
              >
                View in Extensions
              </Button>
            )}
          </>
        ) : (
          <>
            <Button disabled={!reviewing || !chosen.length || loading} onClick={() => void setup.add(chosen)}>
              {working ? 'Adding…' : chosen.length > 1 ? 'Add to ' + chosen.length + ' harnesses' : 'Add'}
            </Button>
            <Button variant="outline" disabled={working} onClick={() => resolve(false)}>
              Not now
            </Button>
          </>
        )}
      </Actions>
    </Card>
  )
}

const effects = {
  turnOn: 'Turn it on in ',
  turnOff: 'Turn it off in ',
  remove: 'Remove its entry, including any headers saved with it, from '
}

function ChangeCard({
  agent,
  reason,
  library,
  loading,
  refresh,
  resolve,
  view,
  change
}: Props & { library: LocalLibrary; change: Extract<ProposedExtension, { kind: 'changeServer' }> }) {
  const [state, set] = useState<{ busy?: boolean; error?: string; done?: boolean }>({})
  const named = library.items.filter((item) =>
    change.entries.some((entry) => entry.file === item.target.id && entry.name === item.nativeName)
  )
  const pending = named.filter((item) =>
    change.action === 'remove' ? item.remove : item.setEnabled && item.enabled !== (change.action === 'turnOn')
  )
  const item = named[0]
  const name = item?.name ?? serverName(change.name)
  const apply = async () => {
    set({ busy: true })
    try {
      for (const entry of pending)
        await (change.action === 'remove' ? entry.remove!() : entry.setEnabled!(change.action === 'turnOn'))
      set({ done: true })
    } catch (e) {
      set({ error: e instanceof Error ? e.message : String(e) })
    }
    refresh()
  }
  if (!state.done && !state.busy && !loading && !pending.length)
    return <Unavailable agent={agent} change={change} resolve={resolve} />
  return (
    <Card
      title={
        state.done
          ? name + (change.action === 'remove' ? ' was removed' : ' is ' + (change.action === 'turnOn' ? 'on' : 'off'))
          : title(agent, change)
      }
      busy={state.busy}
      onCancel={state.done ? undefined : () => resolve(false)}
    >
      <Body>
        {state.done ? (
          <p className="text-muted-foreground">Restart open sessions to load the change.</p>
        ) : (
          <>
            {reason && <p className="wrap-anywhere">{reason}</p>}
            <div className="flex items-center gap-3">
              {item && <ResourceIcon item={item} />}
              <p>
                {effects[change.action] + joined(pending.map((entry) => harnessNames(entry.target)))}. Other harnesses
                stay as they are.
              </p>
            </div>
            {state.error && (
              <p role="alert" className="text-destructive">
                {state.error}
              </p>
            )}
          </>
        )}
      </Body>
      <Actions>
        {state.done ? (
          <>
            <Button onClick={() => resolve(true)}>Done</Button>
            {item && change.action !== 'remove' && (
              <Button
                variant="outline"
                onClick={() => {
                  resolve(true)
                  view(item)
                }}
              >
                View in Extensions
              </Button>
            )}
          </>
        ) : (
          <>
            <Button
              variant={change.action === 'remove' ? 'destructive' : 'default'}
              disabled={state.busy || loading || !pending.length}
              onClick={() => void apply()}
            >
              {state.busy ? 'Applying…' : change.action === 'remove' ? 'Remove' : 'Apply change'}
            </Button>
            <Button variant="outline" disabled={state.busy} onClick={() => resolve(false)}>
              Not now
            </Button>
          </>
        )}
      </Actions>
    </Card>
  )
}

function Unavailable({
  agent,
  change,
  resolve
}: {
  agent: string
  change: ProposedExtension
  resolve: (accepted: boolean) => void
}) {
  return (
    <Card title={title(agent, change)} onCancel={() => resolve(false)}>
      <Body>
        <p>This setup has changed since the request. Nothing is left to apply.</p>
      </Body>
      <Actions>
        <Button onClick={() => resolve(false)}>Dismiss</Button>
      </Actions>
    </Card>
  )
}
