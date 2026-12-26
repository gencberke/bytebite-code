import { Button } from '@/components/ui/button'
import { ChevronDown, CircleUserRound, Laptop, LoaderCircle, Plus, RefreshCw, Unplug, X } from 'lucide-react'
import { useCallback, useEffect, useState, useSyncExternalStore, type ReactNode } from 'react'
import type { Directory } from './connection/directory'
import { usePeer } from './connection/transport'
import type { RemoteDirectorySnapshot, RemoteDirectoryBinding } from './contracts'
import { Account, Environments, Modal } from './panels'
import { parseNotice, type Notice } from './notifications'
import { PairComputer } from './pairing/pair-computer'
import type { PairLink } from './pairing/pair-link'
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
type ConnectionStatus = keyof typeof statusText
type Panel = 'computers' | 'account' | 'pair'
type Open = (panel: Panel) => void
type Props = {
  directory: Directory
  initialPair: PairLink | null
  initialNotice: Notice | null
  signOut: () => Promise<void>
}

function Header({ open, label, status }: { open: Open; label?: string; status?: ConnectionStatus }) {
  return (
    <header className="bb-header">
      <div className="bb-brand">
        <img width="26" height="26" src="/icon.png" alt="ByteBite Code" />
        <strong>ByteBite Code</strong>
      </div>
      <Button variant="ghost" className="bb-switch" aria-label="Choose computer" onClick={() => open('computers')}>
        <Laptop size={16} />
        <bdi>{label ?? 'Computers'}</bdi>
        <ChevronDown size={14} />
      </Button>
      {status && (
        <span className="bb-status" data-status={status} aria-live="polite">
          <i />
          {statusText[status]}
        </span>
      )}
      <span className="bb-grow" />
      <Button
        variant="ghost"
        size="icon"
        className="bb-icon"
        onClick={() => open('pair')}
        aria-label="Pair a computer"
        title="Pair a computer"
      >
        <Plus size={18} />
      </Button>
      <Button
        variant="ghost"
        size="icon"
        className="bb-icon"
        onClick={() => open('account')}
        aria-label="Account and devices"
        title="Account and devices"
      >
        <CircleUserRound size={19} />
      </Button>
    </header>
  )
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
  grant,
  label,
  notification,
  clear
}: {
  directory: Directory
  menu: EnvironmentMenu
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
            <ConnectedWorkspace peer={peer} initialSessionId={target} mobileAccount={<ComputerPicker menu={menu} />} />
          </Suspense>
        </EnvironmentContext.Provider>
      )}
    </>
  )
}

function Environment({
  directory,
  snapshot,
  initialPair,
  initialNotice,
  signOut
}: Props & { snapshot: RemoteDirectorySnapshot }) {
  const deviceId = directory.device.id
  const key = 'bytebite.remote.environment.' + snapshot.accountId + '.' + deviceId
  const [panel, show] = useState<Panel | undefined>(initialPair ? 'pair' : undefined)
  const [pair, setPair] = useState(initialPair)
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
  const grant = snapshot.bindings.find((b) => b.hostId === chosen && b.clientId === deviceId)
  const current = snapshot.devices.find((d) => d.endpointId === grant?.hostId && d.role === 'host' && !d.suspended)
  const computers = snapshot.bindings.filter((b) => b.clientId === deviceId)
  const close = () => {
    show(undefined)
    setPair(null)
  }
  function select(id: string) {
    if (!snapshot.bindings.some((b) => b.hostId === id && b.clientId === deviceId)) return
    try {
      localStorage.setItem(key, id)
    } catch {
      /* In-memory selection still works. */
    }
    notify(null)
    choose(id)
    close()
  }
  useEffect(() => {
    if (!('serviceWorker' in navigator)) return
    function click(event: MessageEvent) {
      if (event.data?.kind !== 'notification' || event.origin !== location.origin) return
      const data = parseNotice(event.data.data)
      if (data?.clientId === deviceId) {
        notify(data)
        choose(data.hostId)
        directory.retry()
      }
    }
    navigator.serviceWorker.addEventListener('message', click)
    return () => navigator.serviceWorker.removeEventListener('message', click)
  }, [deviceId, directory])
  return (
    <>
      {current && grant ? (
        <Connected
          key={grant.requestId}
          directory={directory}
          grant={grant}
          label={current.label}
          menu={{
            name: current.label,
            busy: false,
            computers: computers.flatMap((binding) => {
              const d = snapshot.devices.find(
                (d) => d.endpointId === binding.hostId && d.role === 'host' && !d.suspended
              )
              return d
                ? [
                    {
                      id: d.endpointId,
                      name: d.label,
                      online: binding.active,
                      selected: d.endpointId === current.endpointId
                    }
                  ]
                : []
            }),
            onShow: () => directory.retry(),
            onSelect: select,
            onManage: () => show('pair'),
            onAccount: () => show('account')
          }}
          notification={notification}
          clear={clearNotification}
        />
      ) : (
        <>
          <Header open={show} />
          <Center>
            <div className="bb-empty-icon">
              <Laptop size={28} strokeWidth={1.6} />
            </div>
            <h1>
              {chosen ? 'Access unavailable' : computers.length ? 'Choose a computer' : 'Pair your first computer'}
            </h1>
            <p className="bb-muted">
              {chosen
                ? 'This device no longer has access to the selected computer. Pair it again or choose another one.'
                : computers.length
                  ? 'Choose where to open your sessions.'
                  : 'On your computer, open Settings → Remote access in ByteBite Code. Sign in with the same account and create a pairing code.'}
            </p>
            {computers.length ? (
              <Button className="bb-button primary" onClick={() => show('computers')}>
                <Laptop size={16} />
                Choose a computer
              </Button>
            ) : (
              <Button className="bb-button primary" onClick={() => show('pair')}>
                <Plus size={17} />
                Pair a computer
              </Button>
            )}
          </Center>
        </>
      )}
      {panel && (
        <Modal
          key={panel}
          name={panel === 'pair' ? 'Pair a computer' : panel === 'account' ? 'Account and devices' : 'Computers'}
          close={close}
        >
          {panel === 'pair' ? (
            <PairComputer
              initial={pair}
              deviceId={deviceId}
              snapshot={snapshot}
              request={directory.request}
              onPaired={select}
              onClose={close}
            />
          ) : panel === 'account' ? (
            <Account directory={directory} snapshot={snapshot} close={close} signOut={signOut} />
          ) : (
            <Environments
              snapshot={snapshot}
              deviceId={deviceId}
              selected={chosen}
              select={select}
              pair={() => show('pair')}
              close={close}
            />
          )}
        </Modal>
      )}
    </>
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
      <Environment {...props} snapshot={snapshot} />
    </>
  )
}
