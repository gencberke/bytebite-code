import { attachmentTargetKey } from '../app-source/attachment-source.ts'
import type {
  AttachmentDragEvent,
  AttachmentIntakeResult,
  AttachmentOrigin,
  AttachmentPreviewTarget,
  AttachmentSample,
  AttachmentState,
  AttachmentTarget,
  DraftAttachment,
  NativeAttachmentSource,
  PreparedNativeSend
} from '../app-source/attachment-source'
import type { MessageAttachment, MessageAttachmentContent, MessageAttachmentInput } from '../generated/contracts'
import { ConcurrencyLimit } from '../lib/concurrency-limit.ts'
import { fileNameOf } from '../lib/path-names.ts'
import { browserThumbnails, type AttachmentThumbnails } from './attachment-thumbnail.ts'

type IntakeFile =
  | { kind: 'selectedPath'; path: string }
  | { kind: 'file'; file: File }
  | { kind: 'saved'; itemId: string; attachment: MessageAttachment }
type IntakeRecord = {
  target: AttachmentTarget
  input: IntakeFile | { kind: 'drop'; dragId: number; index: number; name: string }
  view: DraftAttachment
  prepared?: MessageAttachment
  task?: Promise<void>
  body?: AbortController
  /** A ready image asks for its thumbnail once; a failed attempt keeps the icon. */
  thumbnailRequested?: boolean
  previewUrl?: string
}
type Port = {
  pick(): Promise<string[] | { files: File[] }>
  /** A browser keeps selected Files here until Send, without preparing a second copy over IPC. */
  localFiles?: {
    takeDrop?(id: number, index: number, name: string, current: DraftAttachment[]): Promise<File>
    validate(files: File[], current: DraftAttachment[]): string | undefined
    prepare(id: string, file: File): Promise<MessageAttachment>
    textPreview(file: File): Promise<AttachmentSample>
  }
  listenDrag(listener: (event: AttachmentDragEvent) => void): Promise<() => void>
  prepare(draftSessionId: string | null, input: MessageAttachmentInput): Promise<MessageAttachment>
  remove(draftSessionId: string | null, attachmentId: string): Promise<void>
  readDraft(draftSessionId: string | null, attachmentId: string): Promise<MessageAttachmentContent>
  listSent: NativeAttachmentSource['listSent']
  readMessage(sessionId: string, itemId: string, attachmentId: string): Promise<MessageAttachmentContent>
  readQueue(sessionId: string, queuedMessageId: string, attachmentId: string): Promise<MessageAttachmentContent>
}

const fileLimit = 50 * 1024 * 1024
const savedThumbnailLimit = 200
const maxAttachments = 100
const owner = (target: AttachmentTarget) => (target.kind === 'session' ? target.id : null)
const errorText = (error: unknown) =>
  error instanceof Error ? error.message : typeof error === 'string' ? error : 'The attachment could not be prepared.'

const savedInput = (itemId: string, attachmentId: string) => ({ kind: 'savedMessage' as const, itemId, attachmentId })

async function inputFor(input: IntakeFile, signal?: AbortSignal): Promise<MessageAttachmentInput | undefined> {
  // Native picker/drop paths are one-use selection grants. Arbitrary paths are never read here.
  if (input.kind === 'selectedPath') return input
  if (input.kind === 'saved') return savedInput(input.itemId, input.attachment.id)
  const file = input.file
  if (file.size > fileLimit) throw new Error('Choose a file up to 50 MiB.')
  const bytes = new Uint8Array(await file.arrayBuffer())
  if (signal?.aborted) return
  // WebViews with native base64 support can skip the full binary string.
  if ('toBase64' in bytes && typeof bytes.toBase64 === 'function')
    return { kind: 'bytes', name: file.name, dataBase64: bytes.toBase64() }
  let binary = ''
  for (let offset = 0; offset < bytes.length; offset += 0x8000)
    binary += String.fromCharCode(...bytes.subarray(offset, offset + 0x8000))
  return { kind: 'bytes', name: file.name, dataBase64: btoa(binary) }
}

export function attachmentPreview(content: MessageAttachmentContent): AttachmentSample {
  if (content.attachment.kind === 'image' && /^image\/(?:png|jpeg|gif|webp)$/.test(content.attachment.mimeType))
    return { imageDataUrl: `data:${content.attachment.mimeType};base64,${content.dataBase64}` }
  return { text: content.textPreview ?? undefined }
}

/** The renderer tracks per-draft intent; the host owns original bytes and every attachment claim. */
export class RealAttachments implements NativeAttachmentSource {
  private state: AttachmentState = { drafts: {} }
  private readonly records = new Map<string, IntakeRecord>()
  private readonly listeners = new Set<() => void>()
  private closed = false
  private readonly port: Port
  private readonly commandId: () => string
  private readonly thumbnails: AttachmentThumbnails
  /** Saved images' thumbnails by attachment id, oldest first; a few kilobytes each. */
  private readonly saved = new Map<string, { url?: string }>()
  /** Thumbnails are made one at a time, so a large paste decodes one prepared image at once. */
  private thumbnailQueue = Promise.resolve()
  // The host prepares one file at a time. Allow one more to encode while it works, across all
  // drafts. Paths need their one-use grant immediately and never send a body from this window.
  private readonly fileBodies: ConcurrencyLimit

  constructor(port: Port, commandId: () => string, thumbnails: AttachmentThumbnails = browserThumbnails) {
    this.port = port
    // Each dropped file reserves its actual size before the next one reads the remaining budget.
    this.fileBodies = new ConcurrencyLimit(port.localFiles ? 1 : 2)
    this.commandId = commandId
    this.thumbnails = thumbnails
  }

  read = () => this.state
  subscribe = (listener: () => void) => {
    if (!this.closed) this.listeners.add(listener)
    return () => this.listeners.delete(listener)
  }
  listenDrag = (listener: (event: AttachmentDragEvent) => void) => this.port.listenDrag(listener)
  draft = (target: AttachmentTarget) => this.state.drafts[attachmentTargetKey(target)] ?? []

  async pick(target: AttachmentTarget, isCurrent: () => boolean) {
    if (this.closed) return { ids: [] }
    const picked = await this.port.pick()
    if (this.closed || !isCurrent()) return { ids: [] }
    return Array.isArray(picked) ? this.paths(target, 'select', picked) : this.files(target, 'select', picked.files)
  }

  paths(target: AttachmentTarget, origin: 'select' | 'drop', paths: string[], dragId?: number) {
    if (this.port.localFiles) {
      if (origin !== 'drop' || dragId === undefined || !this.port.localFiles.takeDrop)
        return { ids: [], reason: 'Use Attach to choose files from this device.' }
      return this.intake(
        target,
        origin,
        paths.map((name, index) => ({ kind: 'drop', dragId, index, name }))
      )
    }
    return this.intake(
      target,
      origin,
      [...new Set(paths)].map((path) => ({ kind: 'selectedPath', path }))
    )
  }

  files(target: AttachmentTarget, origin: AttachmentOrigin, files: File[]) {
    const reason = this.port.localFiles?.validate(files, this.draft(target))
    if (reason) return { ids: [], reason }
    return this.intake(
      target,
      origin,
      files.map((file) => ({ kind: 'file', file }))
    )
  }

  private intake(
    target: AttachmentTarget,
    origin: AttachmentOrigin,
    inputs: IntakeRecord['input'][]
  ): AttachmentIntakeResult {
    if (this.closed) return { ids: [] }
    const ids: string[] = []
    const slots = Math.max(0, maxAttachments - this.draft(target).length)
    for (const input of inputs.slice(0, slots)) {
      const id = this.commandId()
      const file = input.kind === 'file' ? input.file : undefined
      const saved = input.kind === 'saved' ? input.attachment : undefined
      const name =
        input.kind === 'selectedPath'
          ? fileNameOf(input.path)
          : input.kind === 'drop'
            ? input.name
            : (saved ?? file)!.name
      const record: IntakeRecord = {
        target: { ...target },
        input,
        view: {
          id,
          origin,
          name,
          size: saved?.sizeBytes ?? file?.size ?? 0,
          type: saved?.mimeType ?? file?.type ?? '',
          kind: saved?.kind === 'image' || file?.type.startsWith('image/') ? 'image' : 'file',
          status: 'preparing'
        }
      }
      this.records.set(id, record)
      record.task = this.prepare(record)
      ids.push(id)
    }
    if (ids.length) this.publish(target)
    return { ids, reason: inputs.length > slots ? 'A message can contain up to 100 attachments.' : undefined }
  }

  private prepare(record: IntakeRecord, saved?: MessageAttachmentInput) {
    if (saved || (record.input.kind !== 'file' && record.input.kind !== 'drop')) return this.prepareInput(record, saved)
    record.body = new AbortController()
    return this.fileBodies.run(() => this.prepareInput(record), record.body.signal)
  }

  private async prepareInput(record: IntakeRecord, saved?: MessageAttachmentInput) {
    const id = record.view.id
    try {
      if (record.input.kind === 'drop') {
        const local = this.port.localFiles
        if (!local?.takeDrop) throw new Error('Use Attach to choose files from this device.')
        const { dragId, index, name } = record.input
        const file = await local.takeDrop(dragId, index, name, this.draft(record.target))
        if (this.records.get(id) !== record || this.closed) return
        // Another selection or paste may have filled the draft during the native read.
        const error = local.validate(
          [file],
          this.draft(record.target).filter((item) => item.id !== id)
        )
        if (error) throw new Error(error)
        record.input = { kind: 'file', file }
      }
      let prepared: MessageAttachment
      if (!saved && record.input.kind === 'file' && this.port.localFiles) {
        prepared = await this.port.localFiles.prepare(id, record.input.file)
      } else {
        const input = saved ?? (await inputFor(record.input, record.body?.signal))
        if (!input || this.records.get(id) !== record || this.closed) return
        prepared = await this.port.prepare(owner(record.target), input)
      }
      if (this.records.get(id) !== record || this.closed) {
        await this.port.remove(owner(record.target), prepared.id)
        return
      }
      record.prepared = prepared
      record.view = {
        ...record.view,
        name: prepared.name,
        type: prepared.mimeType,
        size: prepared.sizeBytes,
        kind: prepared.kind === 'image' ? 'image' : 'file',
        status: 'ready',
        error: undefined
      }
    } catch (error) {
      if (this.records.get(id) !== record || this.closed) return
      record.view = { ...record.view, status: 'error', error: errorText(error) }
    }
    this.publish(record.target)
    if (record.view.status === 'ready' && record.view.kind === 'image') this.requestThumbnail(record)
  }

  /**
   * The thumbnail follows readiness and never gates it: Send waits only for preparation, and a
   * thumbnail that cannot be made leaves the image's icon in place.
   */
  private requestThumbnail(record: IntakeRecord) {
    if (record.thumbnailRequested) return
    record.thumbnailRequested = true
    this.thumbnailQueue = this.thumbnailQueue.then(() => this.makeThumbnail(record)).catch(() => undefined)
  }

  private async makeThumbnail(record: IntakeRecord) {
    const prepared = record.prepared
    const current = () => !this.closed && this.records.get(record.view.id) === record
    if (!prepared || !current()) return
    // A pasted or dropped File is the prepared image when the engine kept its size and type;
    // only another image is read back, and it decodes from its data URL in the image pipeline.
    const file = record.input.kind === 'file' ? record.input.file : undefined
    let url: string
    try {
      let image: Blob | string
      if (file && file.size === prepared.sizeBytes && file.type === prepared.mimeType) image = file
      else {
        const content = await this.port.readDraft(owner(record.target), prepared.id)
        if (!current()) return
        image = `data:${content.attachment.mimeType};base64,${content.dataBase64}`
      }
      url = await this.thumbnails.create(image)
    } catch {
      return
    }
    if (!current()) {
      this.thumbnails.revoke(url)
      return
    }
    record.view = { ...record.view, thumbnailUrl: url }
    this.publish(record.target)
  }

  /** The tile is gone (removed, sent or closed), so its picture is released. */
  private release(record: IntakeRecord) {
    record.body?.abort()
    if (record.view.thumbnailUrl) this.thumbnails.revoke(record.view.thumbnailUrl)
    if (record.previewUrl) URL.revokeObjectURL(record.previewUrl)
  }

  async retry(target: AttachmentTarget, id: string, isCurrent: () => boolean) {
    const record = this.owned(target, id)
    if (!record || record.view.status !== 'error') return
    let replacement: File | undefined
    if (record.input.kind === 'selectedPath') {
      // Recovery never reopens an expired path grant. The user chooses the same file afresh.
      const paths = await this.port.pick()
      if (!Array.isArray(paths) || !paths.includes(record.input.path)) return
    } else if (record.input.kind === 'drop') {
      // The native handle was consumed even when the read failed. Ask for a fresh selection.
      const picked = await this.port.pick()
      if (Array.isArray(picked) || !picked.files.length) return
      if (picked.files.length !== 1 || picked.files[0]?.name !== record.input.name)
        throw new Error('Choose the same file to retry this attachment.')
      replacement = picked.files[0]
    }
    if (this.closed || !isCurrent() || this.owned(target, id) !== record || record.view.status !== 'error') return
    if (replacement) {
      const error = this.port.localFiles?.validate(
        [replacement],
        this.draft(target).filter((item) => item.id !== id)
      )
      if (error) throw new Error(error)
      record.input = { kind: 'file', file: replacement }
      record.view = { ...record.view, size: replacement.size }
    }
    record.view = { ...record.view, status: 'preparing', error: undefined }
    record.task = this.prepare(record)
    this.publish(target)
  }

  async remove(target: AttachmentTarget, id: string) {
    const record = this.owned(target, id)
    if (!record) return
    if (record.prepared) await this.port.remove(owner(target), record.prepared.id)
    if (this.records.get(id) !== record) return
    this.records.delete(id)
    this.release(record)
    this.publish(target)
  }

  removeSession(sessionId: string) {
    const target = { kind: 'session' as const, id: sessionId }
    this.consume(
      target,
      this.draft(target).map((attachment) => attachment.id)
    )
  }

  /** Returns only a live, prepared browser File owned by this exact composer. */
  preparedFile(target: AttachmentTarget, id: string) {
    const record = this.owned(target, id)
    return this.port.localFiles && record?.prepared?.id === id && record.input.kind === 'file'
      ? record.input.file
      : undefined
  }

  /** Wait only for the captured inputs. New choices cannot silently join this Send. */
  async prepareSend(target: AttachmentTarget, clientIds: string[]): Promise<PreparedNativeSend> {
    const captured = clientIds.map((id) => this.owned(target, id))
    await Promise.all(captured.map((record) => record?.task))
    const attachmentIds: string[] = []
    for (const [index, record] of captured.entries()) {
      if (this.closed || !record || this.owned(target, clientIds[index]!) !== record)
        return { ready: false, reason: 'Attachments changed before this message could be sent.' }
      if (!record.prepared) return { ready: false, reason: 'Retry or remove attachments that could not be prepared.' }
      attachmentIds.push(record.prepared.id)
    }
    return { ready: true, attachmentIds, clientIds }
  }

  async restoreForkFiles(target: AttachmentTarget, ids: string[], itemId: string) {
    // A remote send uploaded a copy. The original Files still belong to this draft.
    if (this.port.localFiles) return
    for (const id of ids) {
      const record = this.owned(target, id)
      if (!record?.prepared) continue
      const attachmentId = record.prepared.id
      record.prepared = undefined
      record.task = this.prepare(record, savedInput(itemId, attachmentId))
      await record.task
    }
  }

  restoreSent(sessionId: string, itemId: string, attachments: MessageAttachment[]) {
    this.intake(
      { kind: 'session', id: sessionId },
      'select',
      attachments.map((attachment) => ({ kind: 'saved', itemId, attachment }))
    )
  }

  async copySent(sessionId: string, itemId: string, attachments: MessageAttachment[]) {
    const copies: string[] = []
    try {
      for (const { id } of attachments) copies.push((await this.port.prepare(sessionId, savedInput(itemId, id))).id)
    } catch (error) {
      await this.discardCopies(sessionId, copies)
      throw error
    }
    return copies
  }

  async discardCopies(sessionId: string, attachmentIds: string[]) {
    // Startup reclaims a copy that could not be removed now.
    for (const id of attachmentIds) await this.port.remove(sessionId, id).catch(() => undefined)
  }

  /** A positive receipt transfers ownership to the engine. It now serves the queue or history. */
  consume(target: AttachmentTarget, clientIds: string[]) {
    for (const id of clientIds) {
      const record = this.owned(target, id)
      if (!record) continue
      this.records.delete(id)
      this.release(record)
    }
    this.publish(target)
  }

  listSent = (sessionId: string, offset: number) => this.port.listSent(sessionId, offset)

  preview = async (source: AttachmentPreviewTarget): Promise<AttachmentSample> => {
    let content: MessageAttachmentContent
    switch (source.kind) {
      case 'draft': {
        const record = this.owned(source.target, source.attachmentId)
        if (!record?.prepared) throw new Error('The draft attachment is not ready.')
        if (this.port.localFiles && record.input.kind === 'file') {
          const file = record.input.file
          if (record.prepared.kind !== 'image') return this.port.localFiles.textPreview(file)
          record.previewUrl ??= URL.createObjectURL(file)
          return { imageDataUrl: record.previewUrl }
        }
        content = await this.port.readDraft(owner(source.target), record.prepared.id)
        break
      }
      case 'message':
        content = await this.port.readMessage(source.sessionId, source.itemId, source.attachmentId)
        break
      case 'queue':
        content = await this.port.readQueue(source.sessionId, source.queuedMessageId, source.attachmentId)
        break
    }
    return attachmentPreview(content)
  }

  savedThumbnail = (source: Extract<AttachmentPreviewTarget, { kind: 'queue' }>) => {
    const id = source.attachmentId
    const known = this.saved.get(id)
    if (known || this.closed) return known?.url
    const entry: { url?: string } = {}
    this.saved.set(id, entry)
    // The oldest thumbnails go when many saved images have been shown in this run.
    for (const [oldId, old] of this.saved) {
      if (this.saved.size <= savedThumbnailLimit) break
      this.saved.delete(oldId)
      if (old.url) this.thumbnails.revoke(old.url)
    }
    const current = () => !this.closed && this.saved.get(id) === entry
    this.requestSavedThumbnail(source, current, (url) => {
      entry.url = url
      this.state = { ...this.state }
      for (const listener of this.listeners) listener()
    })
    return undefined
  }

  messageThumbnail: NativeAttachmentSource['messageThumbnail'] = (source, show) => {
    let active = true
    let thumbnail: string | undefined
    this.requestSavedThumbnail(
      source,
      () => active && !this.closed,
      (url) => {
        thumbnail = url
        show(url)
      }
    )
    return () => {
      active = false
      if (thumbnail) this.thumbnails.revoke(thumbnail)
    }
  }

  private requestSavedThumbnail(
    source: Exclude<AttachmentPreviewTarget, { kind: 'draft' }>,
    current: () => boolean,
    show: (url: string) => void
  ) {
    this.thumbnailQueue = this.thumbnailQueue
      .then(async () => {
        if (!current()) return
        const { imageDataUrl } = await this.preview(source)
        if (!imageDataUrl || !current()) return
        const url = await this.thumbnails.create(imageDataUrl, source.kind === 'message' ? 'message' : 'square')
        if (current()) show(url)
        else this.thumbnails.revoke(url)
      })
      .catch(() => undefined)
  }

  private owned(target: AttachmentTarget, id: string) {
    const record = this.records.get(id)
    return record && attachmentTargetKey(record.target) === attachmentTargetKey(target) ? record : undefined
  }

  private publish(target: AttachmentTarget) {
    if (this.closed) return
    const key = attachmentTargetKey(target)
    const drafts = { ...this.state.drafts }
    const items = [...this.records.values()].filter((record) => attachmentTargetKey(record.target) === key)
    if (items.length) drafts[key] = items.map(({ view }) => view)
    else delete drafts[key]
    this.state = { ...this.state, drafts }
    for (const listener of this.listeners) listener()
  }

  close() {
    this.closed = true
    for (const record of this.records.values()) this.release(record)
    this.records.clear()
    this.state = { drafts: {} }
    for (const entry of this.saved.values()) if (entry.url) this.thumbnails.revoke(entry.url)
    this.saved.clear()
    this.listeners.clear()
  }
}
