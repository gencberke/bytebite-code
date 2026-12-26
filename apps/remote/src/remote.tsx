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
import { EnvironmentContext, ComputerPicker, type EnvironmentMenu } from '@/components/remote/environment'
import { lazy, Suspense } from 'react'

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
  menu,
  tabs,
  grant,
  label,
  notification,
  clear
}: {
  directory: Directory
  menu: EnvironmentMenu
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
    if (!notification || !peer.online || notification.hostId !== peer.hostId || notification.clientId !== peer.deviceId)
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
  }, [notification, peer.online, peer.openNotification, peer.hostId, peer.deviceId, clear])
  return (
    <>
      <span className="sr-only" role="status">
        {statusText[peer.status]}
      </span>
      {alert && (
        <div className="bb-banner" role="alert">
          {alert}
          <Button variant="ghost" size="icon" className="bb-icon" onClick={() => setAlert('')} aria-label="Dismiss">
            <X size={16} />
          </Button>
        </div>
      )}
      {peer.status === 'incompatible' ? (
        <Center>
          <Unplug />
          <h2>Update required</h2>
          <p>Update ByteBite Code on both devices before reconnecting to this computer.</p>
        </Center>
      ) : (
        <EnvironmentContext.Provider value={menu}>
          <Suspense
            fallback={
              <Center>
                <LoaderCircle className="bb-loader" aria-label="Loading sessions" />
              </Center>
            }
          >
            <ConnectedWorkspace
              peer={peer}
              initialSessionId={target}
              mobileAccount={
                <div className="px-2 pb-2">
                  <ComputerPicker menu={menu} />
                </div>
              }
              mobileTabs={tabs}
            />
          </Suspense>
        </EnvironmentContext.Provider>
      )}
    </>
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
  const current = computers.find(({ device }) => device.endpointId === chosen)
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
  const layers = []
  if (tab !== 'sessions') layers.push(() => setTab('sessions'))
  if (asking) layers.push(() => ask(undefined))
  useMobileBack(narrow ? 'list' : undefined, layers)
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

  const tabs = <MobileTabs current={tab} onSelect={setTab} />
  const devices = (
    <Devices
      directory={directory}
      snapshot={snapshot}
      stale={stale}
      open={select}
      connect={(hostId, rights) => ask({ hostId, rights })}
    />
  )
  const settings = <Settings directory={directory} snapshot={snapshot} signOut={signOut} />
  const request = connecting && asking && (
    <ConnectComputer
      key={asking.hostId}
      host={connecting}
      rights={asking.rights}
      deviceId={deviceId}
      snapshot={snapshot}
      request={directory.request}
      onConnected={select}
      onClose={() => ask(undefined)}
    />
  )
  const sessions = current ? (
    <Connected
      key={current.binding.requestId}
      directory={directory}
      grant={current.binding}
      label={current.device.label}
      tabs={tabs}
      menu={{
        name: current.device.label,
        kind: current.device.kind,
        busy: false,
        computers: computers.map(({ binding, device }) => ({
          id: device.endpointId,
          name: device.label,
          kind: device.kind,
          online: binding.active,
          selected: device === current.device
        })),
        onShow: () => directory.retry(),
        onSelect: select,
        onManage: () => setTab('devices')
      }}
      notification={notification}
      clear={clearNotification}
    />
  ) : (
    <NoComputer
      narrow={narrow}
      tabs={tabs}
      ended={!!chosen}
      any={snapshot.devices.some((d) => d.role === 'host' && !d.suspended)}
      choose={() => setTab('devices')}
    />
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
  const shown = request ? 'request' : tab
  return (
    <>
      {/* The list keeps its place while another tab shows. */}
      <div hidden={shown !== 'sessions'}>{sessions}</div>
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
  const content = (
    <section className="bb-center">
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
          {any ? 'Choose a computer' : 'Devices and settings'}
        </Button>
      )}
    </section>
  )
  return narrow ? (
    <MobilePage title="Sessions" tabs={tabs}>
      {content}
    </MobilePage>
  ) : (
    <main className="bb-scroll">{content}</main>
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
      <Environment {...props} snapshot={snapshot} stale={status === 'offline'} />
    </>
  )
}
