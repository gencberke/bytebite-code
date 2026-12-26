import { useEffect, useRef, useState } from 'react'
import type { SessionController, SelectedSessionView } from '@/app/session-controller'
import type { SessionFindResults } from '@/generated/contracts'
import type { FindMatch, FindNavigation } from '@/lib/find-navigation'
import { readSearch } from './session-search-read'

type FindState =
  { kind: 'idle' | 'searching' | 'error' | 'missing' } | { kind: 'ready'; current: number; total: number }

export type FindOpening = { sessionId: string; focusRequest?: number; hit?: SessionFindResults; close(): void }

export function useSessionFind(controller: SessionController, view: SelectedSessionView, opening?: FindOpening) {
  const source = controller.source.sessionSearch
  const history = view.timeline
  const [query, setQuery] = useState('')
  const [status, setStatus] = useState<FindState>({ kind: 'idle' })
  const [match, setMatch] = useState<FindMatch>()
  const [navigation, setNavigation] = useState<FindNavigation>()
  const display = useRef<FindMatch | undefined>(undefined)
  const pendingNavigation = useRef<FindNavigation | undefined>(undefined)
  const [request, setRequest] = useState<{ offset: number; hit?: SessionFindResults }>({ offset: 0 })
  const consumed = useRef<typeof request | undefined>(undefined)
  const selected = useRef<SessionFindResults['target']>(null)
  const ticket = useRef(0)
  const lastOpening = useRef<FindOpening | undefined>(undefined)

  function showMatch(destination: FindMatch | undefined) {
    display.current = destination
    setMatch(destination)
  }
  function navigate(destination: FindNavigation | undefined) {
    pendingNavigation.current = destination
    setNavigation(destination)
  }

  function edit(value: string, hit?: SessionFindResults) {
    ticket.current++
    selected.current = null
    showMatch(undefined)
    navigate(undefined)
    setStatus({ kind: value.trim() ? 'searching' : 'idle' })
    setQuery(value)
    setRequest({ offset: 0, hit })
  }
  useEffect(() => {
    if (lastOpening.current === opening) return
    lastOpening.current = opening
    edit(opening?.hit?.query ?? '', opening?.hit)
  }, [opening])

  useEffect(() => {
    if (!source || !history || !opening || !query.trim() || opening.sessionId !== history.scope.sessionId) return
    const id = ++ticket.current
    const sessionId = opening.sessionId
    let running = false
    let dirty = true
    let timer: ReturnType<typeof setTimeout> | undefined
    const origin = request.hit?.target
    const start = controller.readingItem()
    const current = () => ticket.current === id && controller.read().timeline === history && !history.refreshing()
    const schedule = (delay: number) => {
      if (!dirty || document.hidden || running || timer !== undefined) return
      timer = setTimeout(() => void read(), delay)
    }
    const changed = () => {
      dirty = true
      schedule(250)
    }
    async function read() {
      timer = undefined
      if (!current() || document.hidden) return
      // A window hidden during a jump still owes the user its offset and
      // expected text. Only a completed request becomes a live refresh.
      const refresh = consumed.current === request
      running = true
      dirty = false
      const previous = selected.current
      try {
        const rows = await readSearch(
          source!.find,
          () => !document.hidden && current(),
          () =>
            source!.find({
              sessionId,
              query,
              start: previous?.position ?? origin?.position ?? (start ? { itemId: start, occurrence: 0 } : null),
              offset: refresh ? 0 : request.offset,
              expectedText: !refresh && origin ? origin.textRef : null
            })
        )
        if (!current()) return
        if (document.hidden) {
          dirty = true
          return
        }
        if (!rows) return
        if (rows.epoch !== history!.scope.epoch || rows.sessionId !== sessionId) {
          setStatus({ kind: 'error' })
          return
        }
        consumed.current = request
        const target = rows.target
        selected.current = target
        const position = target ? target.index + 1 : 0
        const total = rows.totalMatches
        setStatus((status) =>
          status.kind === 'ready' && status.current === position && status.total === total
            ? status
            : { kind: 'ready', current: position, total }
        )
        if (!target) {
          navigate(undefined)
          showMatch(undefined)
          return
        }
        const destination = { ...target.position, turnId: target.turnId, query: rows.query }
        if (
          refresh &&
          display.current?.turnId === destination.turnId &&
          display.current.itemId === destination.itemId &&
          display.current.occurrence === destination.occurrence &&
          display.current.query === destination.query
        )
          return
        showMatch(destination)
        const next: FindNavigation = {
          ...destination,
          textRevision: target.textRef.revision,
          sequence: rows.sequence,
          cancel() {
            if (pendingNavigation.current === next) navigate(undefined)
          },
          finish(found) {
            if (!current() || pendingNavigation.current !== next) return false
            navigate(undefined)
            if (found !== true) {
              showMatch(undefined)
              setStatus({ kind: found === 'error' ? 'error' : 'missing' })
            }
            return true
          }
        }
        navigate(next)
      } catch (error) {
        if (!current()) return
        if (document.hidden) {
          dirty = true
          return
        }
        navigate(undefined)
        showMatch(undefined)
        setStatus({ kind: String(error).includes('no longer available') ? 'missing' : 'error' })
      } finally {
        running = false
        if (current()) schedule(250)
      }
    }
    const visibilityChanged = () => {
      if (document.hidden) {
        clearTimeout(timer)
        timer = undefined
      } else schedule(0)
    }
    schedule(request.offset || request.hit ? 0 : 100)
    document.addEventListener('visibilitychange', visibilityChanged)
    const stop = history.watchFind(changed)
    return () => {
      ticket.current++
      clearTimeout(timer)
      document.removeEventListener('visibilitychange', visibilityChanged)
      stop()
    }
  }, [opening, controller, source, history, query, request])

  if (!opening || !source || opening.sessionId !== view.selected) return {}
  const fresh = lastOpening.current === opening
  return {
    match: fresh ? match : undefined,
    navigation: fresh ? navigation : undefined,
    bar: {
      focusRequest: opening.focusRequest,
      query: fresh ? query : (opening.hit?.query ?? ''),
      view: view.historyRead?.error ? { kind: 'error' as const } : status,
      onQueryChange: edit,
      onClose: opening.close,
      onMove(offset: number) {
        if (view.historyRead?.error) {
          controller.reloadHistory()
          return
        }
        if (!offset) return edit(query)
        ticket.current++
        navigate(undefined)
        setStatus({ kind: 'searching' })
        setRequest({ offset })
      }
    }
  }
}
