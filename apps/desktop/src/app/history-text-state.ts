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
  HistoryCacheLimitError,
  HistoryReadPool,
  HISTORY_CACHE_BYTES,
  historyEncodedBytes,
  historyEncodedTextBytes
} from './history-cache-budget.ts'

const encoder = new TextEncoder()
const decoder = new TextDecoder('utf-8', { fatal: true, ignoreBOM: true })
export const HISTORY_TEXT_BYTES = HISTORY_CACHE_BYTES
const MAX_CHUNK_BYTES = 64 * 1024
// Chunk validation is synchronous. Do not allocate a new UTF-8 copy of every read.
const validationBytes = new Uint8Array(MAX_CHUNK_BYTES)
const EMPTY_CHUNKS: readonly HistoryTextChunk[] = []

type Body = {
  value: HistoryTextValue
  sequence: number
  lifetime: number
  prefixLifetime?: number
  appendFrom?: string
  chunks: HistoryTextChunk[]
  chunksDiscarded?: boolean
}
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
  private replaceBody(id: string, body?: Body, optionalTail = false): void {
    const previous = this.bodies.get(id)
    const charge = {
      bytes: this.charge.bytes - this.bodyBytes(previous) + this.bodyBytes(body),
      entries: this.charge.entries - (previous ? previous.chunks.length + 1 : 0) + (body ? body.chunks.length + 1 : 0)
    }
    // Publish only after admission so reentrant listeners see the matching body and charge.
    try {
      this.budget.replace(this, charge)
    } catch (error) {
      if (!optionalTail || !body || !(error instanceof HistoryCacheLimitError)) throw error
      // The new descriptor is authoritative, but the tail is only an optimization.
      // Retire the old read and let this lease load again or offer its own Retry.
      return this.replaceBody(id, { ...body, prefixLifetime: undefined, chunks: [] })
    }
    if (body) this.bodies.set(id, body)
    else this.bodies.delete(id)
    this.charge = charge
    this.changed(id)
  }
  descriptor(value: HistoryTextValue, sequence: number, livePrefix = false) {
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
    const lifetime = same ? previous.lifetime : ++this.lifetime
    this.replaceBody(value.textRef.id, {
      value,
      sequence,
      lifetime,
      prefixLifetime: (same ? previous.prefixLifetime : undefined) ?? (livePrefix ? lifetime : undefined),
      appendFrom: same ? previous.appendFrom : undefined,
      chunks: same ? previous.chunks : [],
      chunksDiscarded: same ? previous.chunksDiscarded : undefined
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
  livePrefixPending(id: string) {
    return this.bodies.get(id)?.prefixLifetime !== undefined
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
  /** Retire ranges duplicated by a full owner, fencing pending reads. */
  discardChunks(textRef: HistoryTextRef) {
    const body = this.bodies.get(textRef.id)
    if (!body || !sameRef(body.value.textRef, textRef) || (!body.chunks.length && body.prefixLifetime === undefined))
      return
    this.replaceBody(textRef.id, {
      ...body,
      lifetime: ++this.lifetime,
      prefixLifetime: undefined,
      chunks: [],
      chunksDiscarded: true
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
    const prefixLifetime =
      trim === 0n && fragment.byteLength > 0 && update.value.preview.startsWith(previous.value.preview)
        ? previous.prefixLifetime
        : undefined
    const tailKnown =
      previous.value.complete ||
      previous.chunks.some((chunk) => offset(chunk.endByte) === oldLength) ||
      trim >= oldLength
    // During a bounded live-prefix read, keep the appended tail so the read can reach it.
    // A materialized lease applies appends itself after it retires the chunks.
    if (fragment.length && !previous.chunksDiscarded && (tailKnown || prefixLifetime !== undefined)) {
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
    const priorNotification = this.notifyingAppend
    this.notifyingAppend = update
    try {
      const next: Body = {
        value: update.value,
        sequence,
        lifetime: ++this.lifetime,
        prefixLifetime,
        appendFrom: previous.value.textRef.revision,
        chunks,
        chunksDiscarded: previous.chunksDiscarded
      }
      this.replaceBody(textRef.id, next, prefixLifetime !== undefined && chunks.length > 0)
    } finally {
      this.notifyingAppend = priorNotification
    }
    return true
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
    // Keep just the fences and size so a retired body's ranges can be reclaimed.
    const {
      lifetime,
      prefixLifetime,
      value: { byteLength }
    } = body
    const livePrefix = window.kind === 'livePrefix' && prefixLifetime !== undefined
    const generation = this.generation
    const key = JSON.stringify([generation, lifetime, textRef, window])
    const existing = this.pending.get(key)
    if (existing) return existing
    const controller = new AbortController()
    this.waiting.set(controller, textRef.id)
    let release: (() => void) | undefined
    const epoch = this.epoch
    const sessionId = this.sessionId
    const valid = () => {
      const current = this.bodies.get(textRef.id)
      if (!current || this.suspended || generation !== this.generation) return undefined
      if (livePrefix) return current.prefixLifetime === prefixLifetime ? current : undefined
      return current.lifetime === lifetime && sameRef(current.value.textRef, textRef) ? current : undefined
    }
    const promise = this.reads
      .wait(controller.signal)
      .then((acquired) => {
        this.waiting.delete(controller)
        release = acquired
        if (!release || !valid()) return undefined
        return this.readText(sessionId, textRef, window)
      })
      .then((response) => {
        const current = valid()
        if (!response || !current) return false
        const bytes = this.validateChunk(response, byteLength, textRef, epoch, sessionId)
        const chunk = livePrefix ? this.rebasePrefixChunk(response, current) : response
        if (!chunk) return true // A known range already starts at this offset.
        const chunks = current.chunks.filter(
          (entry) => entry.startByte !== chunk.startByte || entry.endByte !== chunk.endByte
        )
        const textBytes = historyEncodedTextBytes(
          chunk.text,
          chunk === response ? bytes : Number(offset(chunk.endByte) - offset(chunk.startByte))
        )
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
  /** Rebase an authenticated old prefix, keeping the separately charged live tail disjoint. */
  private rebasePrefixChunk(chunk: HistoryTextChunk, current: Body): HistoryTextChunk | undefined {
    const start = offset(chunk.startByte)
    const originalEnd = offset(chunk.endByte)
    let end = originalEnd
    for (const known of current.chunks) {
      const boundary = offset(known.startByte)
      if (boundary >= start && boundary < end) end = boundary
    }
    if (end === start) return undefined
    const { textRef, byteLength } = current.value
    if (end === originalEnd && sameRef(chunk.textRef, textRef)) return chunk
    return {
      ...chunk,
      textRef,
      sequence: current.sequence,
      endByte: String(end),
      totalBytes: byteLength,
      // read's UTF-8 validation filled this buffer synchronously.
      text: end === originalEnd ? chunk.text : decoder.decode(validationBytes.subarray(0, Number(end - start))),
      beforeCursor: null,
      afterCursor: null,
      hasLater: end < offset(byteLength)
    }
  }
  private validateChunk(
    chunk: HistoryTextChunk,
    byteLength: string,
    ref: HistoryTextRef,
    epoch: string,
    sessionId: string
  ) {
    if (chunk.epoch !== epoch || chunk.sessionId !== sessionId || !sameRef(chunk.textRef, ref))
      throw new Error('History text response has a different identity')
    const { read, written: bytes } = encoder.encodeInto(chunk.text, validationBytes)
    const start = offset(chunk.startByte)
    const end = offset(chunk.endByte)
    if (
      end < start ||
      end - start !== BigInt(bytes) ||
      read !== chunk.text.length ||
      offset(chunk.totalBytes) !== offset(byteLength) ||
      end > offset(chunk.totalBytes)
    )
      throw new Error('Invalid history text chunk')
    return bytes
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
      this.validateChunk(chunk, current.value.byteLength, textRef, epoch, sessionId)
      return chunk
    } finally {
      this.waiting.delete(controller)
      this.transientPending--
      release?.()
    }
  }
}
