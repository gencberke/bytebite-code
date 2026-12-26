import type { ToolProps, ToolReply } from './tool-actions'
import { decode, encode, CHUNK, MAX_TRANSFER_CHUNK, MAX_FILE, digest } from '@/lib/remote-transfer-binary'

export type Ticket = { transferId: string; upload: boolean }
export type Progress = Extract<ToolReply, { kind: 'transfer' }> & Ticket
type Outcome = { path: string; blob?: Blob }

export function ticketKey({ peer, sessionId }: ToolProps) {
  return (
    'bytebite.remote.transfer.' + JSON.stringify([peer.accountId, peer.deviceId, peer.hostId, peer.grantId, sessionId])
  )
}

export function restore(key: string): Ticket | null {
  try {
    const value = JSON.parse(sessionStorage.getItem(key) || 'null')
    if (typeof value?.transferId === 'string' && typeof value.upload === 'boolean') {
      return { transferId: value.transferId, upload: value.upload }
    }
  } catch {
    /* Storage may be unavailable in a private tab. */
  }
  return null
}

export function remember(key: string, ticket: Ticket | null) {
  try {
    if (ticket) sessionStorage.setItem(key, JSON.stringify({ transferId: ticket.transferId, upload: ticket.upload }))
    else sessionStorage.removeItem(key)
  } catch {
    /* The mounted view can still resume in memory. */
  }
}

function progress(reply: ToolReply, upload: boolean): Progress {
  if (
    reply.kind !== 'transfer' ||
    !Number.isSafeInteger(reply.size) ||
    reply.size < 0 ||
    reply.size > MAX_FILE ||
    !Number.isSafeInteger(reply.offset) ||
    reply.offset < 0 ||
    reply.offset > reply.size ||
    !reply.path ||
    !/^[a-f0-9]{64}$/.test(reply.sha256)
  ) {
    throw new Error('Invalid transfer information from the host.')
  }
  return { ...reply, upload }
}

export class Transfer {
  private readonly props: ToolProps
  private readonly report: (item: Progress) => void
  private readonly signal: AbortSignal
  private readonly replace: (path: string, size: number) => Promise<boolean>
  private readonly phase: (message: string) => void

  constructor(
    props: ToolProps,
    signal: AbortSignal,
    report: (item: Progress) => void,
    phase: (name: string) => void,
    replace: (path: string, size: number) => Promise<boolean>
  ) {
    this.replace = replace
    this.props = props
    this.signal = signal
    this.report = report
    this.phase = phase
  }

  private check() {
    if (this.signal.aborted) throw new DOMException('Transfer paused', 'AbortError')
  }

  private async call(call: Parameters<ToolProps['peer']['io']>[0]) {
    this.check()
    const reply = await this.props.peer.io(call)
    if (
      this.signal.aborted &&
      reply.kind === 'transfer' &&
      (call.kind === 'uploadStart' || call.kind === 'downloadStart')
    ) {
      // No resume ticket has been handed to the view. Release only this
      // just-created host allocation, through the original bound peer.
      void this.props.peer
        .io({
          kind: 'transferCancel',
          sessionId: this.props.sessionId,
          transferId: reply.transferId,
          upload: call.kind === 'uploadStart'
        })
        .catch(() => {})
    }
    this.check()
    return reply
  }

  async status(ticket: Ticket) {
    const item = progress(
      await this.call({
        kind: 'transferStatus',
        sessionId: this.props.sessionId,
        transferId: ticket.transferId,
        upload: ticket.upload
      }),
      ticket.upload
    )
    if (item.transferId !== ticket.transferId) throw new Error('Transfer identity changed.')
    return item
  }

  private async resume(previous: Progress) {
    const next = await this.status(previous)
    if (next.path !== previous.path || next.size !== previous.size || next.sha256 !== previous.sha256) {
      throw new Error('The file changed. Cancel and start a new transfer.')
    }
    return next
  }

  async upload(file: File, path: string, previous?: Progress): Promise<Outcome | null> {
    const { sessionId } = this.props
    if (file.size > MAX_FILE) throw new Error('Choose a file up to 32 MiB.')
    this.phase('Verifying file')
    const buffer = await file.arrayBuffer()
    this.check()
    const sha256 = await digest(buffer)
    this.check()
    let item: Progress
    if (previous) {
      item = await this.resume(previous)
      if (!item.upload || item.path !== path || item.size !== file.size || item.sha256 !== sha256) {
        throw new Error('Select the original file. Its size and SHA-256 must match the paused upload.')
      }
    } else {
      const info = await this.call({ kind: 'fileInspect', sessionId, path })
      if (info.kind !== 'file') throw new Error('Cannot verify this destination.')
      if (info.version !== null && !(await this.replace(path, info.size))) return null
      item = progress(
        await this.call({
          kind: 'uploadStart',
          sessionId,
          path,
          size: file.size,
          sha256,
          expectedVersion: info.version
        }),
        true
      )
      if (item.path !== path || item.offset !== 0 || item.size !== file.size || item.sha256 !== sha256) {
        throw new Error('Upload destination changed.')
      }
    }
    this.report(item)
    this.phase('Uploading')
    const { transferId } = item
    // Probe the link again after a resume. Never pipeline unacknowledged writes.
    let chunkSize = CHUNK
    let acknowledged = 0
    while (item.offset < item.size) {
      const end = Math.min(item.offset + chunkSize, item.size)
      const data = encode(new Uint8Array(buffer, item.offset, end - item.offset))
      const started = performance.now()
      const next = progress(
        await this.call({ kind: 'uploadChunk', sessionId, transferId, offset: item.offset, data }),
        true
      )
      if (
        next.transferId !== transferId ||
        next.path !== path ||
        next.offset !== end ||
        next.sha256 !== sha256 ||
        next.size !== file.size
      )
        throw new Error('Upload position changed.')
      acknowledged++
      if (item.size >= 1024 * 1024 && acknowledged >= 2) {
        const elapsed = performance.now() - started
        if (elapsed < 400) chunkSize = Math.min(MAX_TRANSFER_CHUNK, chunkSize + CHUNK)
        else if (elapsed > 600) chunkSize = Math.max(CHUNK, Math.floor(chunkSize / (2 * CHUNK)) * CHUNK)
      }
      item = next
      this.report(item)
    }
    this.phase('Committing')
    const saved = await this.call({ kind: 'uploadCommit', sessionId, transferId })
    if (saved.kind !== 'ok') throw new Error('Upload not confirmed. Check the destination before retrying.')
    return { path }
  }

  async download(path: string, partial: Uint8Array<ArrayBuffer> | null, previous?: Progress): Promise<Outcome> {
    const { sessionId } = this.props
    let item = previous
      ? await this.resume(previous)
      : progress(await this.call({ kind: 'downloadStart', sessionId, path }), false)
    if (item.path !== path || item.upload) throw new Error('Download source changed.')
    const { transferId, size, sha256 } = item
    const data = partial ?? new Uint8Array(size)
    if (data.length !== size) throw new Error('Download size changed.')
    // A lost response may have advanced the host beyond bytes held locally.
    // If a page was reloaded, ask for all bytes from the same verified snapshot.
    let offset = partial && previous ? Math.min(previous.offset, item.offset) : 0
    this.bytes = data
    this.report({ ...item, offset })
    this.phase('Downloading')
    while (offset < size) {
      const result = await this.call({ kind: 'downloadChunk', sessionId, transferId, offset })
      if (result.kind !== 'chunk' || result.offset !== offset || result.nextOffset > size) {
        throw new Error('Download position changed.')
      }
      const chunk = decode(result.data, MAX_TRANSFER_CHUNK)
      if (!chunk.length || result.nextOffset !== offset + chunk.length) throw new Error('Incomplete download.')
      data.set(chunk, offset)
      offset = result.nextOffset
      item = { ...item, offset }
      this.report(item)
    }
    this.phase('Verifying file')
    if ((await digest(data.buffer)) !== sha256) throw new Error('Verification failed. No file was saved.')
    this.check()
    // Discard the read-only snapshot. A dropped acknowledgement cannot
    // invalidate local bytes already verified against the original digest.
    void this.props.peer.io({ kind: 'transferCancel', sessionId, transferId, upload: false }).catch(() => {})
    return { path, blob: new Blob([data], { type: 'application/octet-stream' }) }
  }

  bytes: Uint8Array<ArrayBuffer> | null = null
}
