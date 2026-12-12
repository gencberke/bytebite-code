import { useCallback, useEffect, useLayoutEffect, useMemo, useRef, useState } from 'react'
import type { HistoryTextValue } from '../generated/contracts'
import type { SessionHistoryState } from './session-history-state'
import { selectOrdinaryText } from './history-text-residency'
import type {
  AcceptedTextLineage,
  OrdinaryTextLease,
  OrdinaryTextObservation,
  OrdinaryTextSnapshot,
  ReadyOrdinaryText
} from './history-text-residency'

function readyRevision(snapshot: OrdinaryTextSnapshot) {
  return snapshot.text !== undefined && !snapshot.pending && !snapshot.error ? snapshot.revision : undefined
}

/** Ordinary messages render only complete values; nested large-body UX remains separate. */
export function useHistoryText(
  view: SessionHistoryState,
  value: HistoryTextValue,
  sequence: number,
  enabled = true,
  {
    completed = false,
    deferAppend = false,
    live = false,
    livePrefix = false
  }: { completed?: boolean; deferAppend?: boolean; live?: boolean; livePrefix?: boolean } = {}
) {
  const key = value.textRef.id
  const inline = enabled && value.complete
  // A live inline body already has every byte. Keep that prefix across the first
  // paged revision, where further appends could invalidate an initial text read.
  const retained = enabled && (live || !value.complete)
  type MountedLease = { view: SessionHistoryState; key: string; lease: OrdinaryTextLease }
  const [current, setCurrent] = useState<OrdinaryTextObservation | MountedLease>()
  const [attempt, setAttempt] = useState(0)
  const leaseRef = useRef<MountedLease | undefined>(undefined)
  const accepted = useRef<AcceptedTextLineage | undefined>(undefined)
  const deferAppendRef = useRef(deferAppend)
  deferAppendRef.current = deferAppend
  const retry = useCallback(() => {
    if (leaseRef.current?.view === view && leaseRef.current.key === key) leaseRef.current.lease.retry()
    else setAttempt((value) => value + 1)
  }, [view, key])
  // A message moved to another slot (a settled Turn's answer) mounts again, and the old
  // lease closes before this one acquires. Layout effects run before that close, so capture
  // the ready body here and adopt it below instead of reading it again.
  const handoff = useRef<ReadyOrdinaryText | undefined>(undefined)
  useLayoutEffect(() => {
    handoff.current = enabled && !value.complete ? view.ordinaryText.ready(value) : undefined
  }, [view, key, enabled, value.complete, attempt])
  useEffect(() => {
    const ready = handoff.current
    handoff.current = undefined
    if (!retained) return
    let lease: OrdinaryTextLease
    try {
      if (ready) view.ordinaryText.adoptReady(value, sequence, ready)
      lease = view.ordinaryText.acquire(value, sequence, completed, livePrefix)
    } catch (error) {
      setCurrent({
        view,
        key,
        snapshot: {
          pending: false,
          error:
            error instanceof Error
              ? error.message
              : typeof error === 'object' && error !== null && 'message' in error
                ? String(error.message)
                : String(error),
          revision: value.textRef.revision
        }
      })
      return
    }
    leaseRef.current = { view, key, lease }
    let previousReady = readyRevision(lease.read())
    const update = () => {
      const next = lease.read()
      const nextReady = readyRevision(next)
      const liveAppend = nextReady !== undefined && previousReady !== undefined && next.appendFrom === previousReady
      previousReady = nextReady
      // The row scheduler publishes the descriptor and reads the advanced lease together.
      // Hydration, replacement and errors still wake immediately.
      if (deferAppendRef.current && liveAppend) return
      setCurrent({ view, key, lease })
    }
    const unsubscribe = lease.subscribe(update)
    setCurrent({ view, key, lease })
    return () => {
      unsubscribe()
      if (leaseRef.current?.lease === lease) leaseRef.current = undefined
      lease.close()
      setCurrent(undefined)
    }
  }, [view, key, retained, attempt])
  const matching = current?.view === view && current.key === key
  const seeded = enabled && !inline && !matching ? view.ordinaryText.readReady(value) : undefined
  const observation = seeded
    ? { view, key, snapshot: seeded }
    : current && 'lease' in current
      ? { view: current.view, key: current.key, snapshot: current.lease.read() }
      : current
  const observed = observation?.view === view && observation.key === key ? observation.snapshot : undefined
  useLayoutEffect(() => {
    if (
      retained &&
      observed?.text !== undefined &&
      observed.revision === value.textRef.revision &&
      observed.lineage !== undefined
    )
      accepted.current = {
        view,
        key,
        lineage: observed.lineage,
        revision: observed.revision,
        sequence: observed.sequence ?? sequence
      }
  }, [
    view,
    retained,
    key,
    observed?.lineage,
    observed?.revision,
    observed?.text,
    observed?.sequence,
    value.textRef.revision,
    sequence
  ])
  useLayoutEffect(() => {
    if (retained && leaseRef.current?.view === view && leaseRef.current.key === key)
      leaseRef.current.lease.reconcile(value, sequence)
  }, [view, key, retained, value.textRef.revision, sequence, observed?.revision])
  useLayoutEffect(() => {
    if (completed && !inline && leaseRef.current?.view === view && leaseRef.current.key === key)
      leaseRef.current.lease.markCompleted()
  }, [view, key, completed, inline])
  const snapshot: OrdinaryTextSnapshot = inline
    ? { text: value.preview, pending: false }
    : selectOrdinaryText(view, value, observation, accepted.current, enabled, sequence)
  // A ready append can reach the body before its animation-frame-paced row descriptor.
  const advancedOutputDroppedBytes =
    snapshot.revision !== value.textRef.revision ? snapshot.outputDroppedBytes : undefined
  return useMemo(
    () => ({
      text: snapshot.text,
      pending: snapshot.pending,
      error: snapshot.error,
      advancedOutputDroppedBytes,
      retry
    }),
    [snapshot.text, snapshot.pending, snapshot.error, advancedOutputDroppedBytes, retry]
  )
}

/** Keep a mounted assistant message in place while its replacement is being fetched. */
export function useHoldReply(
  history: SessionHistoryState,
  value: HistoryTextValue,
  ready: boolean,
  livePrefix: boolean,
  covered: boolean
) {
  // Let the mounted reply keep its own reveal position while Settings covers it.
  // Only an inline body may outlive its lease on dismissal. Never cache a second body.
  const shown = useRef<{ history: SessionHistoryState; id: string; inline: boolean }>(undefined)
  const id = value.textRef.id
  useLayoutEffect(() => {
    if (!covered && ready) shown.current = livePrefix ? { history, id, inline: value.complete } : undefined
    else if (shown.current?.history !== history || shown.current.id !== id || (!covered && !shown.current.inline))
      shown.current = undefined
  }, [covered, ready, livePrefix, history, id, value.complete])
  const previous = shown.current
  return previous?.history === history && previous.id === id && (covered || previous.inline)
}
