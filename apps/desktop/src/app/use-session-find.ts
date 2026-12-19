import { useEffect, useRef, useState } from 'react'
import type { SessionController, SelectedSessionView } from '@/app/session-controller'
import type { SessionFindResults } from '@/generated/contracts'
import { readSearch } from './session-search-read'

type FindState =
  { kind: 'idle' | 'searching' | 'error' | 'missing' } | { kind: 'ready'; current: number; total: number }
type FindMatch = { turnId: string; itemId: string; query: string; occurrence: number }
type FindNavigation = FindMatch & { finish(found?: boolean): void }

export type FindOpening = { sessionId: string; focusRequest?: number; hit?: SessionFindResults; close(): void }

export function useSessionFind(controller: SessionController, view: SelectedSessionView, opening?: FindOpening) {
  const source = controller.source.sessionSearch
  const history = view.timeline
  const [query, setQuery] = useState('')
  const [status, setStatus] = useState<FindState>({ kind: 'idle' })
  const [match, setMatch] = useState<FindMatch>()
  const [navigation, setNavigation] = useState<FindNavigation>()
  const [request, setRequest] = useState<{ offset: number; hit?: SessionFindResults }>({ offset: 0 })
  const consumed = useRef<typeof request | undefined>(undefined)
  const selected = useRef<SessionFindResults['target']>(null)
  const ticket = useRef(0)
  const lastOpening = useRef<FindOpening | undefined>(undefined)

  function edit(value: string, hit?: SessionFindResults) {
    ticket.current++
    selected.current = null
    setMatch(undefined)
    setNavigation(undefined)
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
    let dirty = false
    let timer: ReturnType<typeof setTimeout> | undefined
    const origin = request.hit?.target
    const start = controller.readingItem()
    const current = () => ticket.current === id && controller.read().timeline === history && !history.refreshing()
    const changed = () => {
      dirty = true
      if (!timer && !running) timer = setTimeout(() => void read(true), 250)
    }
    async function read(refresh: boolean) {
      timer = undefined
      if (!current()) return
      running = true
      dirty = false
      const previous = selected.current
      try {
        const rows = await readSearch(source!.find, current, () =>
          source!.find({
            sessionId,
            query,
            start: previous?.position ?? origin?.position ?? (start ? { itemId: start, occurrence: 0 } : null),
            offset: refresh || consumed.current === request ? 0 : request.offset,
            expectedText: !refresh && consumed.current !== request && origin ? origin.textRef : null
          })
        )
        if (!current() || !rows) return
        if (rows.epoch !== history!.scope.epoch || rows.sessionId !== sessionId) {
          setStatus({ kind: 'error' })
          return
        }
        consumed.current = request
        const target = rows.target
        selected.current = target
        setStatus({ kind: 'ready', current: target ? target.index + 1 : 0, total: rows.totalMatches })
        if (!target) {
          setNavigation(undefined)
          setMatch(undefined)
          return
        }
        if (
          refresh &&
          previous?.position.itemId === target.position.itemId &&
          previous.position.occurrence === target.position.occurrence
        )
          return
        const destination = { ...target.position, turnId: target.turnId, query: rows.query }
        setMatch(destination)
        setNavigation({
          ...destination,
          finish(found) {
            if (!current()) return
            setNavigation(undefined)
            if (!found) {
              setMatch(undefined)
              setStatus({ kind: 'missing' })
            }
          }
        })
      } catch (error) {
        if (current()) {
          setNavigation(undefined)
          setMatch(undefined)
          setStatus({ kind: String(error).includes('no longer available') ? 'missing' : 'error' })
        }
      } finally {
        running = false
        if (dirty && current()) changed()
      }
    }
    timer = setTimeout(() => void read(false), request.offset || request.hit ? 0 : 100)
    const stop = history.watchFind(changed)
    return () => {
      ticket.current++
      clearTimeout(timer)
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
        setNavigation(undefined)
        setStatus({ kind: 'searching' })
        setRequest({ offset })
      }
    }
  }
}
