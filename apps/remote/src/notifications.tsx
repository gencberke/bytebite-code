import { Button } from '@/components/ui/button'
import { BellIcon } from '@/components/ui/icons'
import { BellOff } from 'lucide-react'
import { useEffect, useState } from 'react'
import type { DirectoryRequest } from './connection/directory'
import { useSubmission } from './account/forms'
import type { RemotePushPayload } from './contracts'

export type Notice = Omit<RemotePushPayload, 'category'>
export function parseNotice(value: unknown): Notice | null {
  if (!value || typeof value !== 'object') return null
  const { hostId, clientId, eventId, reference } = value as Notice
  const hex = /^[a-f0-9]{64}$/
  return [hostId, clientId, eventId].every((v) => typeof v === 'string' && hex.test(v)) &&
    typeof reference === 'string' &&
    /^[a-f0-9]{32}$/.test(reference)
    ? { hostId, clientId, eventId, reference }
    : null
}

function supportsPush() {
  return 'serviceWorker' in navigator && 'PushManager' in window && 'Notification' in window
}
export async function clearNotifications() {
  if (!supportsPush()) return
  const worker = await navigator.serviceWorker.getRegistration('/')
  if (!worker) return
  const subscription = await worker.pushManager.getSubscription()
  await subscription?.unsubscribe()
  for (const notification of await worker.getNotifications()) notification.close()
}

function bytes(key: string) {
  return Uint8Array.from(atob(key.replaceAll('-', '+').replaceAll('_', '/')), (s) => s.charCodeAt(0))
}

async function register(request: DirectoryRequest, subscription: PushSubscription) {
  const { keys, endpoint } = subscription.toJSON()
  if (!endpoint || !keys?.auth || !keys.p256dh)
    throw new Error('This browser did not create a notification subscription.')
  const reply = await request({ kind: 'subscribe', endpoint, auth: keys.auth, p256dh: keys.p256dh })
  if (reply.kind !== 'ok') throw new Error('Could not enable notifications.')
}

export function Notifications({ request }: { request: DirectoryRequest }) {
  const [active, setActive] = useState(false)
  const [available, setAvailable] = useState<boolean>()
  const [key, setKey] = useState<string>()
  const submit = useSubmission()
  const mobileApple =
    /iPhone|iPad|iPod/.test(navigator.userAgent) || (navigator.platform === 'MacIntel' && navigator.maxTouchPoints > 1)
  const install = mobileApple && !matchMedia('(display-mode: standalone)').matches
  useEffect(() => {
    if (install || !supportsPush()) return
    let current = true
    async function check() {
      const reply = await request({ kind: 'pushKey' })
      const worker = await navigator.serviceWorker.getRegistration('/')
      const sub = await worker?.pushManager.getSubscription()
      if (!current) return
      if (reply.kind === 'pushKey' && reply.publicKey) setKey(reply.publicKey)
      setAvailable(reply.kind === 'pushKey' && !!reply.publicKey)
      setActive(!!sub && Notification.permission === 'granted')
    }
    void check().catch(() => {
      if (current) setAvailable(false)
    })
    return () => {
      current = false
    }
  }, [install, request])

  async function toggle() {
    if (active) {
      await request({ kind: 'unsubscribe' })
      await clearNotifications()
      setActive(false)
      return
    }
    if (!key) return
    if ((await Notification.requestPermission()) !== 'granted')
      throw new Error('Allow notifications for this website in your device settings to try again.')
    const worker = await navigator.serviceWorker.getRegistration('/')
    if (!worker?.active) throw new Error('Reopen ByteBite and try again when the browser is ready.')
    const subscription = await worker.pushManager.subscribe({ userVisibleOnly: true, applicationServerKey: bytes(key) })
    try {
      await register(request, subscription)
      setActive(true)
    } catch (error) {
      await subscription.unsubscribe().catch(() => {})
      throw error
    }
  }
  return (
    <section className="bb-section">
      <h3>Notifications</h3>
      <p className="bb-muted">
        {install
          ? 'In Safari, choose Share, then Add to Home Screen. Open ByteBite from that icon and sign in to enable alerts.'
          : !supportsPush()
            ? 'This browser cannot receive background alerts. Requests still appear in your sessions.'
            : available === false
              ? 'Background alerts are unavailable on this server.'
              : 'Get a private alert for requests, completions, failures and limits. Session details stay off the lock screen.'}
      </p>
      {(available || active) && (
        <Button type="button" disabled={submit.busy} variant="outline" onClick={() => void submit.run(toggle)}>
          {active ? <BellOff size={16} /> : <BellIcon size={16} />}
          {active ? 'Turn off notifications' : 'Enable notifications'}
        </Button>
      )}
      {submit.error && (
        <p role="alert" className="bb-error">
          {submit.error}
        </p>
      )}
    </section>
  )
}
