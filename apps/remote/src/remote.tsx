import { Button } from '@/components/ui/button'
import { DesktopIcon } from '@/components/ui/icons'
import { LoaderCircle, RefreshCw, Unplug, X } from 'lucide-react'
import { useCallback, useEffect, useState, useSyncExternalStore, type ReactNode } from 'react'
import type { Directory } from './connection/directory'
import { usePeer } from './connection/transport'
import type { RemoteDirectorySnapshot, RemoteDirectoryBinding } from './contracts'
import { Devices, emptyAccount } from './devices'
import { Settings } from './settings'
import { useFormViewport } from './account/form-viewport'
import { Dialog, DialogContent, DialogTitle } from '@/components/ui/dialog'
import { MobilePage, MobileTabs, type MobileTab } from '@/components/app-shell/mobile-tabs'
import { useMobileBack, useNarrowWeb } from '@/components/app-shell/mobile-navigation'
import type { Permission } from '@/components/remote/remote-view'
import { parseNotice, type Notice } from './notifications'
import { ConnectComputer } from './pairing/connect-computer'
import { EnvironmentContext, LaunchActions, type EnvironmentMenu } from '@/components/remote/environment'
import { lazy, Suspense } from 'react'
import { EnvironmentListsContext, useEnvironmentLists } from '@/app/environment-lists'
import { useListSummaries } from '@/screens/merged-lists'

const ConnectedWorkspace = lazy(() =>
  import('@/screens/connected-workspace').then(({ ConnectedWorkspace }) => ({ default: ConnectedWorkspace }))
)

const statusText = {
  connected: 'Connected',
  offline: 'Offline',
  connecting: 'Connecting',
  retrying: 'Reconnecting',
  incompatible: 'Update required'
} as const
type Props = {
  directory: Directory
  initialNotice: Notice | null
  signOut: () => Promise<void>
}

export function Center({ children }: { children: ReactNode }) {
  return (
    <main className="bb-scroll">
      <section className="bb-center">{children}</section>
    </main>
  )
}

function Connected({
  directory,
  shown,
  obscured,
  narrow,
  tabs,
  grant,
  label,
  notification,
  clear
}: {
  directory: Directory
  /** Every computer stays connected. One of them is on screen. */
  shown: boolean
  obscured: boolean
  narrow: boolean
  tabs: ReactNode
  grant: RemoteDirectoryBinding
  label: string
  notification: Notice | null
  clear: () => void
}) {
  const peer = usePeer(directory, grant, label)
  const [target, setTarget] = useState<string>()
  const [alert, setAlert] = useState('')
  useEffect(() => {
    // A notification opens its Session once. Coming back later keeps the user's own choice.
    if (!shown) setTarget(undefined)
  }, [shown])
  useEffect(() => {
    if (
      !shown ||
      !notification ||
      !peer.online ||
      notification.hostId !== peer.hostId ||
      notification.clientId !== peer.deviceId
    )
      return
    let cancelled = false
    setTarget(undefined)
    void peer
      .openNotification(notification.reference)
      .then((id) => {
        if (!cancelled) {
          setTarget(id)
          clear()
        }
      })
      .catch(() => {
        if (!cancelled) {
          setAlert('This notification is no longer available. Check the latest sessions.')
          clear()
        }
      })
    return () => {
      cancelled = true
    }
  }, [shown, notification, peer.online, peer.openNotification, peer.hostId, peer.deviceId, clear])
  if (peer.status === 'incompatible')
    return shown ? (
      <Place narrow={narrow} tabs={tabs}>
        <Unplug />
        <h2>Update required</h2>
        <p>
          Update ByteBite Code on this device and on <bdi>{label}</bdi> to use it from here.
        </p>
        {!narrow && <LaunchActions />}
      </Place>
    ) : null
  return (
    <>
      {shown && (
        <span className="sr-only" role="status">
          {statusText[peer.status]}
        </span>
      )}
      {shown && alert && (
        <div className="bb-banner" role="alert">
          {alert}
          <Button variant="ghost" size="icon" className="bb-icon" onClick={() => setAlert('')} aria-label="Dismiss">
            <X size={16} />
          </Button>
        </div>
      )}
      <Suspense
        fallback={
          shown && (
            <Place narrow={narrow} tabs={tabs}>
              <LoaderCircle className="bb-loader" aria-label="Loading sessions" />
            </Place>
          )
        }
      >
        <ConnectedWorkspace peer={peer} shown={shown} obscured={obscured} initialSessionId={target} mobileTabs={tabs} />
      </Suspense>
    </>
  )
}

/** What stands in for the Session list. A phone keeps its tabs, so the other places stay reachable. */
function Place({ narrow, tabs, children }: { narrow: boolean; tabs: ReactNode; children: ReactNode }) {
  const content = <section className="bb-center">{children}</section>
  return narrow ? (
    <MobilePage title="Sessions" tabs={tabs}>
      {content}
    </MobilePage>
  ) : (
    <main className="bb-scroll">{content}</main>
  )
}

type Asking = { hostId: string; rights: Permission[] }

function Environment({
  directory,
  snapshot,
  stale,
  initialNotice,
  signOut
}: Props & { snapshot: RemoteDirectorySnapshot; stale: boolean }) {
  const deviceId = directory.device.id
  const key = 'bytebite.remote.environment.' + snapshot.accountId + '.' + deviceId
  const narrow = useNarrowWeb()
  // A wide window shows its Sessions all the time. The other places open over them.
  const [tab, setTab] = useState<MobileTab>('sessions')
  const [asking, ask] = useState<Asking>()
  const lists = useEnvironmentLists()
  const [notification, notify] = useState(initialNotice?.clientId === deviceId ? initialNotice : null)
  const clearNotification = useCallback(() => notify(null), [])
  const [chosen, choose] = useState<string | undefined>(() => {
    if (initialNotice?.clientId === deviceId) return initialNotice.hostId
    try {
      return localStorage.getItem(key) ?? undefined
    } catch {
      return undefined
    }
  })
  const computers = snapshot.bindings.flatMap((binding) => {
    const device = snapshot.devices.find((d) => d.endpointId === binding.hostId && d.role === 'host' && !d.suspended)
    return binding.clientId === deviceId && device ? [{ binding, device }] : []
  })
  const idOf = (hostId: string) => computers.find(({ device }) => device.endpointId === hostId)?.binding.requestId
  // Every computer is in the list. One has to be on screen: a reachable one until the user chooses.
  // It stays when it goes offline, and nothing takes its place when its access ends, so a message
  // never lands on another computer than the one the user was looking at.
  const current = chosen
    ? computers.find(({ device }) => device.endpointId === chosen)
    : (computers.find(({ binding }) => binding.active) ?? computers[0])
  if (!chosen && current) choose(current.device.endpointId)
  const connecting = snapshot.devices.find((d) => d.role === 'host' && d.endpointId === asking?.hostId && !d.suspended)
  const close = () => {
    ask(undefined)
    setTab('sessions')
  }
  const select = useCallback(
    (id: string) => {
      try {
        localStorage.setItem(key, id)
      } catch {
        /* In-memory selection still works. */
      }
      notify(null)
      choose(id)
      ask(undefined)
      setTab('sessions')
    },
    [key]
  )
  const menu: EnvironmentMenu | undefined = current && {
    id: current.binding.requestId,
    name: current.device.label,
    kind: current.device.kind,
    offline: !stale && !current.device.online,
    busy: false,
    computers: computers.map(({ binding, device }) => ({
      id: binding.requestId,
      name: device.label,
      kind: device.kind,
      online: binding.active && !stale,
      selected: device === current.device
    })),
    onShow: () => directory.retry(),
    onSelect: (id) => {
      const next = computers.find(({ binding }) => binding.requestId === id)
      if (next) select(next.device.endpointId)
    },
    onManage: () => setTab('devices')
  }
  const layers = []
  if (tab !== 'sessions') layers.push(() => setTab('sessions'))
  if (asking) layers.push(() => ask(undefined))
  useMobileBack(narrow, layers, 1)
  useEffect(() => {
    if (!('serviceWorker' in navigator)) return
    function click(event: MessageEvent) {
      if (event.data?.kind !== 'notification' || event.origin !== location.origin) return
      const data = parseNotice(event.data.data)
      if (data?.clientId === deviceId) {
        notify(data)
        choose(data.hostId)
        setTab('sessions')
        ask(undefined)
        directory.retry()
      }
    }
    navigator.serviceWorker.addEventListener('message', click)
    return () => navigator.serviceWorker.removeEventListener('message', click)
  }, [deviceId, directory])

  const summaries = useListSummaries(lists)
  const tabs = <MobileTabs current={tab} onSelect={setTab} />
  const devices = (
    <Devices
      directory={directory}
      snapshot={snapshot}
      stale={stale}
      open={(hostId) => {
        // Its Sessions on a phone. The list then says whose they are.
        lists.narrow(computers.length > 1 ? idOf(hostId) : undefined)
        select(hostId)
      }}
      working={(hostId) => summaries.get(idOf(hostId) ?? '')}
      connect={(hostId, rights) => ask({ hostId, rights })}
    />
  )
  const settings = <Settings directory={directory} snapshot={snapshot} signOut={signOut} />
  const request = connecting && asking && (
    <ConnectComputer
      key={asking.hostId}
      narrow={narrow}
      host={connecting}
      rights={asking.rights}
      deviceId={deviceId}
      snapshot={snapshot}
      request={directory.request}
      onConnected={select}
      onClose={() => ask(undefined)}
    />
  )
  // A grant owns its connection and workspace across width and selection changes.
  // A missing selection shows recovery without unmounting the remaining grants.
  const shown = request ? 'request' : tab
  const sessions = (
    <div className="bb-page" hidden={narrow && shown !== 'sessions'}>
      <EnvironmentListsContext.Provider value={lists}>
        <EnvironmentContext.Provider value={menu}>
          {computers.map(({ binding, device }) => (
            <Connected
              key={binding.requestId}
              directory={directory}
              grant={binding}
              label={device.label}
              shown={binding === current?.binding}
              obscured={!!request || (narrow && shown !== 'sessions')}
              narrow={narrow}
              tabs={tabs}
              notification={notification}
              clear={clearNotification}
            />
          ))}
        </EnvironmentContext.Provider>
      </EnvironmentListsContext.Provider>
      {!menu && (
        <NoComputer
          narrow={narrow}
          tabs={tabs}
          ended={!!chosen}
          any={snapshot.devices.some((d) => d.role === 'host' && !d.suspended)}
          choose={() => setTab('devices')}
        />
      )}
    </div>
  )
  if (!narrow)
    return (
      <>
        {sessions}
        {(tab !== 'sessions' || request) && (
          <Modal name={request ? 'Connect to a computer' : 'Devices and settings'} close={close}>
            {request || (
              <>
                {devices}
                {settings}
              </>
            )}
          </Modal>
        )}
      </>
    )
  return (
    <>
      {sessions}
      {shown === 'devices' && (
        <MobilePage title="Devices" tabs={tabs}>
          {devices}
        </MobilePage>
      )}
      {shown === 'settings' && (
        <MobilePage title="Settings" tabs={tabs}>
          {settings}
        </MobilePage>
      )}
      {request && (
        <MobilePage title="Connect to a computer" titleHidden onBack={() => ask(undefined)}>
          {request}
        </MobilePage>
      )}
    </>
  )
}

/** No Session list yet: there is no computer to read one from. */
function NoComputer({
  narrow,
  tabs,
  ended,
  any,
  choose
}: {
  narrow: boolean
  tabs: ReactNode
  ended: boolean
  any: boolean
  choose: () => void
}) {
  return (
    <Place narrow={narrow} tabs={tabs}>
      <div className="bb-empty-icon">
        <DesktopIcon size={28} />
      </div>
      <h2>{ended ? 'Access unavailable' : any ? 'Choose a computer' : 'No computers yet'}</h2>
      <p className="bb-muted">
        {ended
          ? 'This device no longer has access to the selected computer. Connect again or choose another one.'
          : any
            ? 'Connect to one of your computers to see its sessions.'
            : emptyAccount}
      </p>
      {(any || !narrow) && (
        <Button variant={any ? 'default' : 'outline'} onClick={choose}>
          {any ? (narrow ? 'Open Devices' : 'See your devices') : 'Devices and settings'}
        </Button>
      )}
    </Place>
  )
}

function Modal({ name, close, children }: { name: string; close: () => void; children: ReactNode }) {
  const viewport = useFormViewport()
  return (
    <Dialog
      open
      onOpenChange={(open) => {
        if (!open) close()
      }}
    >
      <DialogContent
        aria-describedby={undefined}
        className="bb-dialog flex flex-col gap-6 overflow-y-auto overscroll-contain text-row"
        style={viewport}
        onInteractOutside={(event) => event.preventDefault()}
      >
        <DialogTitle>{name}</DialogTitle>
        {children}
      </DialogContent>
    </Dialog>
  )
}

export function Remote(props: Props) {
  const { directory, signOut } = props
  useEffect(directory.start, [directory])
  const { snapshot, status, message } = useSyncExternalStore(directory.subscribe, directory.getSnapshot)
  useEffect(() => {
    const media = matchMedia('(prefers-color-scheme: dark)')
    const theme = snapshot?.theme ?? 'system'
    const apply = () =>
      document.documentElement.classList.toggle('dark', theme === 'dark' || (theme === 'system' && media.matches))
    apply()
    media.addEventListener('change', apply)
    return () => {
      media.removeEventListener('change', apply)
      document.documentElement.classList.toggle('dark', media.matches)
    }
  }, [snapshot?.theme])
  if (!snapshot)
    return (
      <Center>
        {status === 'starting' ? (
          <>
            <LoaderCircle className="bb-loader" />
            <p>Checking device access…</p>
          </>
        ) : (
          <>
            <Unplug />
            <h2>{status === 'denied' ? 'Device access ended' : 'Server unavailable'}</h2>
            <p className="bb-muted">{message}</p>
            {status !== 'denied' && (
              <Button variant="outline" className="bb-button" onClick={directory.retry}>
                <RefreshCw size={16} />
                Try again
              </Button>
            )}
            <Button variant="link" className="bb-link" onClick={() => void signOut()}>
              Remove this device and sign in again
            </Button>
          </>
        )}
      </Center>
    )
  return (
    <>
      {status === 'offline' && (
        <div className="bb-banner" role="status">
          Server unavailable · Reconnecting
          <Button variant="link" className="bb-link" onClick={directory.retry}>
            Retry
          </Button>
        </div>
      )}
      <div className="bb-page">
        <Environment
          key={JSON.stringify([snapshot.accountId, directory.device.id])}
          {...props}
          snapshot={snapshot}
          stale={status === 'offline'}
        />
      </div>
    </>
  )
}
