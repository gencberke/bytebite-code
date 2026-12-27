import type { AttachmentDrops, AttachmentTarget, NativeAttachmentSource } from '../app-source/attachment-source'
import { RealAttachments } from '../real-source/attachment-source.ts'

const MiB = 1024 * 1024

// Match attachment_content::prepare before claiming a native drop or uploading bytes.
function nameIssue(name: string) {
  if (/^\p{White_Space}*$/u.test(name) || /[\\/\p{Cc}]/u.test(name) || new TextEncoder().encode(name).length > 255)
    return 'Choose a file with a valid name.'
}

async function unavailable(): Promise<never> {
  throw new Error('Open saved attachments on the host computer.')
}

/** Match the host's short preview without reading an entire document or decoding binary data as text. */
async function textPreview(file: File) {
  const head = new Uint8Array(await file.slice(0, 8192).arrayBuffer())
  if (head.includes(0)) return {}
  try {
    const text = new TextDecoder('utf-8', { fatal: true }).decode(head, { stream: head.length < file.size })
    return { text: Array.from(text).slice(0, 2048).join('') }
  } catch {
    return {}
  }
}

/** One grant owns one set of unsent files. Only Send can take the originals out of the composer. */
export function createMessageAttachments(drops?: AttachmentDrops): {
  source: NativeAttachmentSource
  files(ids: string[], sessionId: string | null): File[]
  close(): void
} {
  let cancelPicker: (() => void) | undefined
  const source = new RealAttachments(
    {
      pick: () =>
        new Promise<{ files: File[] }>((resolve, reject) => {
          cancelPicker?.()
          const input = document.createElement('input')
          input.type = 'file'
          input.multiple = true
          input.hidden = true
          const release = () => {
            input.onchange = input.oncancel = null
            input.remove()
            cancelPicker = undefined
          }
          const finish = (files: File[]) => {
            release()
            resolve({ files })
          }
          cancelPicker = input.oncancel = () => finish([])
          input.onchange = () => finish(Array.from(input.files ?? []))
          try {
            document.body.append(input)
            input.click()
          } catch (error) {
            release()
            reject(error)
          }
        }),
      // Browser drops and pastes already supply Files through AttachmentIntake.
      listenDrag: drops?.listenDrag ?? (async () => () => {}),
      localFiles: {
        takeDrop: drops
          ? async (id, index, name, current) => {
              const issue = nameIssue(name)
              if (issue) throw new Error(issue)
              const remaining = 80 * MiB - current.reduce((sum, item) => sum + item.size, 0)
              const bytes = await drops.take(id, index, remaining)
              const image = /\.(png|jpe?g|gif|webp)$/i.exec(name)?.[1]?.toLowerCase()
              const type = image ? 'image/' + (image === 'jpg' ? 'jpeg' : image) : ''
              return new File([bytes], name, { type })
            }
          : undefined,
        validate(files, current) {
          if (current.length + files.length > 100) return 'A message can contain up to 100 attachments.'
          let size = current.reduce((sum, item) => sum + item.size, 0)
          for (const file of files) {
            const issue = nameIssue(file.name)
            if (issue) return issue
            if (!file.size) return 'Choose a file that is not empty.'
            if (file.size > 50 * MiB) return 'Choose a file up to 50 MiB.'
            size += file.size
            if (size > 80 * MiB) return 'A message can contain up to 80 MiB of attachments.'
          }
        },
        async prepare(id, file) {
          return {
            id,
            name: file.name,
            mimeType: file.type,
            sizeBytes: file.size,
            kind: /^image\/(?:png|jpeg|gif|webp)$/.test(file.type) ? 'image' : 'file'
          }
        },
        textPreview
      },
      prepare: unavailable,
      remove: async () => {},
      readDraft: unavailable,
      listSent: unavailable,
      readMessage: unavailable,
      readQueue: unavailable
    },
    () => crypto.randomUUID()
  )
  return {
    source,
    files(ids, sessionId) {
      const target: AttachmentTarget =
        sessionId === null ? { kind: 'draft', id: 'new' } : { kind: 'session', id: sessionId }
      if (new Set(ids).size !== ids.length) throw new Error('An attachment was included more than once.')
      return ids.map((id) => {
        const file = source.preparedFile(target, id)
        if (!file) throw new Error('Attachments changed. Reattach the files before sending.')
        return file
      })
    },
    close() {
      cancelPicker?.()
      source.close()
    }
  }
}
