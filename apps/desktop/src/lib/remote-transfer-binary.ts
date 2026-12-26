export function encode(bytes: Uint8Array): string {
  let value = ''
  for (let i = 0; i < bytes.length; i += 8192) {
    value += String.fromCharCode(...bytes.subarray(i, i + 8192))
  }
  return btoa(value)
}

export function decode(value: string, limit: number) {
  if (value.length > Math.ceil(limit / 3) * 4) throw new Error('Data exceeds the transfer limit.')
  const raw = atob(value)
  if (raw.length > limit) throw new Error('Data exceeds the transfer limit.')
  const bytes = new Uint8Array(raw.length)
  for (let index = 0; index < raw.length; index++) bytes[index] = raw.charCodeAt(index)
  return bytes
}

export function message(error: unknown): string {
  return error instanceof Error ? error.message : 'The host could not complete this operation.'
}

export const MAX_FILE = 32 * 1024 * 1024
// One outstanding block per transfer. Base64 expands 48 KiB to 64 KiB.
export const CHUNK = 48 * 1024
export const MAX_TRANSFER_CHUNK = 192 * 1024

export async function digest(bytes: ArrayBuffer) {
  if (!globalThis.crypto?.subtle) throw new Error('This browser needs HTTPS to verify files.')
  const hash = await crypto.subtle.digest('SHA-256', bytes)
  return Array.from(new Uint8Array(hash), (n) => n.toString(16).padStart(2, '0')).join('')
}
