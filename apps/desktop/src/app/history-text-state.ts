import type {
  EngineUpdate,
  HistoryTextChunk,
  HistoryTextRef,
  HistoryTextValue,
  HistoryTextWindow
} from '../generated/contracts'
import {
  HistoryCacheBudget,
  type HistoryCacheCost,
  HistoryReadPool,
  HISTORY_CACHE_BYTES,
  HISTORY_CACHE_ENTRIES,
  historyEncodedBytes,
  historyEncodedTextBytes
} from './history-cache-budget.ts'

const encoder = new TextEncoder()
const decoder = new TextDecoder('utf-8', { fatal: true, ignoreBOM: true })
export const HISTORY_TEXT_BYTES = HISTORY_CACHE_BYTES
export const HISTORY_TEXT_ENTRIES = HISTORY_CACHE_ENTRIES
const MAX_CHUNK_BYTES = 64 * 1024
// Chunk validation is synchronous. Do not allocate a new UTF-8 copy of every read.
const validationBytes = new Uint8Array(MAX_CHUNK_BYTES)
const EMPTY_CHUNKS: readonly HistoryTextChunk[] = []

type Body = {
  value: HistoryTextValue
  sequence: number
  lifetime: number
  retentionRevision: number
  appendFrom?: string
  chunks: HistoryTextChunk[]
  retained?: RetainedTextRange[]
}
export type RetainedTextRange = { textRef: HistoryTextRef; startByte: string; endByte: string }
type ReadText = (sessionId: string, textRef: HistoryTextRef, window: HistoryTextWindow) => Promise<HistoryTextChunk>

function offset(value: string) {
  if (!/^(0|[1-9][0-9]*)$/.test(value)) throw new Error('Invalid history byte offset')
  return BigInt(value)
}
function sameRef(a: HistoryTextRef, b: HistoryTextRef) {
  return a.id === b.id && a.revision === b.revision
}
function validateDescriptor(value: HistoryTextValue) {
  const bytes = encoder.encode(value.preview).byteLength
  const length = offset(value.byteLength)
  if (bytes > 512 || BigInt(bytes) > length || (value.complete && BigInt(bytes) !== length))
    throw new Error('Invalid history text descriptor')
}
/**
 * One selected view's versioned text ranges. The viewport explicitly retains its
 * visible/overscan ranges, including its reading anchor; everything else is released.
 * This owns raw text only, not Markdown parsing or a complete-message accumulator.
 */
export class HistoryTextState {
  private bodies = new Map<string, Body>()
  private charge: HistoryCacheCost = { bytes: 0, entries: 0 }
  private pending = new Map<string, Promise<boolean>>()
  private transientPending = 0
  private waiting = new Map<AbortController, string>()
  private generation = 0
  private suspended = false
  private lifetime = 0
  private epoch: string
  private sessionId: string
  private readText: ReadText
  private changed: (id?: string) => void
  private budget: HistoryCacheBudget
  private reads: HistoryReadPool
  private notifyingAppend?: Extract<EngineUpdate, { kind: 'contentAppended' }>
  // Descriptors/chunks are replaced, never mutated. Weak keys do not retain evicted text.
  private sizes = new WeakMap<HistoryTextValue | HistoryTextChunk, number>()
  private chunkTextSizes = new WeakMap<HistoryTextChunk, number>()

  constructor(
    epoch: string,
    sessionId: string,
    readText: ReadText,
    changed: (id?: string) => void = () => {},
    budget = new HistoryCacheBudget(),
    reads = new HistoryReadPool()
  ) {
    this.epoch = epoch
    this.sessionId = sessionId
    this.readText = readText
    this.changed = changed
    this.budget = budget
    this.reads = reads
  }
  reset(epoch: string, sessionId: string) {
    for (const controller of this.waiting.keys()) controller.abort()
    this.waiting.clear()
    this.generation++
    this.suspended = false
    this.epoch = epoch
    this.sessionId = sessionId
    this.bodies.clear()
    this.charge = { bytes: 0, entries: 0 }
    this.budget.replace(this, this.charge)
    // Old requests still count against concurrency until their promises settle.
    this.changed()
  }
  /** Freeze a stale display at a gap while its replacement loads around the anchor. */
  suspend() {
    for (const controller of this.waiting.keys()) controller.abort()
    this.waiting.clear()
    this.generation++
    this.suspended = true
  }
  usage() {
    return { ...this.charge, pending: this.pending.size + this.transientPending }
  }
  private encodedSize(value: HistoryTextValue | HistoryTextChunk) {
    let size = this.sizes.get(value)
    if (size === undefined) {
      size = historyEncodedBytes(value)
      this.sizes.set(value, size)
    }
    return size
  }
  private accountChunk(chunk: HistoryTextChunk, textBytes: number) {
    this.sizes.set(chunk, historyEncodedBytes({ ...chunk, text: '' }) + textBytes - 2)
    this.chunkTextSizes.set(chunk, textBytes)
    return chunk
  }
  private bodyBytes(body: Body | undefined) {
    if (!body) return 0
    let bytes = this.encodedSize(body.value)
    for (const chunk of body.chunks) bytes += this.encodedSize(chunk)
    return bytes
  }
  private replaceBody(id: string, body?: Body) {
    const previous = this.bodies.get(id)
    const charge = {
      bytes: this.charge.bytes - this.bodyBytes(previous) + this.bodyBytes(body),
      entries: this.charge.entries - (previous ? previous.chunks.length + 1 : 0) + (body ? body.chunks.length + 1 : 0)
    }
    // Publish only after admission so reentrant listeners see the matching body and charge.
    this.budget.replace(this, charge)
    if (body) this.bodies.set(id, body)
    else this.bodies.delete(id)
    this.charge = charge
    this.changed(id)
  }
  descriptor(value: HistoryTextValue, sequence: number) {
    if (this.suspended) return false
    const previous = this.bodies.get(value.textRef.id)
    if (previous && previous.sequence > sequence) return false
    validateDescriptor(value)
    const same = previous && sameRef(previous.value.textRef, value.textRef)
    if (previous && !same) {
      for (const [controller, id] of this.waiting) {
        if (id === value.textRef.id) {
          controller.abort()
          this.waiting.delete(controller)
        }
      }
    }
    this.replaceBody(value.textRef.id, {
      value,
      sequence,
      lifetime: same ? previous.lifetime : ++this.lifetime,
      retentionRevision: same ? previous.retentionRevision : 0,
      appendFrom: same ? previous.appendFrom : undefined,
      chunks: same ? previous.chunks : [],
      retained: same ? previous.retained : undefined
    })
    return true
  }
  /** Metadata updates replace only text already retained by the visible view. */
  refresh(value: HistoryTextValue, sequence: number) {
    return this.bodies.has(value.textRef.id) && this.descriptor(value, sequence)
  }
  current(id: string): HistoryTextValue | undefined {
    return this.bodies.get(id)?.value
  }
  /** Only a validated append carries this predecessor; replacement has none. */
  appendFrom(id: string) {
    return this.bodies.get(id)?.appendFrom
  }
  /** Available only during the synchronous notification for a validated append. */
  appendUpdate(id: string) {
    return this.notifyingAppend?.value.textRef.id === id ? this.notifyingAppend : undefined
  }
  sequenceFor(id: string) {
    return this.bodies.get(id)?.sequence
  }
  chunks(textRef: HistoryTextRef): readonly HistoryTextChunk[] {
    const body = this.bodies.get(textRef.id)
    return body && sameRef(body.value.textRef, textRef) ? body.chunks : EMPTY_CHUNKS
  }
  /** JSON string charge for the full text of a validated chunk. */
  encodedChunkTextBytes(chunk: HistoryTextChunk) {
    return this.chunkTextSizes.get(chunk)
  }
  /** Retire ranges duplicated by a full owner, preserving explicitly retained ranges. */
  discardChunks(textRef: HistoryTextRef) {
    const body = this.bodies.get(textRef.id)
    if (!body || !sameRef(body.value.textRef, textRef) || !body.chunks.length) return
    const chunks = body.retained
      ? body.chunks.filter((chunk) =>
          body.retained!.some(
            (range) =>
              offset(chunk.endByte) > offset(range.startByte) && offset(chunk.startByte) < offset(range.endByte)
          )
        )
      : []
    if (chunks.length === body.chunks.length) return
    this.replaceBody(textRef.id, {
      ...body,
      lifetime: ++this.lifetime,
      retentionRevision: body.retentionRevision + 1,
      chunks,
      retained: body.retained ?? []
    })
  }
  /** Release only this revision; other mounted text bodies stay resident. */
  release(textRef: HistoryTextRef) {
    const body = this.bodies.get(textRef.id)
    if (!body || !sameRef(body.value.textRef, textRef)) return
    for (const [controller, id] of this.waiting) {
      if (id === textRef.id) {
        controller.abort()
        this.waiting.delete(controller)
      }
    }
    this.replaceBody(textRef.id)
  }
  /** A separate retained raw range continues to own its body after a lease ends. */
  releaseOrdinary(textRef: HistoryTextRef) {
    const body = this.bodies.get(textRef.id)
    if (body && sameRef(body.value.textRef, textRef) && body.retained?.length) return
    this.release(textRef)
  }
  /** Keep only known ranges across a matching append/trim; unloaded text stays unloaded. */
  append(update: Extract<EngineUpdate, { kind: 'contentAppended' }>, sequence: number) {
    if (this.suspended || update.sessionId !== this.sessionId) return false
    const previous = this.bodies.get(update.value.textRef.id)
    if (!previous || previous.sequence >= sequence) return false
    validateDescriptor(update.value)
    if (previous.value.textRef.revision !== update.previousRevision) return this.descriptor(update.value, sequence)
    const fragment = encoder.encode(update.fragment)
    const oldLength = offset(previous.value.byteLength)
    const total = offset(update.value.byteLength)
    if (!Number.isInteger(update.trimStartBytes) || update.trimStartBytes < 0 || update.trimStartBytes > 0xffffffff)
      throw new Error('Invalid history text trim')
    const trim = BigInt(update.trimStartBytes)
    if (
      fragment.byteLength > MAX_CHUNK_BYTES ||
      trim > oldLength + BigInt(fragment.byteLength) ||
      total !== oldLength + BigInt(fragment.byteLength) - trim
    )
      throw new Error('Invalid history text append')
    const textRef = update.value.textRef
    const range = (text: string, start: bigint, end: bigint, textBytes: number): HistoryTextChunk =>
      this.accountChunk(
        {
          epoch: this.epoch,
          sequence,
          sessionId: this.sessionId,
          textRef,
          startByte: String(start),
          endByte: String(end),
          totalBytes: String(total),
          text,
          // Old opaque cursors bind the previous revision. Consumers can read around offsets.
          beforeCursor: null,
          afterCursor: null,
          hasEarlier: start > 0n,
          hasLater: end < total
        },
        textBytes
      )
    const chunks: HistoryTextChunk[] = []
    for (const chunk of previous.chunks) {
      const start = offset(chunk.startByte)
      const end = offset(chunk.endByte)
      if (end <= trim) continue
      // A validated intact range already owns its text and exact JSON charge.
      // Only a trim through this range needs a new UTF-8 slice.
      const cached = this.chunkTextSizes.get(chunk)
      if (start >= trim && cached !== undefined) {
        chunks.push(range(chunk.text, start - trim, end - trim, cached))
      } else {
        const bytes = encoder.encode(chunk.text)
        const kept = start < trim ? bytes.subarray(Number(trim - start)) : bytes
        const text = decoder.decode(kept)
        chunks.push(
          range(text, start > trim ? start - trim : 0n, end - trim, historyEncodedTextBytes(text, kept.length))
        )
      }
    }
    const followsTail = !previous.retained || previous.retained.some((entry) => offset(entry.endByte) >= oldLength)
    const tailKnown =
      previous.value.complete ||
      previous.chunks.some((chunk) => offset(chunk.endByte) === oldLength) ||
      trim >= oldLength
    if (fragment.length && followsTail && tailKnown) {
      const start = oldLength > trim ? oldLength - trim : 0n
      const kept = trim > oldLength ? fragment.subarray(Number(trim - oldLength)) : fragment
      const text = decoder.decode(kept)
      const textBytes = historyEncodedTextBytes(text, kept.length)
      const last = chunks.findLastIndex(
        (chunk) => offset(chunk.endByte) === start && total - offset(chunk.startByte) <= BigInt(MAX_CHUNK_BYTES)
      )
      if (last >= 0) {
        const chunk = chunks[last]!
        chunks[last] = range(
          chunk.text + text,
          offset(chunk.startByte),
          total,
          this.chunkTextSizes.get(chunk)! + textBytes - 2
        )
      } else chunks.push(range(text, start, total, textBytes))
    }
    const retained = previous.retained
      ?.filter((entry) => offset(entry.endByte) > trim)
      .map((entry) => ({
        textRef,
        startByte: String(offset(entry.startByte) > trim ? offset(entry.startByte) - trim : 0n),
        endByte: String(offset(entry.endByte) >= oldLength ? total : offset(entry.endByte) - trim)
      }))
    const priorNotification = this.notifyingAppend
    this.notifyingAppend = update
    try {
      this.replaceBody(textRef.id, {
        value: update.value,
        sequence,
        lifetime: ++this.lifetime,
        retentionRevision: previous.retentionRevision + 1,
        appendFrom: previous.value.textRef.revision,
        chunks,
        retained
      })
    } finally {
      this.notifyingAppend = priorNotification
    }
    return true
  }
  retain(ranges: RetainedTextRange[]) {
    if (ranges.length > HISTORY_TEXT_ENTRIES) throw new Error('Too many retained history ranges')
    const next = new Map<string, Body>()
    for (const range of ranges) {
      const start = offset(range.startByte)
      const end = offset(range.endByte)
      if (end < start) throw new Error('Invalid retained history range')
      const body = this.bodies.get(range.textRef.id)
      if (!body || !sameRef(body.value.textRef, range.textRef)) continue
      const kept = next.get(range.textRef.id)?.chunks ?? []
      for (const chunk of body.chunks) {
        if (offset(chunk.endByte) > start && offset(chunk.startByte) < end && !kept.includes(chunk)) kept.push(chunk)
      }
      next.set(range.textRef.id, {
        ...body,
        chunks: kept,
        retentionRevision: body.retentionRevision + 1,
        retained: [...(next.get(range.textRef.id)?.retained ?? []), range]
      })
    }
    const charge = { bytes: 0, entries: 0 }
    for (const body of next.values()) {
      charge.bytes += this.bodyBytes(body)
      charge.entries += body.chunks.length + 1
    }
    this.budget.replace(this, charge)
    this.bodies = next
    this.charge = charge
    this.changed()
  }
  /** Return only a fully covered, bounded raw range; missing content is not empty. */
  text(textRef: HistoryTextRef, startByte: string, endByte: string): string | undefined {
    const start = offset(startByte)
    const end = offset(endByte)
    if (end < start || end - start > BigInt(MAX_CHUNK_BYTES)) throw new Error('Invalid history text range')
    const body = this.bodies.get(textRef.id)
    if (!body || !sameRef(body.value.textRef, textRef) || end > offset(body.value.byteLength)) return undefined
    const parts = [
      { start: 0n, bytes: encoder.encode(body.value.preview) },
      ...body.chunks.map((chunk) => ({ start: offset(chunk.startByte), bytes: encoder.encode(chunk.text) }))
    ].sort((a, b) => (a.start < b.start ? -1 : a.start > b.start ? 1 : 0))
    const result = new Uint8Array(Number(end - start))
    let cursor = start
    for (const part of parts) {
      if (part.start > cursor) break
      const partEnd = part.start + BigInt(part.bytes.byteLength)
      if (partEnd <= cursor) continue
      const through = partEnd < end ? partEnd : end
      result.set(part.bytes.subarray(Number(cursor - part.start), Number(through - part.start)), Number(cursor - start))
      cursor = through
      if (cursor === end) return decoder.decode(result)
    }
    return start === end ? '' : undefined
  }
  request(textRef: HistoryTextRef, window: HistoryTextWindow): Promise<boolean> {
    if (this.suspended) return Promise.reject(new Error('History text requires resynchronization'))
    const body = this.bodies.get(textRef.id)
    if (!body || !sameRef(body.value.textRef, textRef)) return Promise.resolve(false)
    // A pending read keeps only the fence, so an evicted body's ranges can be reclaimed.
    const { lifetime, retentionRevision } = body
    const generation = this.generation
    const key = JSON.stringify([generation, lifetime, textRef, window])
    const existing = this.pending.get(key)
    if (existing) return existing
    const controller = new AbortController()
    this.waiting.set(controller, textRef.id)
    let release: (() => void) | undefined
    const epoch = this.epoch
    const sessionId = this.sessionId
    const promise = this.reads
      .wait(controller.signal)
      .then((acquired) => {
        this.waiting.delete(controller)
        release = acquired
        const current = this.bodies.get(textRef.id)
        if (
          !release ||
          this.suspended ||
          generation !== this.generation ||
          !current ||
          current.lifetime !== lifetime ||
          !sameRef(current.value.textRef, textRef)
        )
          return undefined
        return this.readText(sessionId, textRef, window)
      })
      .then((chunk) => {
        const current = this.bodies.get(textRef.id)
        if (
          !chunk ||
          generation !== this.generation ||
          !current ||
          current.lifetime !== lifetime ||
          !sameRef(current.value.textRef, textRef)
        )
          return false
        const { bytes, start, end } = this.validateChunk(chunk, current, textRef, epoch, sessionId)
        if (
          current.retentionRevision !== retentionRevision &&
          current.retained &&
          !current.retained.some((range) =>
            bytes
              ? end > offset(range.startByte) && start < offset(range.endByte)
              : start >= offset(range.startByte) && end <= offset(range.endByte)
          )
        )
          return false
        const chunks = current.chunks.filter(
          (entry) => entry.startByte !== chunk.startByte || entry.endByte !== chunk.endByte
        )
        const textBytes = historyEncodedTextBytes(chunk.text, bytes)
        this.accountChunk(chunk, textBytes)
        // A malformed wire string is normalized by the existing UTF-8 slice path on append.
        if (/[\uD800-\uDFFF]/u.test(chunk.text)) this.chunkTextSizes.delete(chunk)
        chunks.push(chunk)
        this.replaceBody(textRef.id, { ...current, chunks })
        return true
      })
      .finally(() => {
        this.waiting.delete(controller)
        this.pending.delete(key)
        release?.()
      })
    this.pending.set(key, promise)
    return promise
  }
  private validateChunk(chunk: HistoryTextChunk, body: Body, ref: HistoryTextRef, epoch: string, sessionId: string) {
    if (chunk.epoch !== epoch || chunk.sessionId !== sessionId || !sameRef(chunk.textRef, ref))
      throw new Error('History text response has a different identity')
    const { read, written: bytes } = encoder.encodeInto(chunk.text, validationBytes)
    const start = offset(chunk.startByte)
    const end = offset(chunk.endByte)
    if (
      end < start ||
      end - start !== BigInt(bytes) ||
      read !== chunk.text.length ||
      offset(chunk.totalBytes) !== offset(body.value.byteLength) ||
      end > offset(chunk.totalBytes)
    )
      throw new Error('Invalid history text chunk')
    return { bytes, start, end }
  }
  private bodyLifetime(textRef: HistoryTextRef) {
    const body = this.bodies.get(textRef.id)
    if (body && sameRef(body.value.textRef, textRef)) return body.lifetime
  }
  /** A bounded construction read shares admission and revision fences, but does not retain the chunk. */
  async readTransient(textRef: HistoryTextRef, window: HistoryTextWindow): Promise<HistoryTextChunk | undefined> {
    if (this.suspended) throw new Error('History text requires resynchronization')
    const lifetime = this.bodyLifetime(textRef)
    if (lifetime === undefined) return undefined
    const generation = this.generation,
      epoch = this.epoch,
      sessionId = this.sessionId,
      controller = new AbortController()
    this.waiting.set(controller, textRef.id)
    this.transientPending++
    let release: (() => void) | undefined
    try {
      release = await this.reads.wait(controller.signal)
      this.waiting.delete(controller)
      const valid = () => {
        const current = this.bodies.get(textRef.id)
        return !this.suspended &&
          generation === this.generation &&
          current &&
          current.lifetime === lifetime &&
          sameRef(current.value.textRef, textRef)
          ? current
          : undefined
      }
      if (!release || !valid()) return undefined
      const chunk = await this.readText(sessionId, textRef, window)
      const current = valid()
      if (!current) return undefined
      this.validateChunk(chunk, current, textRef, epoch, sessionId)
      return chunk
    } finally {
      this.waiting.delete(controller)
      this.transientPending--
      release?.()
    }
  }
}
