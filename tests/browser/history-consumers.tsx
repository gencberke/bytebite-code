import { StrictMode, useEffect, useLayoutEffect, useRef, useState, useSyncExternalStore } from 'react'
import { createRoot } from 'react-dom/client'
import '@/app/fonts'
import '@/styles/main.css'
import { TooltipProvider } from '@/components/ui/tooltip'
import { TimelineDetailContext } from '@/components/session-timeline/timeline-detail'
import { HistoryWork } from '@/screens/history-work'
import { HistoryMessage } from '@/screens/history-messages'
import { useSessionPaging } from '@/screens/use-session-paging'
import { MockWorld } from '@/mock/mock-world'
import { createMockHistoryReader } from '@/mock/history-reader'
import { SessionHistoryState } from '@/app/session-history-state'
import { HistoryCacheBudget, HistoryReadPool } from '@/app/history-cache-budget'
import { historyEdges } from '@/app/history-window'
import type { HistoryItem, HistoryWindow } from '@/generated/contracts'

// A development-only mounted regression probe. No native transport or real store.
const mode = new URLSearchParams(location.search).get('case') ?? 'tools'
const world = new MockWorld(191, 'ready', 'm1')
const session = [...world.sessions.values()][0]!
const turn = session.turns.at(-1)!
const template = session.items.find((item) => item.turnId === turn.id && item.kind === 'userMessage')!
let textItem = template
if (mode === 'tools') {
  session.turns = [turn]
  template.position = 0
  session.items = [
    template,
    ...Array.from({ length: 250 }, (_, index) => ({
      ...template,
      id: `probe-call-${index + 1}`,
      position: index + 1,
      kind: 'commandExecution' as const,
      text: '',
      work: {
        title: `command ${index + 1}`,
        status: 'succeeded' as const,
        output: `Output ${index + 1}`,
        outputDroppedBytes: 0,
        changes: []
      }
    }))
  ]
} else if (mode === 'latest') {
  for (let index = 1; index <= 60; index++) {
    const extra = { ...turn, id: `probe-turn-${index}`, position: turn.position + index }
    session.turns.push(extra)
    session.items.push({ ...template, id: `${extra.id}:user`, turnId: extra.id })
  }
} else {
  textItem = {
    ...template,
    id: `${template.id}:live`,
    position: template.position + 1,
    kind: 'assistantMessage',
    completed: false,
    text: 'Existing live words and formatting stay visible. '.repeat(80)
  }
  session.items = [template, textItem]
  session.turns = [turn]
}
const base = createMockHistoryReader(world)
const trace: string[] = []
const itemTrace: string[] = []
let heldText: (() => void) | undefined,
  holdText = false
let held: (() => void) | undefined,
  hold = false,
  textReads = 0
const reader = {
  ...base,
  async turns(id: string, window: HistoryWindow) {
    trace.push(window.kind)
    if (hold && window.kind === 'before')
      await new Promise<void>((resolve) => {
        held = resolve
      })
    return base.turns(id, window)
  },
  async items(...args: Parameters<typeof base.items>) {
    itemTrace.push(args[3].kind)
    return base.items(...args)
  },
  async text(...args: Parameters<typeof base.text>) {
    textReads++
    if (holdText)
      await new Promise<void>((resolve) => {
        heldText = resolve
      })
    return base.text(...args)
  }
}
const budget = new HistoryCacheBudget()
const view = new SessionHistoryState(
  reader,
  world.snapshot().epoch,
  session.id,
  budget,
  new HistoryReadPool(),
  () => {},
  () => {},
  console.error
)
await view.open(mode === 'latest' ? { kind: 'around', anchorId: 'probe-turn-20' } : { kind: 'latest' })
const controller = { setHistoryAnchor() {} }
const detail = { reasoning: 'open', toolCalls: 'open', commandOutput: 'folded' } as const

function Tools() {
  const page = view.items(turn.id, 'all')
  useSyncExternalStore(page.subscribe, page.version)
  const [error, setError] = useState('')
  return (
    <>
      <button
        onClick={() => {
          const edge = historyEdges(page).last
          if (edge?.afterCursor)
            void page.request({ kind: 'after', cursor: edge.afterCursor }).catch((e) => setError(String(e)))
        }}
      >
        Load next call page
      </button>
      <output aria-label="Resident calls">
        {page
          .entries()
          .filter((item) => item.kind === 'commandExecution')
          .map((item) => item.position)
          .join(',')}
      </output>
      <output aria-label="Probe error">{error}</output>
      <output aria-label="Item reads">{itemTrace.join(',')}</output>
      <div
        data-slot="history-scroll"
        tabIndex={0}
        aria-label="Tool history"
        style={{ height: 400, overflow: 'auto', border: '1px solid var(--border)', padding: 12 }}
      >
        <HistoryWork history={view} turn={view.turns.entries()[0]!} />
      </div>
    </>
  )
}
function Latest() {
  const paging = useSessionPaging(view, controller)
  const [jumps, setJumps] = useState(0)
  useLayoutEffect(() => {
    paging?.onViewport({
      visibleIds: [view.turns.entries()[1]!.id],
      anchorId: view.turns.entries()[1]!.id,
      following: false
    })
  }, [])
  return (
    <>
      <button
        onClick={() => {
          hold = true
          paging!.onLoad()
        }}
      >
        Start delayed older read
      </button>
      <button onClick={() => void paging!.onLatest().then(() => setJumps((n) => n + 1))}>Jump to latest</button>
      <button
        onClick={() => {
          hold = false
          held?.()
          held = undefined
        }}
      >
        Release older read
      </button>
      <output aria-label="History reads">{trace.join(',')}</output>
      <output aria-label="Completed jumps">{jumps}</output>
      <output aria-label="Resident turns">
        {view.turns
          .entries()
          .map((row) => row.id)
          .join(',')}
      </output>
      <output aria-label="Navigation error">{paging?.error ?? paging?.newerError ?? ''}</output>
    </>
  )
}
let sequence = world.snapshot().sequence
const firstHeader = (await base.items(session.id, turn.id, 'all', { kind: 'first' })).entries.find(
  (row) => row.id === textItem.id
)!
function Text() {
  const [item, setItem] = useState<HistoryItem>(firstHeader)
  const [active, setActive] = useState(true)
  const [stats, setStats] = useState({ remounts: 0, regressions: 0 })
  const host = useRef<HTMLDivElement>(null)
  const check = useRef<{ node: Element | null; length: number } | undefined>(undefined)
  useEffect(() => {
    const observer = new MutationObserver(() => {
      if (!check.current) return
      const node = host.current?.querySelector('[data-slot="assistant-message"]') ?? null
      const length = node?.textContent?.length ?? 0
      const remount = node !== check.current.node,
        regression = length < check.current.length
      if (remount || regression)
        setStats((s) => ({ remounts: s.remounts + Number(remount), regressions: s.regressions + Number(regression) }))
      check.current = { node, length }
    })
    observer.observe(host.current!, { childList: true, subtree: true, characterData: true })
    return () => observer.disconnect()
  }, [])
  const append = async () => {
    const previousRevision = item.text.textRef.revision
    const fragment = ' New appended words remain in the same reply.'
    textItem.text += fragment
    const next = (await base.items(session.id, turn.id, 'all', { kind: 'first' })).entries.find(
      (row) => row.id === textItem.id
    )!
    view.event(++sequence, {
      kind: 'contentAppended',
      sessionId: session.id,
      itemId: item.id,
      field: 'text',
      previousRevision,
      value: next.text,
      fragment,
      trimStartBytes: 0,
      outputDroppedBytes: null
    })
    setItem(next)
  }
  return (
    <>
      <button
        onClick={() => {
          const node = host.current!.querySelector('[data-slot="assistant-message"]')
          check.current = { node, length: node?.textContent?.length ?? 0 }
          setStats({ remounts: 0, regressions: 0 })
        }}
      >
        Begin append check
      </button>
      <button onClick={() => void append()}>Append fragment</button>
      <button
        onClick={() => {
          check.current = undefined
          holdText = true
          textItem.text = 'Replacement from authoritative page. '.repeat(120)
          void base.items(session.id, turn.id, 'all', { kind: 'first' }).then((page) => {
            sequence++
            setItem(page.entries.find((row) => row.id === textItem.id)!)
          })
        }}
      >
        Replace reply from page
      </button>
      <button
        onClick={() => {
          holdText = false
          heldText?.()
          heldText = undefined
        }}
      >
        Release replacement read
      </button>
      <button
        onClick={() => {
          check.current = undefined
          textItem.completed = true
          setItem({ ...item, completed: true })
          setActive(false)
        }}
      >
        Finish reply
      </button>
      <output aria-label="Text observations">{JSON.stringify({ ...stats, textReads })}</output>

      <div ref={host}>
        <HistoryMessage history={view} item={item} sequence={sequence} active={active} showControls />
      </div>
    </>
  )
}
createRoot(document.getElementById('root')!).render(
  <StrictMode>
    <TooltipProvider>
      <TimelineDetailContext.Provider value={detail}>
        <main style={{ width: 900, margin: '20px auto' }}>
          <h1>Mounted history regression probe: {mode}</h1>
          <p>Controlled mock data only. This is not native product acceptance.</p>
          {mode === 'tools' ? <Tools /> : mode === 'latest' ? <Latest /> : <Text />}
        </main>
      </TimelineDetailContext.Provider>
    </TooltipProvider>
  </StrictMode>
)
