import { invoke } from '@tauri-apps/api/core'

const limit = 32 * 1024 * 1024

// One binary request keeps the verified bytes together with the name suggestion.
// The save dialog and its destination stay on the native side.
export async function saveRemoteDownload(name: string, blob: Blob): Promise<void> {
  if (blob.size > limit) throw new Error('Remote downloads are limited to 32 MiB.')
  const encoded = new TextEncoder().encode(name.length <= 255 ? name : '')
  const suggestion = encoded.length <= 255 ? encoded : new Uint8Array()
  const body = new Blob([new Uint8Array([suggestion.length]), suggestion, blob])
  try {
    await invoke<void>('save_remote_download', await body.arrayBuffer())
  } catch (error) {
    throw new Error(typeof error === 'string' ? error : 'Could not save the download.')
  }
}
