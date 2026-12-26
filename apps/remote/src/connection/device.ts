import init, { Identity } from '../bridge/protocol.js'
import type { RemoteDeviceKind } from '../contracts'

type SavedDevice = {
  accountId: string
  label: string
  id: string
  key: CryptoKey
  iv: Uint8Array<ArrayBuffer>
  sealed: ArrayBuffer
}
export type Device = {
  accountId: string
  id: string
  label: string
  identity: Identity
  /** Sent once, with the sign-in that adds this device. */
  kind?: RemoteDeviceKind
}

const agent = globalThis.navigator?.userAgent ?? ''
export function thisDevice(): { label: string; kind: RemoteDeviceKind } {
  if (/iPhone/i.test(agent)) return { label: 'iPhone', kind: 'phone' }
  // iPadOS asks for desktop pages, so Safari there calls itself a Mac.
  if (/iPad/i.test(agent) || (/Macintosh/i.test(agent) && navigator.maxTouchPoints > 1))
    return { label: 'iPad', kind: 'tablet' }
  if (/Android/i.test(agent))
    return /Mobile/i.test(agent)
      ? { label: 'Android phone', kind: 'phone' }
      : { label: 'Android tablet', kind: 'tablet' }
  return { label: 'Web browser', kind: 'browser' }
}

export class ConnectionModuleError extends Error {
  constructor() {
    super('Could not load the secure connection module. Check your connection and try again.')
  }
}

let initialized: ReturnType<typeof init> | undefined
function initialize() {
  if (!initialized) {
    const controller = new AbortController()
    const timer = setTimeout(() => controller.abort(), 30000)
    // Use the same Vite asset as the generated loader, with a bounded fetch.
    const request = new Request(new URL('../bridge/protocol_bg.wasm', import.meta.url), {
      signal: controller.signal,
      mode: 'same-origin',
      credentials: 'omit',
      redirect: 'error'
    })
    initialized = init({ module_or_path: request })
      .catch(() => {
        initialized = undefined
        throw new ConnectionModuleError()
      })
      .finally(() => clearTimeout(timer))
  }
  return initialized
}

const unavailable = 'Secure device storage is unavailable. Allow site data in this browser and try again.'

function openStore(): Promise<IDBDatabase> {
  return new Promise((resolve, reject) => {
    const open = indexedDB.open('bytebite.remote.device', 1)
    open.onupgradeneeded = () => open.result.createObjectStore('devices')
    open.onerror = () => reject(new Error(unavailable))
    open.onsuccess = () => resolve(open.result)
  })
}

async function stored<T>(mode: IDBTransactionMode, run: (s: IDBObjectStore) => IDBRequest<T>): Promise<T> {
  const db = await openStore()
  try {
    return await new Promise((resolve, reject) => {
      const tx = db.transaction('devices', mode)
      const result = run(tx.objectStore('devices'))
      tx.oncomplete = () => resolve(result.result)
      tx.onabort = () => reject(new Error(unavailable))
    })
  } finally {
    db.close()
  }
}

function binding(account: string, device: string) {
  return new TextEncoder().encode(['ByteBite device v1', location.origin, account, device].join('\n'))
}

export async function restoreDevice(): Promise<Device | null> {
  const saved = await stored<SavedDevice | undefined>('readonly', (s) => s.get('active'))
  if (!saved) return null
  await initialize()
  const { accountId, label, id } = saved
  const bytes = new Uint8Array(
    await crypto.subtle.decrypt(
      {
        name: 'AES-GCM',
        iv: saved.iv,
        additionalData: binding(accountId, id)
      },
      saved.key,
      saved.sealed
    )
  )
  try {
    const identity = new Identity(bytes)
    if (identity.id() !== id) throw new Error('The saved device identity changed.')
    return { accountId, label, id, identity }
  } finally {
    bytes.fill(0)
  }
}

// An origin-bound non-extractable wrapping key protects the seed at rest.
// A compromised browser or origin can still use the device while it is enrolled.
export async function prepareDevice() {
  await initialize()
  try {
    const key = await crypto.subtle.generateKey({ name: 'AES-GCM', length: 256 }, false, ['encrypt', 'decrypt'])
    // Check CryptoKey structured cloning before creating a server account.
    await stored('readwrite', (s) => s.put(key, 'pending'))
    await stored('readwrite', (s) => s.delete('pending'))
    return key
  } catch {
    throw new Error(unavailable)
  }
}

export async function createDevice(key: CryptoKey, accountId: string, label: string) {
  const bytes = crypto.getRandomValues(new Uint8Array(32))
  const iv = crypto.getRandomValues(new Uint8Array(12))
  try {
    const identity = new Identity(bytes)
    const id = identity.id()
    const sealed = await crypto.subtle.encrypt(
      { name: 'AES-GCM', iv, additionalData: binding(accountId, id) },
      key,
      bytes
    )
    const device: Device = { identity, id, accountId, label, kind: thisDevice().kind }
    const record: SavedDevice = { key, iv, sealed, accountId, label, id }
    return { device, save: () => stored('readwrite', (s) => s.put(record, 'active')) }
  } finally {
    bytes.fill(0)
  }
}

export async function eraseDevice() {
  await stored('readwrite', (s) => s.clear())
  for (const area of ['localStorage', 'sessionStorage'] as const) {
    try {
      const storage = window[area]
      for (const key of Object.keys(storage)) if (key.startsWith('bytebite.remote.')) storage.removeItem(key)
    } catch {
      /* Storage can be disabled independently of IndexedDB. */
    }
  }
}
