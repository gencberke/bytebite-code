import { useEffect, useMemo, useRef, useState, useSyncExternalStore } from 'react'
import type { SessionController } from './session-controller'
import type { SessionSearchSource } from '../app-source/session-search-source'
import type {
  SessionFindResults,
  SessionMessageMatch,
  SessionSearchResults,
  SessionTitleMatch
} from '../generated/contracts'
import { readSearch } from './session-search-read'
import type { FindOpening } from './use-session-find'
import { searchEnvironmentKey, type SearchEnvironment } from './environment-search'

export type EnvironmentSearchResult = {
  environmentId: string
  /** The selected Session when this computer answered; a later selection invalidates the rows. */
  active?: string
  rows: SessionSearchResults
}

/** The merged answer of every computer that answered, with the rows still tied to their owner. */
export type CombinedSearchResults = {
  epoch: string
  sequence: number
  query: string
  sessions: Array<SessionTitleMatch & { environmentId: string }>
  messages: Array<SessionMessageMatch & { environmentId: string }>
  environments: EnvironmentSearchResult[]
  failedEnvironmentIds: string[]
}

export type SearchRequest = {
  controller: SessionController
  source: SessionSearchSource
  /** The computer this screen is on. Defaults to `'local'`. */
  environmentId?: string
  /** Searchable computers, in display order. Omitted means just this controller's computer. */
  environments?: readonly SearchEnvironment[]
  /**
   * Routes a validated title or message result owned by another computer.
   *
   * `environmentId` is the owning `EnvironmentList.id` (`'local'` or the remote grant id).
   * Called only after the owning controller still holds the searched epoch and selection, the
   * Session is still listed for it, and, for a message, the owning source's `find` confirmed
   * the hit against that epoch. The palette is already dismissed and the query's pick is stored.
   *
   * `find` is present only for a message. Its `hit` is the validated find result; its `close`
   * is a placeholder because only the receiving screen owns its Find state, and the receiver
   * should install its own `close` (and optional `focusRequest`) when opening that Find.
   *
   * Never called for the screen's own computer: those results keep the existing
   * `controller.selectSearchResult` + `onFind` path. Without this callback, another computer's
   * result can still be found and shown but cannot be opened.
   */
  onSelectTarget?: (environmentId: string, sessionId: string, find?: FindOpening) => void
  onClose(): void
  onOpenSession?(): void
  onFind(result: SessionFindResults): void
  picks: Map<string, string>
  /** Whether a query is for the Sessions' search; one that is not reads nothing. */
  searches?: (query: string) => boolean
}

type SearchEntry = { rows: SessionSearchResults; active?: string; partial: boolean }
type SearchRun = { entries: Record<string, SearchEntry>; settled: Record<string, 'ok' | 'failed'> }

const emptyRun = (): SearchRun => ({ entries: {}, settled: {} })
const isEmptyRun = (run: SearchRun) => !Object.keys(run.entries).length && !Object.keys(run.settled).length

/** The local computer keeps the original query-only picks; another computer gets its own. */
const pickKey = (environmentId: string, key: string) =>
  environmentId === 'local' ? key : `${environmentId}\u0000${key}`

export function useSessionSearch({
  controller,
  source,
  environmentId,
  environments,
  onSelectTarget,
  onClose,
  onOpenSession,
  onFind,
  picks,
  searches
}: SearchRequest) {
  const [query, setQuery] = useState('')
  const [refresh, setRefresh] = useState(0)
  const [missing, setMissing] = useState(false)
  const [run, setRun] = useState<SearchRun>(emptyRun)
  const [openFailed, setOpenFailed] = useState(false)
  const [opening, setOpening] = useState(false)
  const generation = useRef(0)
  const transfer = useRef(false)
  const currentEnvironmentId = environmentId ?? 'local'
  const effective =
    environments && environments.length ? environments : [{ id: currentEnvironmentId, controller, source }]
  const environmentKey = searchEnvironmentKey(effective)
  const environmentStore = useMemo(
    () => ({
      subscribe: (listener: () => void) => {
        const stops = effective.map((environment) => environment.controller.subscribe(listener))
        return () => stops.forEach((stop) => stop())
      },
      read: () =>
        effective
          .map((environment) => {
            const state = environment.controller.read()
            return [environment.id, state.selected ?? '', state.snapshot?.epoch ?? ''].join('\u001f')
          })
          .join('\u001e')
    }),
    // The key changes whenever any environment, controller or reader identity changes.
    [environmentKey]
  )
  const environmentState = useSyncExternalStore(environmentStore.subscribe, environmentStore.read)

  const valid = effective.flatMap((environment) => {
    const entry = run.entries[environment.id]
    if (!entry) return []
    const state = environment.controller.read()
    if (entry.active !== state.selected || entry.rows.epoch !== state.snapshot?.epoch) return []
    return [{ environment, entry }]
  })
  const result: CombinedSearchResults | undefined = valid.length
    ? {
        epoch: valid[0]!.entry.rows.epoch,
        sequence: valid[0]!.entry.rows.sequence,
        query: valid[0]!.entry.rows.query,
        sessions: valid.flatMap(({ environment, entry }) =>
          entry.rows.sessions.map((row) => ({ ...row, environmentId: environment.id }))
        ),
        messages: valid.flatMap(({ environment, entry }) =>
          entry.rows.messages.map((row) => ({ ...row, environmentId: environment.id }))
        ),
        environments: valid.map(({ environment, entry }) => ({
          environmentId: environment.id,
          active: entry.active,
          rows: entry.rows
        })),
        failedEnvironmentIds: effective
          .filter((environment) => run.settled[environment.id] === 'failed')
          .map((environment) => environment.id)
      }
    : undefined
  const failed =
    openFailed || (effective.length > 0 && effective.every((environment) => run.settled[environment.id] === 'failed'))
  const partial = result
    ? effective.some((environment) => run.settled[environment.id] === undefined) ||
      valid.some(({ entry }) => entry.partial)
    : false
  const key = query.trim().toLowerCase()
  const idle = searches ? !searches(query) : false

  useEffect(() => {
    if (opening || failed || idle) return
    const ticket = ++generation.current
    const current = () => ticket === generation.current
    const envs = effective
    const timers: ReturnType<typeof setTimeout>[] = []
    const failEnvironment = (id: string) =>
      setRun((previous): SearchRun => {
        const entries = { ...previous.entries }
        delete entries[id]
        return { entries, settled: { ...previous.settled, [id]: 'failed' } }
      })
    setRun((previous): SearchRun => {
      const settled: Record<string, 'failed'> = {}
      for (const env of envs) if (env.online === false) settled[env.id] = 'failed'
      if (!Object.keys(settled).length && isEmptyRun(previous)) return previous
      return { entries: {}, settled }
    })
    for (const env of envs) {
      if (env.online === false) continue
      const active = env.controller.read().selected
      const input = {
        query,
        activeSessionId: active ?? null,
        pickedSessionId: picks.get(pickKey(env.id, key)) ?? null
      }
      let pending = true
      const titleReader = env.source.titles
      if (key && titleReader) {
        timers.push(
          setTimeout(() => {
            const wanted = () => pending && current()
            if (!wanted()) return
            void readSearch(titleReader, wanted, () => titleReader(input)).then(
              (rows) => {
                if (wanted() && rows?.sessions.length && rows.epoch === env.controller.read().snapshot?.epoch)
                  setRun((previous): SearchRun => ({
                    ...previous,
                    entries: {
                      ...previous.entries,
                      [env.id]: { rows, active, partial: true }
                    }
                  }))
              },
              () => {
                // The full read owns failure and retry. An empty preview is never a no-match result.
              }
            )
          }, 260)
        )
      }
      timers.push(
        setTimeout(
          () => {
            void readSearch(env.source.search, current, () => env.source.search(input)).then(
              (rows) => {
                pending = false
                if (!current() || !rows) return
                if (rows.epoch === env.controller.read().snapshot?.epoch)
                  setRun((previous): SearchRun => ({
                    ...previous,
                    entries: { ...previous.entries, [env.id]: { rows, active, partial: false } },
                    settled: { ...previous.settled, [env.id]: 'ok' }
                  }))
                else failEnvironment(env.id)
              },
              () => {
                pending = false
                if (current()) failEnvironment(env.id)
              }
            )
          },
          key ? 120 : 0
        )
      )
    }
    return () => {
      for (const timer of timers) clearTimeout(timer)
      if (current()) generation.current++
    }
    // The effective list follows environmentKey and environmentState; reads of its entries stay fresh there.
  }, [environmentKey, environmentState, refresh, query, key, picks, opening, failed, idle])

  useEffect(
    () => () => {
      generation.current++
    },
    []
  )

  function reset(value: string, unavailable = false) {
    generation.current++
    setMissing(unavailable)
    setRun(emptyRun())
    setOpenFailed(false)
    setOpening(false)
    setQuery(value)
    setRefresh((n) => n + 1)
  }
  function dismiss() {
    generation.current++
    onClose()
  }
  async function open(sessionId: string, messageId?: string, targetEnvironmentId?: string) {
    if (!result || opening || failed) return
    const envId = targetEnvironmentId ?? currentEnvironmentId
    const targetEnvironment = effective.find((environment) => environment.id === envId)
    const resultEnvironment = result.environments.find((environment) => environment.environmentId === envId)
    if (!targetEnvironment || !resultEnvironment) return
    const crossComputer = envId !== currentEnvironmentId
    if (crossComputer && !onSelectTarget) return
    const ticket = ++generation.current
    const match = messageId
      ? resultEnvironment.rows.messages.find((row) => row.sessionId === sessionId && row.messageId === messageId)
      : undefined
    setOpening(true)
    try {
      // Validate a saved hit before leaving the current Session or displacing its draft.
      const found = match
        ? await readSearch(
            targetEnvironment.source.find,
            () => ticket === generation.current,
            () =>
              targetEnvironment.source.find({
                sessionId,
                query: match.findQuery,
                start: { itemId: match.messageId, occurrence: 0 },
                expectedText: match.textRef,
                offset: 0
              })
          )
        : undefined
      if (ticket !== generation.current) return
      const current = targetEnvironment.controller.read()
      if (
        current.snapshot?.epoch !== resultEnvironment.rows.epoch ||
        current.selected !== resultEnvironment.active ||
        !targetEnvironment.controller.sidebar
          .read()
          .sessions.some(
            (s) =>
              s.id === sessionId &&
              (!s.delegatedBy || !current.snapshot?.sessions.some((row) => row.id === s.delegatedBy?.parentSessionId))
          ) ||
        (messageId && (!found?.target || found.epoch !== resultEnvironment.rows.epoch))
      )
        return reset(query, true)
      if (crossComputer) {
        if (key) {
          const stored = pickKey(envId, key)
          picks.delete(stored)
          picks.set(stored, sessionId)
          if (picks.size > 50) picks.delete(picks.keys().next().value!)
        }
        transfer.current = !!found
        dismiss()
        onSelectTarget!(envId, sessionId, found ? { sessionId, hit: found, close: () => undefined } : undefined)
        return
      }
      // Leave focus in the palette until the selection receipt arrives.
      // A refusal must leave a retryable control instead of a closed dialog.
      const needsSelection = sessionId !== current.selected || !current.timeline || !!current.historyRead?.error
      const opened = !needsSelection || (await targetEnvironment.controller.selectSearchResult(sessionId))
      if (ticket !== generation.current) return
      const selected = targetEnvironment.controller.read()
      if (
        !opened ||
        selected.selected !== sessionId ||
        selected.snapshot?.epoch !== resultEnvironment.rows.epoch ||
        selected.selectionPending
      ) {
        setOpenFailed(true)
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
      onOpenSession?.()
      if (found) onFind(found)
    } catch (error) {
      if (ticket !== generation.current) return
      if (String(error).includes('no longer available')) reset(query, true)
      else {
        setOpenFailed(true)
        setOpening(false)
      }
    }
  }
  return {
    query,
    result,
    partial,
    missing,
    opening,
    failed,
    reset,
    open,
    dismiss,
    transfer
  }
}
