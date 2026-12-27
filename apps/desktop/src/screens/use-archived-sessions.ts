import { useCallback, useMemo, useSyncExternalStore } from 'react'
import type { ArchivedSessionsSource, ArchivedSessionsState } from '@/app-source/session-archive-source'
import type { ArchivedJustNow, ArchiveUndo } from '@/app/archive-undo'
import type { SessionController } from '@/app/session-controller'
import type { ArchivedSessionsView } from '@/components/settings/session-archive-view'
import { archivedSessionsView } from './session-archive-mapping'

// Settings and the sidebar share a paged list. Closing either must leave the other's reader alive.
const readers = new WeakMap<ArchivedSessionsSource, number>()

/** Opens one archive source for a reader; Settings, the tray and its groups share the count. */
function watchArchived(source: ArchivedSessionsSource) {
  const count = readers.get(source) ?? 0
  readers.set(source, count + 1)
  if (!count) source.openArchived()
  return () => {
    const remaining = (readers.get(source) ?? 1) - 1
    if (remaining) readers.set(source, remaining)
    else {
      readers.delete(source)
      source.closeArchived()
    }
  }
}

export function useArchivedSessions(source: ArchivedSessionsSource) {
  const subscribe = useCallback((listener: () => void) => source.subscribeArchived(listener), [source])
  const state = useSyncExternalStore(subscribe, source.readArchived)
  const watch = useCallback(() => watchArchived(source), [source])
  return { view: archivedSessionsView(state, Date.now()), watch }
}

const sourceIds = new WeakMap<ArchivedSessionsSource, number>()
const controllerIds = new WeakMap<SessionController, number>()
let nextSourceId = 0
let nextControllerId = 0

function sourceId(source: ArchivedSessionsSource) {
  let id = sourceIds.get(source)
  if (id === undefined) {
    id = ++nextSourceId
    sourceIds.set(source, id)
  }
  return id
}

function controllerId(controller: SessionController) {
  let id = controllerIds.get(controller)
  if (id === undefined) {
    id = ++nextControllerId
    controllerIds.set(controller, id)
  }
  return id
}

/** Several computers' archive sources as one snapshot and one shared watch. */
export function useArchivedSessionsGroup(sources: readonly ArchivedSessionsSource[]) {
  const key = sources.map(sourceId).join(',')
  const store = useMemo(() => {
    const current = sources
    let last: ArchivedSessionsState[] = []
    return {
      subscribe(listener: () => void) {
        const stops = current.map((source) => source.subscribeArchived(listener))
        return () => stops.forEach((stop) => stop())
      },
      read() {
        const next = current.map((source) => source.readArchived())
        return next.length === last.length && next.every((state, index) => state === last[index]) ? last : (last = next)
      }
    }
  }, [key])
  const states = useSyncExternalStore(store.subscribe, store.read)
  const views: ArchivedSessionsView[] = states.map((state) => archivedSessionsView(state, Date.now()))
  const watch = useCallback(() => {
    const releases = sources.map((source) => watchArchived(source))
    return () => {
      for (const release of releases.toReversed()) release()
    }
  }, [key])
  return { views, watch }
}

export type ArchiveUndoOffer = {
  controller: SessionController
  state: ArchivedJustNow
  title: string
}

// Offers are ordered when first seen, even if the computer list changes while one lasts.
const undoSequences = new WeakMap<ArchiveUndo, { state: ArchivedJustNow; order: number }>()
let nextUndoSequence = 0

function sameUndoOffer(previous: ArchiveUndoOffer | undefined, next: ArchiveUndoOffer | undefined) {
  return previous?.controller === next?.controller && previous?.state === next?.state
}

/** The newest active archive Undo across computers, bound to the controller that owns it. */
export function useNewestArchiveUndo(
  lists: readonly { controller: SessionController }[]
): ArchiveUndoOffer | undefined {
  const key = lists.map(({ controller }) => controllerId(controller)).join(',')
  const store = useMemo(() => {
    const controllers = lists.map(({ controller }) => controller)
    let snapshot: ArchiveUndoOffer | undefined
    const scan = () => {
      const present = new Set<ArchiveUndo>()
      let newest: ArchiveUndoOffer | undefined
      let newestOrder = -1
      for (const controller of controllers) {
        const undo = controller.archiveUndo
        if (present.has(undo)) continue
        present.add(undo)
        const state = undo.read()
        if (!state) {
          undoSequences.delete(undo)
          continue
        }
        let known = undoSequences.get(undo)
        if (known?.state !== state) {
          known = { state, order: ++nextUndoSequence }
          undoSequences.set(undo, known)
        }
        if (known.order > newestOrder) {
          newestOrder = known.order
          newest = { controller, state, title: state.title }
        }
      }
      if (sameUndoOffer(snapshot, newest)) return false
      snapshot = newest
      return true
    }
    return {
      subscribe(listener: () => void) {
        const subscribed = new Set<ArchiveUndo>()
        const stops: (() => void)[] = []
        for (const controller of controllers) {
          const undo = controller.archiveUndo
          if (subscribed.has(undo)) continue
          subscribed.add(undo)
          stops.push(undo.subscribe(() => void (scan() && listener())))
        }
        return () => stops.forEach((stop) => stop())
      },
      read() {
        scan()
        return snapshot
      }
    }
  }, [key])
  return useSyncExternalStore(store.subscribe, store.read, store.read)
}
