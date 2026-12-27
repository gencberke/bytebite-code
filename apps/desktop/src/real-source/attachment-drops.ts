import { invoke } from '@tauri-apps/api/core'
import { listen } from '@tauri-apps/api/event'
import type { AttachmentDragEvent, AttachmentDrops } from '../app-source/attachment-source'
import { fileNameOf } from '../lib/path-names.ts'

export const desktopAttachmentDrops: AttachmentDrops = {
  listenDrag: (listener) =>
    listen<AttachmentDragEvent>('message-attachment-drop', ({ payload }) => {
      listener(payload.kind === 'drop' ? { ...payload, paths: payload.paths.map(fileNameOf) } : payload)
    }),
  take: (dragId, index, remainingBytes) =>
    invoke<ArrayBuffer>('take_dropped_attachment', { dragId, index, remainingBytes })
}
