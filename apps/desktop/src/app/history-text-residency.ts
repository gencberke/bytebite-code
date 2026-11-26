import type { HistoryTextChunk, HistoryTextValue } from '../generated/contracts'
import { HISTORY_CACHE_BYTES, HistoryCacheBudget, historyEncodedTextBytes } from './history-cache-budget.ts'
import type { HistoryTextState } from './history-text-state.ts'

export type OrdinaryTextSnapshot = {
  text?: string
  pending: boolean
  error?: string
  revision?: string
  lineage?: number
  sequence?: number
  appendFrom?: string
  outputDroppedBytes?: number
}
export type OrdinaryTextObservation = { view: object; key: string; snapshot: OrdinaryTextSnapshot }
export type AcceptedTextLineage = { view: object; key: string; lineage: number; revision: string; sequence: number }
export type ReadyOrdinaryText = Readonly<{ value: HistoryTextValue; text: string }>
class ReadyTextCandidate implements ReadyOrdinaryText {
  readonly value: HistoryTextValue
  readonly text: string
  readonly #materialized?: Readonly<MaterializedText>
  constructor(value: HistoryTextValue, text: string, materialized: MaterializedText) {
    this.value = Object.freeze({ ...value, textRef: Object.freeze({ ...value.textRef }) })
    this.text = text
    if (!materialized.needsNormalization) this.#materialized = Object.freeze(materialized)
    Object.freeze(this)
  }

  static materialized(candidate: ReadyTextCandidate) {
    return #materialized in candidate ? candidate.#materialized : undefined
  }
}

function sameValue(a: HistoryTextValue, b: HistoryTextValue) {
  return (
    a.textRef.id === b.textRef.id &&
    a.textRef.revision === b.textRef.revision &&
    a.byteLength === b.byteLength &&
    a.preview === b.preview
  )
}

/** Select only observations belonging to the mounted view and requested revision. */
export function selectOrdinaryText(
  view: object,
  value: HistoryTextValue,
  current: OrdinaryTextObservation | undefined,
  accepted: AcceptedTextLineage | undefined,
  enabled: boolean,
  sequence: number
): OrdinaryTextSnapshot {
  if (!enabled) return { pending: false }
  const key = value.textRef.id
  const observed = current?.view === view && current.key === key ? current.snapshot : undefined
  if (!observed) return value.complete ? { text: value.preview, pending: false } : { pending: true }
  const advancedAppend =
    !!observed.text &&
    observed.lineage !== undefined &&
    accepted?.view === view &&
    accepted.key === key &&
    accepted.lineage === observed.lineage &&
    observed.sequence !== undefined &&
    observed.sequence > sequence &&
    accepted.sequence <= sequence &&
    (accepted.revision === value.textRef.revision || observed.appendFrom === value.textRef.revision)
  return observed.revision === value.textRef.revision || advancedAppend ? observed : { pending: true }
}
export type OrdinaryTextLease = {
  read(): OrdinaryTextSnapshot
  markCompleted(): void
  reconcile(value: HistoryTextValue, sequence: number): void
  subscribe(listener: () => void): () => void
  retry(): void
  close(): void
}
type MaterializedText = {
  revision: string
  byteLength: bigint
  encodedBytes: number
  prefix: string
  needsNormalization: boolean
}
type Entry = {
  value: HistoryTextValue
  sequence: number
  users: number
  generation: number
  completed: boolean
  livePrefix: boolean
  snapshot: OrdinaryTextSnapshot
  materialized?: MaterializedText
  construction?: AbortController
  lineage: number
  listeners: Set<() => void>
  unsubscribe: () => void
}
const decoder = new TextDecoder('utf-8', { fatal: true, ignoreBOM: true })
const encoder = new TextEncoder()
const loading: OrdinaryTextSnapshot = { pending: true }
// A 512-byte UTF-8 descriptor preview occupies at most 512 UTF-16 code units.
const MAX_PREVIEW_CODE_UNITS = 512

/** Find a scalar boundary in the removed prefix of an already decoded body. */
function utf16IndexAtByteOffset(text: string, offset: number) {
  let index = 0
  let bytes = 0
  while (bytes < offset && index < text.length) {
    const code = text.codePointAt(index)!
    bytes += code < 0x80 ? 1 : code < 0x800 ? 2 : code < 0x10000 ? 3 : 4
    index += code < 0x10000 ? 1 : 2
  }
  if (bytes !== offset) throw new Error('Invalid history text trim')
  return index
}

/** Mounted ordinary messages share one bounded body and one materialized string. */
export class HistoryTextResidency {
  private entries = new Map<string, Entry>()
  private recentlyClosed?: { value: HistoryTextValue; snapshot: WeakRef<Readonly<OrdinaryTextSnapshot>> }
  private closed = false
  private nextLineage = 0
  private text: HistoryTextState
  private budget: HistoryCacheBudget
  private subscribeText: (id: string, listener: () => void) => () => void
  constructor(
    text: HistoryTextState,
    budget: HistoryCacheBudget,
    subscribeText: (id: string, listener: () => void) => () => void
  ) {
    this.text = text
    this.budget = budget
    this.subscribeText = subscribeText
  }
  private notify(entry: Entry, snapshot: OrdinaryTextSnapshot) {
    entry.snapshot = {
      ...snapshot,
      sequence: entry.sequence,
      appendFrom: this.text.appendFrom(entry.value.textRef.id)
    }
    for (const listener of entry.listeners) listener()
  }
  private releaseMaterialized(entry: Entry) {
    this.budget.replace(entry, { bytes: 0, entries: 0 })
    entry.materialized = undefined
  }
  private invalidate(entry: Entry) {
    entry.generation++
    entry.construction?.abort()
    this.releaseMaterialized(entry)
    this.notify(entry, loading)
  }
  acquire(value: HistoryTextValue, sequence: number, completed = false, livePrefix = false): OrdinaryTextLease {
    if (this.closed) throw new Error('History view is closed')
    const id = value.textRef.id
    let entry = this.entries.get(id)
    if (entry && entry.value.textRef.revision !== value.textRef.revision) {
      // A delayed older descriptor must not replace a newer revision.
      if (entry.sequence > sequence) throw new Error('This message changed. Reload it to continue.')
      this.entries.delete(id)
      this.invalidate(entry)
      entry.unsubscribe()
      this.text.release(entry.value.textRef)
      entry = undefined
    }
    if (!entry) {
      entry = this.create(value, sequence, completed, livePrefix)
      this.start(entry)
    } else {
      if (sequence > entry.sequence) entry.sequence = sequence
      if (completed) this.markCompleted(entry)
    }
    return this.lease(entry)
  }
  private create(value: HistoryTextValue, sequence: number, completed: boolean, livePrefix = false) {
    const id = value.textRef.id
    const entry: Entry = {
      value,
      sequence,
      users: 0,
      generation: 0,
      completed,
      livePrefix,
      snapshot: loading,
      lineage: ++this.nextLineage,
      listeners: new Set(),
      unsubscribe: () => {}
    }
    this.entries.set(id, entry)
    const current = entry
    current.unsubscribe = this.subscribeText(id, () => {
      const descriptor = this.text.current(id)
      if (descriptor?.textRef.revision === current.value.textRef.revision) return
      const matching = !!descriptor && this.text.appendFrom(id) === current.value.textRef.revision
      if (!descriptor) {
        current.lineage = ++this.nextLineage
        this.invalidate(current)
        return
      }
      current.value = descriptor
      current.sequence = this.text.sequenceFor(id) ?? current.sequence
      if (matching && current.snapshot.text !== undefined) {
        current.generation++
        current.construction?.abort()
        try {
          const append = this.text.appendUpdate(id)
          if (append && current.materialized?.revision === append.previousRevision) {
            this.materializeAppend(current, descriptor, append.fragment, append.trimStartBytes, current.materialized)
            return
          }
          if (this.materialize(current, descriptor)) return
          this.notify(current, {
            text: current.snapshot.text,
            pending: false,
            revision: descriptor.textRef.revision,
            lineage: current.lineage
          })
          this.start(current, true)
        } catch (error) {
          this.notify(current, {
            text: current.snapshot.text,
            pending: false,
            error:
              error instanceof Error
                ? error.message
                : typeof error === 'object' && error !== null && 'message' in error
                  ? String(error.message)
                  : String(error),
            revision: descriptor.textRef.revision,
            lineage: current.lineage
          })
        }
      } else if (!matching || !current.snapshot.pending || !this.text.livePrefixPending(id)) {
        current.lineage = ++this.nextLineage
        this.start(current)
      }
    })

    return entry
  }
  /** Capture only an exact, fully materialized revision for a same-scope handoff. */
  ready(value: HistoryTextValue): ReadyOrdinaryText | undefined {
    const text = this.readReady(value)?.text
    const materialized = this.entries.get(value.textRef.id)?.materialized
    return text === undefined || !materialized ? undefined : new ReadyTextCandidate(value, text, materialized)
  }
  /** Rendering an adopted body must not unmount its existing content before lease effects run. */
  readReady(value: HistoryTextValue): Readonly<OrdinaryTextSnapshot> | undefined {
    const entry = this.entries.get(value.textRef.id)
    const current = this.text.current(value.textRef.id)
    const snapshot = entry?.snapshot
    if (
      this.closed ||
      !entry ||
      !current ||
      !sameValue(value, entry.value) ||
      !sameValue(value, current) ||
      entry.materialized?.revision !== value.textRef.revision ||
      snapshot?.pending ||
      snapshot?.error ||
      snapshot?.text === undefined
    )
      return undefined
    return snapshot
  }
  /** Adopt after the prior view releases its budget; caller ensures same epoch and session. */
  adoptReady(value: HistoryTextValue, sequence: number, candidate: ReadyOrdinaryText): boolean {
    if (
      this.closed ||
      !(candidate instanceof ReadyTextCandidate) ||
      this.entries.has(value.textRef.id) ||
      !sameValue(value, candidate.value) ||
      !/^(0|[1-9]\d*)$/.test(value.byteLength)
    )
      return false
    const previous = this.text.current(value.textRef.id)
    if (previous && (!sameValue(previous, value) || (this.text.sequenceFor(value.textRef.id) ?? 0) > sequence))
      return false
    const byteLength = BigInt(value.byteLength)
    const materialized = ReadyTextCandidate.materialized(candidate)
    if (
      byteLength > BigInt(HISTORY_CACHE_BYTES) ||
      (materialized?.byteLength ?? BigInt(encoder.encode(candidate.text).byteLength)) !== byteLength ||
      !(materialized?.prefix ?? candidate.text).startsWith(value.preview)
    )
      return false
    const entry = this.create(value, sequence, false)
    try {
      const accepted = this.chargeMaterialized(
        entry,
        value,
        candidate.text,
        materialized?.encodedBytes,
        materialized?.prefix
      )
      if (!this.text.descriptor(value, sequence)) throw new Error('History text changed')
      entry.materialized = accepted
      this.notify(entry, {
        text: candidate.text,
        pending: false,
        revision: value.textRef.revision,
        lineage: entry.lineage
      })
      return true
    } catch {
      this.entries.delete(value.textRef.id)
      entry.unsubscribe()
      this.releaseMaterialized(entry)
      if (!previous) this.text.release(value.textRef)
      return false
    }
  }
  /** Release a handoff that did not become a mounted lease, even after a matching append advanced it. */
  releaseReady(value: HistoryTextValue) {
    const entry = this.entries.get(value.textRef.id)
    if (!entry || entry.users) return
    this.entries.delete(value.textRef.id)
    entry.unsubscribe()
    this.releaseMaterialized(entry)
    this.text.release(entry.value.textRef)
  }
  private markCompleted(entry: Entry) {
    if (entry.completed) return
    entry.completed = true
    const snapshot = entry.snapshot
    if (
      snapshot.text !== undefined &&
      entry.materialized?.revision === entry.value.textRef.revision &&
      entry.materialized.byteLength === BigInt(entry.value.byteLength)
    )
      this.text.discardChunks(entry.value.textRef)
  }
  private lease(entry: Entry): OrdinaryTextLease {
    entry.users++
    let closed = false
    return {
      read: () => entry.snapshot,
      markCompleted: () => {
        if (!closed && !this.closed && this.entries.get(entry.value.textRef.id) === entry) this.markCompleted(entry)
      },
      reconcile: (value, sequence) => {
        if (closed || this.closed || this.entries.get(entry.value.textRef.id) !== entry) return
        if (value.textRef.id !== entry.value.textRef.id) throw new Error('Text identity changed')
        if (sequence < entry.sequence) return
        if (value.textRef.revision === entry.value.textRef.revision) {
          entry.sequence = Math.max(entry.sequence, sequence)
          return
        }
        if (sequence === entry.sequence) return
        try {
          // The text-state notification advances the existing lease and retires old reads.
          this.text.descriptor(value, sequence)
        } catch (error) {
          entry.generation++
          entry.construction?.abort()
          entry.value = value
          entry.sequence = sequence
          entry.lineage = ++this.nextLineage
          this.releaseMaterialized(entry)
          this.notify(entry, {
            pending: false,
            revision: value.textRef.revision,
            lineage: entry.lineage,
            error:
              error instanceof Error
                ? error.message
                : typeof error === 'object' && error !== null && 'message' in error
                  ? String(error.message)
                  : String(error)
          })
        }
      },
      subscribe: (listener) => {
        entry.listeners.add(listener)
        return () => entry.listeners.delete(listener)
      },
      retry: () => {
        if (!closed && entry.snapshot.error && this.entries.get(entry.value.textRef.id) === entry)
          this.start(entry, entry.snapshot.text !== undefined)
      },
      close: () => {
        if (closed) return
        closed = true
        if (--entry.users) return
        if (this.entries.get(entry.value.textRef.id) === entry) {
          if (
            entry.completed &&
            entry.materialized &&
            !entry.materialized.needsNormalization &&
            typeof WeakRef === 'function'
          ) {
            const snapshot = this.readReady(entry.value)
            if (snapshot) this.recentlyClosed = { value: entry.value, snapshot: new WeakRef(snapshot) }
          }
          this.entries.delete(entry.value.textRef.id)
        }
        entry.generation++
        entry.construction?.abort()
        entry.unsubscribe()
        this.releaseMaterialized(entry)
        entry.snapshot = { pending: false }
        this.text.release(entry.value.textRef)
        entry.listeners.clear()
      }
    }
  }
  private start(entry: Entry, preserve = false) {
    const generation = ++entry.generation
    entry.construction?.abort()
    const controller = preserve ? new AbortController() : undefined
    entry.construction = controller
    if (!preserve) {
      this.releaseMaterialized(entry)
      this.notify(entry, { ...loading, revision: entry.value.textRef.revision, lineage: entry.lineage })
    } else this.notify(entry, { ...entry.snapshot, pending: true, error: undefined })
    void this.load(entry, generation, controller).catch((error: unknown) => {
      if (generation !== entry.generation || this.closed) return
      if (!preserve) this.releaseMaterialized(entry)
      this.notify(entry, {
        text: preserve ? entry.snapshot.text : undefined,
        pending: false,
        error:
          error instanceof Error
            ? error.message
            : typeof error === 'object' && error !== null && 'message' in error
              ? String(error.message)
              : String(error),
        revision: entry.value.textRef.revision,
        lineage: entry.lineage
      })
    })
  }
  private async load(entry: Entry, generation: number, construction?: AbortController) {
    let value = entry.value
    const ref = value.textRef
    const livePrefix = !construction && entry.livePrefix && !entry.completed && !value.complete
    if (!/^(0|[1-9]\d*)$/.test(value.byteLength) || BigInt(value.byteLength) > BigInt(HISTORY_CACHE_BYTES))
      throw new Error('This message exceeds the available history memory.')
    if (!this.text.descriptor(value, entry.sequence, livePrefix))
      throw new Error('This message changed. Reload it to continue.')
    if (construction && !value.complete) {
      const { signal } = construction
      const release = await this.budget.construction.wait(signal)
      if (!release) return
      let buffer: Uint8Array | undefined
      const clearBuffer = () => {
        buffer = undefined
      }
      try {
        if (generation !== entry.generation || this.closed || signal.aborted) return
        // Retire unneeded cached ranges before constructing a replacement.
        this.text.discardChunks(ref)
        if (signal.aborted) return
        const total = Number(BigInt(value.byteLength))
        buffer = new Uint8Array(total)
        // A cancelled transport keeps its admission until it settles. The scratch buffer can go sooner.
        signal.addEventListener('abort', clearBuffer, { once: true })
        const preview = encoder.encode(value.preview)
        buffer.set(preview)
        let covered = preview.byteLength
        while (covered < total) {
          const chunk = await this.text.readTransient(
            ref,
            covered ? { kind: 'around', byteOffset: String(covered) } : { kind: 'head' }
          )
          if (generation !== entry.generation || this.closed || !buffer || !chunk) return
          const start = Number(BigInt(chunk.startByte)),
            end = Number(BigInt(chunk.endByte))
          if (start > covered || end <= covered) throw new Error('The message could not be read completely.')
          buffer.set(encoder.encode(chunk.text).subarray(covered - start), covered)
          covered = end
        }
        const text = decoder.decode(buffer)
        entry.materialized = this.chargeMaterialized(entry, value, text)
        this.notify(entry, { text, pending: false, revision: ref.revision, lineage: entry.lineage })
      } finally {
        signal.removeEventListener('abort', clearBuffer)
        release()
      }
      return
    }
    if (!value.complete) {
      let covered = livePrefix ? BigInt(encoder.encode(value.preview).byteLength) : 0n
      while (covered < BigInt(value.byteLength)) {
        if (generation !== entry.generation || this.closed) return
        const ref = value.textRef
        // Matching appends already move retained chunks to the new revision. Read
        // only a missing range; a token must not reread the complete live body.
        const resident = this.text
          .chunks(ref)
          .find((part) => BigInt(part.startByte) <= covered && BigInt(part.endByte) > covered)
        if (resident) {
          covered = BigInt(resident.endByte)
          continue
        }
        if (
          !(await this.text.request(
            ref,
            livePrefix
              ? { kind: 'livePrefix', byteOffset: String(covered) }
              : covered === 0n
                ? { kind: 'head' }
                : { kind: 'around', byteOffset: String(covered) }
          ))
        )
          return
        if (generation !== entry.generation || this.closed) return
        if (livePrefix) value = entry.value
        const chunks = this.text.chunks(value.textRef)
        const chunk = chunks.find((part) => BigInt(part.startByte) <= covered && BigInt(part.endByte) > covered)
        if (!chunk) throw new Error('The message could not be read completely.')
        covered = BigInt(chunk.endByte)
      }
    }
    if (generation !== entry.generation || this.closed) return
    if (!this.materialize(entry, value)) throw new Error('The message could not be read completely.')
  }
  private chargeMaterialized(
    entry: Entry,
    value: HistoryTextValue,
    text: string,
    encodedBytes = historyEncodedTextBytes(text, Number(value.byteLength)),
    prefix = text.slice(0, MAX_PREVIEW_CODE_UNITS)
  ): MaterializedText {
    const materialized = {
      revision: value.textRef.revision,
      byteLength: BigInt(value.byteLength),
      encodedBytes,
      prefix,
      // A malformed wire preview can introduce a lone surrogate; decoded chunks cannot.
      needsNormalization: /[\uD800-\uDFFF]/u.test(value.preview)
    }
    this.budget.replace(entry, { bytes: encodedBytes, entries: 1 })
    return materialized
  }
  /** Materialize only fully covered cached bytes, without transport or partial Markdown. */
  private materializeAppend(
    entry: Entry,
    value: HistoryTextValue,
    fragment: string,
    trimStartBytes: number,
    materialized: MaterializedText
  ) {
    const previousText = entry.snapshot.text!
    const outputDroppedBytes = this.text.appendUpdate(value.textRef.id)?.outputDroppedBytes ?? undefined
    const added = encoder.encode(fragment)
    let text: string
    if (!materialized.needsNormalization) {
      const previousBytes = Number(materialized.byteLength)
      const trimmedPrevious = Math.min(trimStartBytes, previousBytes)
      const trimmedAll = trimmedPrevious === previousBytes
      const keptAddition = added.subarray(trimStartBytes - trimmedPrevious)
      const addition = decoder.decode(keptAddition)
      const keptFrom = trimmedAll ? previousText.length : utf16IndexAtByteOffset(previousText, trimmedPrevious)
      const keptPrefix = trimmedAll
        ? ''
        : keptFrom
          ? previousText.slice(keptFrom, keptFrom + MAX_PREVIEW_CODE_UNITS)
          : materialized.prefix
      const prefix = keptPrefix + addition.slice(0, MAX_PREVIEW_CODE_UNITS - keptPrefix.length)
      if (
        materialized.byteLength + BigInt(added.byteLength - trimStartBytes) !== BigInt(value.byteLength) ||
        !prefix.startsWith(value.preview)
      )
        throw new Error('Invalid history text append')
      const kept = trimmedAll ? '' : keptFrom ? previousText.slice(keptFrom) : previousText
      text = kept + addition
      // Keep the body's JSON quotes and charge only the bytes removed and added.
      let removed = 2
      if (trimmedAll) removed = materialized.encodedBytes
      else if (keptFrom) removed = historyEncodedTextBytes(previousText.slice(0, keptFrom), trimmedPrevious)
      const encodedBytes =
        materialized.encodedBytes - removed + historyEncodedTextBytes(addition, keptAddition.byteLength)
      entry.materialized = this.chargeMaterialized(entry, value, text, encodedBytes, prefix)
    } else {
      const previous = encoder.encode(previousText)
      const trimmedPrevious = Math.min(trimStartBytes, previous.byteLength)
      const trimmedFragment = Math.max(0, trimStartBytes - previous.byteLength)
      text = decoder.decode(previous.subarray(trimmedPrevious)) + decoder.decode(added.subarray(trimmedFragment))
      if (BigInt(encoder.encode(text).byteLength) !== BigInt(value.byteLength) || !text.startsWith(value.preview))
        throw new Error('Invalid history text append')
      entry.materialized = this.chargeMaterialized(entry, value, text)
    }
    this.text.discardChunks(value.textRef)
    this.notify(entry, {
      text,
      pending: false,
      revision: value.textRef.revision,
      lineage: entry.lineage,
      outputDroppedBytes
    })
  }
  private materialize(entry: Entry, value: HistoryTextValue) {
    const total = BigInt(value.byteLength)
    const outputDroppedBytes = this.text.appendUpdate(value.textRef.id)?.outputDroppedBytes ?? undefined
    const chunks = [...this.text.chunks(value.textRef)].sort((a, b) =>
      Number(BigInt(a.startByte) - BigInt(b.startByte))
    )
    const previewBytes = encoder.encode(value.preview).byteLength
    let covered = BigInt(previewBytes)
    const ranges: { chunk: HistoryTextChunk; skip: number; bytes: number }[] = []
    for (const chunk of chunks) {
      const start = BigInt(chunk.startByte),
        end = BigInt(chunk.endByte)
      if (start > covered) break
      if (end <= covered) continue
      ranges.push({ chunk, skip: Number(covered - start), bytes: Number(end - covered) })
      covered = end
    }
    if (covered !== total) return false
    // The exact materialized body replaces redundant chunks, including for live output.
    this.text.discardChunks(value.textRef)
    const parts = [value.preview]
    let encodedBytes: number | undefined = historyEncodedTextBytes(value.preview, previewBytes)
    for (const { chunk, skip, bytes } of ranges) {
      // Whole chunks already have the desired text. Preserve UTF-8's replacement
      // of malformed surrogates and decode a sliced UTF-8 buffer only on overlap.
      const text = skip
        ? decoder.decode(encoder.encode(chunk.text).subarray(skip))
        : chunk.text.replace(/[\uD800-\uDFFF]/gu, '\uFFFD')
      parts.push(text)
      if (encodedBytes === undefined) continue
      if (skip) {
        encodedBytes += historyEncodedTextBytes(text, bytes) - 2
        continue
      }
      // Each piece contributes its escaped content apart from the enclosing quotes.
      // Fall back to charging the joined body if a whole piece changed or has no charge.
      const cached = text === chunk.text ? this.text.encodedChunkTextBytes(chunk) : undefined
      encodedBytes = cached === undefined ? undefined : encodedBytes + cached - 2
    }
    const text = (entry.completed ? this.reuseClosed(value, parts) : undefined) ?? parts.join('')
    entry.materialized = this.chargeMaterialized(entry, value, text, encodedBytes)
    this.notify(entry, {
      text,
      pending: false,
      revision: value.textRef.revision,
      lineage: entry.lineage,
      outputDroppedBytes
    })
    return true
  }
  /** A reopened body still reads its ranges. Reuse storage only for exactly matching text. */
  private reuseClosed(value: HistoryTextValue, parts: string[]) {
    const recent = this.recentlyClosed
    if (recent?.value.textRef.id !== value.textRef.id) return undefined
    this.recentlyClosed = undefined
    if (!sameValue(value, recent.value)) return undefined
    const text = recent.snapshot.deref()?.text
    if (text === undefined) return undefined
    let offset = 0
    for (const part of parts) {
      if (!text.startsWith(part, offset)) return undefined
      offset += part.length
    }
    return offset === text.length ? text : undefined
  }
  close() {
    if (this.closed) return
    this.closed = true
    this.recentlyClosed = undefined
    for (const entry of this.entries.values()) {
      entry.generation++
      entry.construction?.abort()
      entry.listeners.clear()
      entry.unsubscribe()
      this.releaseMaterialized(entry)
      this.notify(entry, { pending: false })
      this.text.release(entry.value.textRef)
    }
    this.entries.clear()
  }
}
