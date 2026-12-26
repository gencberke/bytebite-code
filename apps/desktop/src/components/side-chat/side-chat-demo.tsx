// Fixture support (GEN-374): Side chat beside the real conversation and its unfinished draft, on
// local state. Send and Try again start a Turn that stays working: no answer is ever invented.
import { useEffect, useRef, useState } from 'react'
import { SessionScreen } from '@/components/app-shell/session-screen-demo'
import { ChangesPanel } from '@/components/changes-panel/changes-panel'
import { CardComposer } from '@/components/composer/card-composer'
import { FixedModelPicker } from '@/components/composer/composer-demo'
import type { QuoteView } from '@/components/composer/quote-editor'
import { RuntimeModePicker } from '@/components/composer/runtime-mode-picker'
import { fallbackRuntimeModes } from '@/components/composer/work-mode-wording'
import { SessionInspector } from '@/components/session-inspector/session-inspector'
import { inspector } from '@/components/session-inspector/session-inspector-samples'
import { ProjectViewSample } from '@/components/session-list/sidebar-samples'
import { ApprovalCard } from '@/components/session-requests/approval-card'
import { commandApproval } from '@/components/session-requests/request-samples'
import { AssistantMessage } from '@/components/session-timeline/assistant-message'
import { SessionTurn } from '@/components/session-timeline/session-turn'
import { ToolRun } from '@/components/session-timeline/tool-run'
import { UserMessage } from '@/components/session-timeline/user-message'
import { SessionActions } from '@/components/session-view/session-actions'
import { PanelTabs } from '@/components/side-panel/panel-tabs'
import { changesTab, countedFiles, openItems, openTab } from '@/components/side-panel/panel-tabs-samples'
import type { PanelTabView } from '@/components/side-panel/panel-tabs-view'
import { PanelOpenPage } from '@/components/side-panel/panel-open-page'
import { PassageActions } from './passage-actions'
import { SideChat } from './side-chat'
import { SideChatClosedToast, StopAndCloseDialog } from './side-chat-closing'
import {
  emptyChat,
  mainDraft,
  mainFollowUp,
  mainPrompt,
  mainReply,
  mainRun,
  passage,
  questionDraft
} from './side-chat-samples'
import { quotedMessage, type SideChatDraft, type SideChatTurnView, type SideChatView } from './side-chat-view'

const ignore = () => undefined
const noDraft: SideChatDraft = { text: '', quotes: [] }
const sideChatTab: PanelTabView = { id: 'side-chat', kind: 'side-chat', title: 'Side chat' }
const timeNow = () => new Date().toLocaleTimeString('en-US', { hour: 'numeric', minute: '2-digit' })

type SideChatDemoProps = {
  /** The panel's current tab: "+" (the Open page) or Side chat. Absent starts with the panel closed. */
  panel?: 'open-page' | 'side-chat'
  chat?: SideChatView
  sideDraft?: Partial<SideChatDraft>
  /** Quotes already waiting above the main draft. */
  mainQuotes?: QuoteView[]
  focus?: 'main' | 'side'
  /** Side chat waits for an approval of its own. */
  approval?: boolean
  /** Start just after closing (its Undo stays put) or with the Stop and close question open. */
  closing?: 'closed' | 'asking'
  /** Start with a passage of the main reply selected. */
  selected?: boolean
}

export function SideChatDemo({
  panel,
  chat: initialChat = emptyChat,
  sideDraft,
  mainQuotes: initialQuotes = [],
  focus,
  approval = false,
  closing,
  selected = false
}: SideChatDemoProps) {
  const root = useRef<HTMLDivElement>(null)
  const [chat, setChat] = useState(closing === 'closed' ? emptyChat : initialChat)
  const [draft, setDraft] = useState<SideChatDraft>(closing === 'closed' ? noDraft : { ...noDraft, ...sideDraft })
  const [awaitingApproval, setAwaitingApproval] = useState(approval)
  const [asking, setAsking] = useState(closing === 'asking')
  // The one chat Undo can bring back. Nothing else keeps a closed chat.
  const [closed, setClosed] = useState<
    { chat: SideChatView; draft: SideChatDraft; sent: SideChatDraft; preview?: boolean } | undefined
  >(
    closing === 'closed'
      ? { chat: initialChat, draft: { ...noDraft, ...sideDraft }, sent: questionDraft, preview: true }
      : undefined
  )
  // What each question was written as, so Edit stopped message restores its quotes too.
  const [lastSent, setLastSent] = useState(initialChat.turns.length ? questionDraft : noDraft)
  const [focusRequest, setFocusRequest] = useState(focus === 'side' ? 1 : 0)

  const [text, setText] = useState(mainDraft)
  const [quotes, setQuotes] = useState(initialQuotes)
  const [mainWorking, setMainWorking] = useState(true)
  const [modeId, setModeId] = useState('workspace-write')
  const [announcement, setAnnouncement] = useState('')

  const [panelOpen, setPanelOpen] = useState(panel !== undefined)
  const [tabs, setTabs] = useState<PanelTabView[]>(
    panel === 'side-chat' ? [changesTab, sideChatTab] : [changesTab, openTab]
  )
  const [current, setCurrent] = useState(panel === 'side-chat' ? sideChatTab.id : openTab.id)
  const shown = tabs.find((tab) => tab.id === current) ?? tabs[0] ?? openTab

  const focusMain = () =>
    requestAnimationFrame(() => {
      const box = root.current?.querySelector<HTMLTextAreaElement>('textarea[aria-label="Message"]')
      box?.focus({ preventScroll: true })
      box?.setSelectionRange(box.value.length, box.value.length)
    })
  useEffect(() => {
    if (focus === 'main') focusMain()
  }, [focus])
  useEffect(() => {
    if (!selected) return
    // After the transcript has settled at its end.
    const timer = setTimeout(() => selectPassage(root.current), 300)
    return () => clearTimeout(timer)
  }, [selected])

  const show = (tab: PanelTabView) => {
    setTabs((open) => {
      if (open.some((entry) => entry.id === tab.id)) return open
      // A choice on the Open page takes that page's place.
      return [...open.filter((entry) => entry.id !== openTab.id), tab]
    })
    setCurrent(tab.id)
    setPanelOpen(true)
  }
  const removeTab = (id: string) => {
    const index = tabs.findIndex((tab) => tab.id === id)
    const rest = tabs.filter((tab) => tab.id !== id)
    setTabs(rest.length ? rest : [openTab])
    if (id === shown.id) setCurrent((rest[index] ?? rest[index - 1] ?? openTab).id)
  }
  const discardSideChat = (finished: SideChatView) => {
    // An untouched chat leaves nothing to bring back.
    if (finished.turns.length || draft.text.trim() || draft.quotes.length)
      setClosed({ chat: finished, draft, sent: lastSent })
    setLastSent(noDraft)
    setChat(emptyChat)
    setDraft(noDraft)
    setAwaitingApproval(false)
    removeTab(sideChatTab.id)
  }
  const closeTab = (id: string) => {
    if (id !== sideChatTab.id) removeTab(id)
    else if (sideWorking) setAsking(true)
    else discardSideChat(chat)
  }
  const undoClose = () => {
    if (!closed) return
    setChat(closed.chat)
    setDraft(closed.draft)
    setLastSent(closed.sent)
    setClosed(undefined)
    openSideChat()
  }
  const openSideChat = () => {
    show(sideChatTab)
    setFocusRequest((request) => request + 1)
  }

  const sideWorking = chat.turns.at(-1)?.bar.status === 'working'
  // Once the new chat holds work, Undo must never overwrite it.
  const changeDraft = (next: SideChatDraft) => {
    if (next.text || next.quotes.length) setClosed(undefined)
    setDraft(next)
  }

  const isInMainDraft = (quote: string) => quotes.some((entry) => entry.quote === quote)
  const addToMainDraft = (quote: string) => {
    if (!isInMainDraft(quote)) {
      setQuotes([...quotes, { quote, comment: '' }])
      setAnnouncement('Quote added to the main draft. Nothing was sent.')
    }
    focusMain()
  }

  const updateLast = (change: Partial<SideChatTurnView>) =>
    setChat(({ turns, ...rest }) => ({
      ...rest,
      turns: turns.map((turn, index) => (index === turns.length - 1 ? { ...turn, ...change } : turn))
    }))
  const working = () => ({ status: 'working' as const, duration: { startedAtMs: Date.now(), settledAtMs: null } })
  const send = () => {
    const timeLabel = timeNow()
    setChat({
      copiedAtLabel: chat.copiedAtLabel ?? timeLabel,
      turns: [
        ...chat.turns,
        {
          id: crypto.randomUUID(),
          user: { text: quotedMessage(draft), timeLabel, delivery: 'sent' },
          bar: working()
        }
      ]
    })
    setLastSent(draft)
    setDraft(noDraft)
  }
  const stopped = (): SideChatView => ({
    ...chat,
    turns: chat.turns.map((turn, index) =>
      index === chat.turns.length - 1
        ? {
            ...turn,
            run: turn.run && { ...turn.run, live: false },
            bar: {
              ...turn.bar,
              status: 'interrupted',
              duration: turn.bar.duration && { ...turn.bar.duration, settledAtMs: Date.now() }
            }
          }
        : turn
    )
  })
  const stop = () => {
    setAwaitingApproval(false)
    setChat(stopped())
  }

  const sideChatSummary = awaitingApproval
    ? 'Needs approval'
    : sideWorking
      ? 'Working'
      : draft.text.trim() || draft.quotes.length
        ? 'Draft'
        : chat.turns.length
          ? 'Continue'
          : 'New'

  return (
    <div ref={root} className="relative">
      <p role="status" className="sr-only">
        {announcement}
      </p>
      <SessionScreen
        sidebar={<ProjectViewSample />}
        composer={{}}
        actionsPreview={
          <SessionActions
            inspector={
              <SessionInspector
                view={inspector}
                onOpenChanges={() => show(changesTab)}
                onShowTask={ignore}
                onStopTask={ignore}
              />
            }
            sidePanelOpen={panelOpen}
            onSidePanelOpenChange={setPanelOpen}
          />
        }
        timeline={
          <>
            <SessionTurn
              user={<UserMessage message={mainPrompt} />}
              bar={{ status: 'completed', durationLabel: '4m 12s', model: 'Codex Large', tokensLabel: '48k tokens' }}
              work={null}
              answer={<AssistantMessage message={mainReply} showControls />}
            />
            <SessionTurn
              user={<UserMessage message={mainFollowUp} />}
              bar={{ status: mainWorking ? 'working' : 'interrupted', durationLabel: '1m 8s' }}
              work={mainWorking ? <ToolRun run={mainRun} /> : null}
            />
          </>
        }
        composerPreview={
          <CardComposer
            draft={text}
            onDraftChange={setText}
            comments={quotes}
            onEditQuote={(entry, comment) => {
              setQuotes(quotes.map((quote) => (quote === entry ? { ...quote, comment } : quote)))
              return true
            }}
            onRemoveComment={(index) => setQuotes(quotes.filter((_, at) => at !== index))}
            onAttach={ignore}
            turn={mainWorking ? 'working' : 'idle'}
            sendMode={mainWorking ? 'queue' : 'send'}
            disabledReason="The main conversation does not send in this preview."
            onSend={ignore}
            onStop={() => setMainWorking(false)}
            workMode={<RuntimeModePicker modes={fallbackRuntimeModes} modeId={modeId} onModeChange={setModeId} />}
            model={<FixedModelPicker />}
          />
        }
        panelPreview={
          panelOpen ? (
            <PanelTabs
              tabs={tabs}
              currentId={shown.id}
              onSelect={setCurrent}
              onCloseTab={closeTab}
              onNewTab={() => {
                setTabs((open) => (open.some((tab) => tab.id === openTab.id) ? open : [...open, openTab]))
                setCurrent(openTab.id)
              }}
              onClosePanel={() => {
                setPanelOpen(false)
                focusMain()
              }}
            >
              {shown.id === sideChatTab.id ? (
                <SideChat
                  view={chat}
                  draft={draft}
                  onDraftChange={changeDraft}
                  workMode={
                    // One mode offers no choice: its chip explains the Session's permissions.
                    <RuntimeModePicker
                      modes={fallbackRuntimeModes.filter((mode) => mode.id === modeId)}
                      modeId={modeId}
                      onModeChange={ignore}
                    />
                  }
                  model={<FixedModelPicker />}
                  request={
                    awaitingApproval ? (
                      <ApprovalCard request={commandApproval} onChoose={() => setAwaitingApproval(false)} />
                    ) : undefined
                  }
                  focusRequest={focusRequest}
                  onSend={send}
                  onStop={stop}
                  onRetry={() => updateLast({ bar: working(), run: undefined, failure: undefined })}
                  onEditStopped={() => setDraft(lastSent)}
                  onAddToMainDraft={addToMainDraft}
                  isInMainDraft={isInMainDraft}
                />
              ) : shown.id === changesTab.id ? (
                <ChangesPanel state={{ kind: 'ready', files: countedFiles }} onRetry={ignore} />
              ) : (
                <PanelOpenPage
                  items={openItems.map((item) => (item.id === 'files' ? { ...item, summary: 'ledger-api' } : item))}
                  onOpen={(id) => {
                    if (id === 'changes') show(changesTab)
                  }}
                  sideChat={{ summary: sideChatSummary, onOpen: openSideChat }}
                  paths={['key_store.rs', 'charge_handler.rs', 'offline_queue.ts']}
                  onOpenFile={ignore}
                />
              )}
            </PanelTabs>
          ) : undefined
        }
      />
      {closed ? (
        <SideChatClosedToast expires={!closed.preview} onUndo={undoClose} onExpire={() => setClosed(undefined)} />
      ) : null}
      <StopAndCloseDialog
        open={asking}
        onCancel={() => setAsking(false)}
        onConfirm={() => {
          setAsking(false)
          discardSideChat(stopped())
        }}
      />
      <PassageActions
        onAskInChat={(entry) => {
          setQuotes((waiting) => [...waiting, entry])
          return true
        }}
        onAskInSideChat={(quote) => {
          setClosed(undefined)
          setDraft((waiting) => ({ ...waiting, quotes: [...waiting.quotes, { quote, comment: '' }] }))
          openSideChat()
        }}
        onAddToMainDraft={addToMainDraft}
      />
    </div>
  )
}

/** Selects the sample passage as a reader would, so its real actions appear. */
function selectPassage(root: HTMLElement | null) {
  const reply = root?.querySelector('[data-slot="session-view"] [data-quotable]')
  if (!reply) return
  const walker = document.createTreeWalker(reply, NodeFilter.SHOW_TEXT)
  while (walker.nextNode()) {
    const node = walker.currentNode
    const start = node.textContent?.indexOf(passage) ?? -1
    if (start < 0) continue
    document.getSelection()?.setBaseAndExtent(node, start, node, start + passage.length)
    document.dispatchEvent(new Event('pointerup'))
    return
  }
}
