import { useEffect, useState, useRef } from 'react'
import type { SessionController } from './session-controller'
import type { SessionSearchSource } from '../app-source/session-search-source'
import type { SessionSearchResults, SessionFindResults } from '../generated/contracts'
import { readSearch } from './session-search-read'

export type SearchRequest = {
  controller: SessionController
  source: SessionSearchSource
  onClose(): void
  onFind(result: SessionFindResults): void
  picks: Map<string, string>
  /** Whether a query is for the Sessions' search; one that is not reads nothing. */
  searches?: (query: string) => boolean
}
export function useSessionSearch({ controller, source, onClose, onFind, picks, searches }: SearchRequest) {
  const [query, setQuery] = useState('')
  const [refresh, setRefresh] = useState(0)
  const [missing, setMissing] = useState(false)
  const [result, setResult] = useState<SessionSearchResults>()
  const [failed, setFailed] = useState(false)
  const [opening, setOpening] = useState(false)
  const generation = useRef(0)
  const transfer = useRef(false)
  const active = controller.read().selected
  const epoch = controller.read().snapshot?.epoch
  const key = query.trim().toLowerCase()
  const idle = searches ? !searches(query) : false

  useEffect(() => {
    if (opening || failed || idle) return
    const ticket = ++generation.current
    const current = () => ticket === generation.current
    const timer = setTimeout(
      () => {
        void readSearch(source.search, current, () =>
          source.search({ query, activeSessionId: active ?? null, pickedSessionId: picks.get(key) ?? null })
        ).then(
          (rows) => {
            if (!current() || !rows) return
            if (rows.epoch === controller.read().snapshot?.epoch) setResult(rows)
            else setFailed(true)
          },
          () => {
            if (ticket === generation.current) setFailed(true)
          }
        )
      },
      key ? 120 : 0
    )
    return () => {
      clearTimeout(timer)
      if (current()) generation.current++
    }
  }, [controller, source, active, epoch, refresh, query, key, picks, opening, failed, idle])

  useEffect(
    () => () => {
      generation.current++
    },
    []
  )

  function reset(value: string, unavailable = false) {
    generation.current++
    setMissing(unavailable)
    setResult(undefined)
    setFailed(false)
    setOpening(false)
    setQuery(value)
    setRefresh((n) => n + 1)
  }
  function dismiss() {
    generation.current++
    onClose()
  }
  async function open(sessionId: string, messageId?: string) {
    if (!result || opening || failed) return
    const ticket = ++generation.current
    const match = result.messages.find((row) => row.sessionId === sessionId && row.messageId === messageId)
    setOpening(true)
    try {
      // Validate a saved hit before leaving the current Session or displacing its draft.
      const found = match
        ? await readSearch(
            source.find,
            () => ticket === generation.current,
            () =>
              source.find({
                sessionId,
                query: match.findQuery,
                start: { itemId: match.messageId, occurrence: 0 },
                expectedText: match.textRef,
                offset: 0
              })
          )
        : undefined
      if (ticket !== generation.current) return
      const current = controller.read()
      if (
        current.snapshot?.epoch !== result.epoch ||
        current.selected !== active ||
        !controller.sidebar
          .read()
          .sessions.some(
            (s) =>
              s.id === sessionId &&
              (!s.delegatedBy || !current.snapshot?.sessions.some((row) => row.id === s.delegatedBy?.parentSessionId))
          ) ||
        (messageId && (!found?.target || found.epoch !== result.epoch))
      )
        return reset(query, true)
      // Leave focus in the palette until the selection receipt arrives.
      // A refusal must leave a retryable control instead of a closed dialog.
      const needsSelection = sessionId !== active || !current.timeline || !!current.historyRead?.error
      const opened = !needsSelection || (await controller.selectSearchResult(sessionId))
      if (ticket !== generation.current) return
      const selected = controller.read()
      if (
        !opened ||
        selected.selected !== sessionId ||
        selected.snapshot?.epoch !== result.epoch ||
        selected.selectionPending
      ) {
        setFailed(true)
        setOpening(false)
        return
      }
      if (key) {
        picks.delete(key)
        picks.set(key, sessionId)
        if (picks.size > 50) picks.delete(picks.keys().next().value!)
      }
      transfer.current = !!found
      dismiss()
      if (found) onFind(found)
    } catch (error) {
      if (ticket !== generation.current) return
      if (String(error).includes('no longer available')) reset(query, true)
      else {
        setFailed(true)
        setOpening(false)
      }
    }
  }
  return { query, result, missing, opening, failed, reset, open, dismiss, transfer }
}
