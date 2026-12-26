import { useMemo, useSyncExternalStore } from 'react'
import type { SessionController } from '@/app/session-controller'
import { SideChat, AddToMainDraft } from '@/components/side-chat/side-chat'
import { SideChatClosedToast, StopAndCloseDialog } from '@/components/side-chat/side-chat-closing'
import { ModelOptionsPicker } from '@/components/composer/model-options-picker'
import { RuntimeModePicker } from '@/components/composer/runtime-mode-picker'
import { sessionOptionsFixedReason } from '@/components/composer/composer-view'
import { HistoryCollection } from './history-collection'
import { HistoryTurn } from './history-turn'
import { OpenSessionDock } from './open-session-dock'
import { SessionBackgroundTasks } from './session-background-tasks'
import { SenderSessions } from './message-sender'
import { planEffectiveLabel, providerWorkModes } from './work-control-mapping'
import { providerMark } from './provider-mapping'
import type { ModelLabel } from './model-labels'

type Props = { controller: SessionController; parent: string }
const ignore = () => {}
const noSubscribe = () => ignore
const noView = () => undefined
export function useSideChat(controller: SessionController, parent?: string) {
  return useSyncExternalStore(controller.sideChats.subscribe, () => controller.sideChats.read(parent ?? ''))
}

export function sideChatLabel(chat: ReturnType<typeof useSideChat>, tab: boolean) {
  if (tab) return chat.summary?.pendingRequests ? 'Side chat · Needs reply' : 'Side chat'
  if (chat.summary?.pendingRequests) return 'Needs reply'
  if (chat.summary?.latestTurnStatus === 'working') return 'Working'
  if (chat.summary?.latestTurnStatus === 'stopping') return 'Stopping'
  if (chat.draft.text || chat.draft.quotes.length) return 'Draft'
  if (chat.summary?.latestTurnStatus === 'failed') return 'Failed'
  if (chat.summary?.latestTurnStatus === 'interrupted') return 'Stopped'
  return chat.summary ? 'Done' : 'New'
}

function quoted(controller: SessionController, text: string) {
  return controller.composer.readComments().some((comment) => 'quote' in comment && comment.quote === text)
}

export function addSideQuote(controller: SessionController, parent: string, text: string) {
  if (
    controller.read().selected !== parent ||
    controller.read().selectionPending ||
    (!quoted(controller, text) && !controller.composer.addComment(parent, { quote: text, comment: '' }))
  ) {
    controller.sideChats.error(
      parent,
      text.length > 32000
        ? 'Select a shorter passage to quote.'
        : 'Could not add to the main draft. Finish sending or editing first.'
    )
    return
  }
  const main = document.querySelector<HTMLTextAreaElement>(
    'textarea[aria-label="Message"]:not([data-pane-active="false"] *)'
  )
  if (main?.closest('[inert]')) {
    const panels = controller.source.sidePanels
    const panel = panels?.read()[parent]
    if (panels && panel) panels.save({ ...panels.read(), [parent]: { ...panel, open: false } })
  }
  requestAnimationFrame(() => {
    if (controller.read().selected === parent) main?.focus({ preventScroll: true })
  })
}

export function SideChatClosing({ controller, parent }: Props) {
  const store = controller.sideChats
  const undo = useSyncExternalStore(store.subscribe, () => store.read(parent).undo)
  const confirm = useSyncExternalStore(store.subscribe, () => store.read(parent).confirm)
  return (
    <>
      {undo && <SideChatClosedToast expires={false} onUndo={() => void store.undo(parent)} onExpire={ignore} />}
      {confirm && (
        <StopAndCloseDialog
          open
          onCancel={() => store.cancel(parent)}
          onConfirm={() => void store.discard(parent, true)}
        />
      )}
    </>
  )
}

type PaneProps = Props & { modelLabelFor: (instance?: string) => ModelLabel }
/** A local history projection on the existing engine connection. showPane never changes global selection. */
export function SideChatPane(props: PaneProps) {
  const { controller, parent } = props
  const id = useSyncExternalStore(controller.sideChats.subscribe, () => controller.sideChats.read(parent).summary?.id)
  const pane = useMemo(() => controller.sideChatHistory(id), [controller, id])
  const side = useSyncExternalStore(pane.subscribe, pane.read)
  return <Conversation {...props} side={side} />
}

function Conversation({ controller, parent, modelLabelFor, side }: PaneProps & { side?: SessionController }) {
  const chat = useSideChat(controller, parent)
  const store = controller.sideChats
  const selectedView = side?.selectedSession
  const view = useSyncExternalStore(selectedView?.subscribe ?? noSubscribe, selectedView?.read ?? noView)
  const { work, turn, session } = useSyncExternalStore(controller.composerView.subscribe, controller.composerView.read)
  const comments = useSyncExternalStore(controller.composer.subscribeTarget, () => {
    const comments = controller.composer.readComments()
    return comments.length ? comments : undefined
  })
  const summary = chat.summary
  const selected = !!side && !!summary && view?.selected === summary.id
  const history = selected ? view.timeline : undefined
  const effective = selected ? (view.work ?? work) : work
  const catalog = effective?.catalog
  const activeMain = !summary && (turn?.status === 'working' || turn?.status === 'stopping')
  const options = activeMain ? turn.workModes : effective?.next
  const selection = activeMain ? session?.latestModelSelection : effective?.next.selection
  const effort = selection?.effort
  const label = modelLabelFor(summary?.providerInstance ?? controller.composerView.read().session?.providerInstance)
  const add = (text: string) => addSideQuote(controller, parent, text)
  const saved = (text: string) => quoted(controller, text)
  const retry = () => {
    if (chat.sent) void store.send(parent, chat.sent)
  }
  const latest = view?.control?.latestTurn?.id
  const sent = chat.sent
  // Editing either draft leaves the loaded Turn list alone.
  const timeline = useMemo(
    () =>
      side &&
      history && (
        <SessionBackgroundTasks.Provider value={side}>
          <SenderSessions.Provider value={side}>
            <HistoryCollection page={history.turns} first="latest">
              {(rows) =>
                rows.map((turn) => (
                  <HistoryTurn
                    key={turn.id}
                    history={history}
                    turn={turn}
                    modelLabel={label}
                    active={turn.status === 'working' || turn.status === 'stopping'}
                    onTryAgain={sent && turn.id === latest ? () => void store.send(parent, sent) : undefined}
                    replyActions={(text) => (
                      <AddToMainDraft
                        saved={!!comments?.some((item) => 'quote' in item && item.quote === text)}
                        onAdd={() => addSideQuote(controller, parent, text)}
                      />
                    )}
                  />
                ))
              }
            </HistoryCollection>
          </SenderSessions.Provider>
        </SessionBackgroundTasks.Provider>
      ),
    [side, history, latest, sent, comments, controller, parent, store, label]
  )
  const status = chat.stopping ? 'stopping' : summary?.latestTurnStatus
  return (
    <SideChat
      view={{
        turns: [],
        copiedAtLabel:
          summary && new Date(summary.createdAtMs).toLocaleTimeString([], { hour: 'numeric', minute: '2-digit' })
      }}
      draft={chat.draft}
      focusRequest={chat.focus}
      onDraftChange={(draft) => store.change(parent, draft)}
      status={status}
      pending={chat.sending || chat.closing || !!chat.unconfirmed || chat.stopping}
      error={chat.error ?? (selected ? view.error : undefined)}
      reconcile={chat.unconfirmed ? () => void store.send(parent) : undefined}
      stopTarget={selected ? view.control?.latestTurn?.id : undefined}
      onSend={() => void store.send(parent)}
      onStop={() => void store.stop(parent)}
      onRetry={retry}
      onEditStopped={() => {
        if (chat.sent && !chat.draft.text && !chat.draft.quotes.length) store.change(parent, chat.sent)
      }}
      onAddToMainDraft={add}
      isInMainDraft={saved}
      workMode={
        options?.runtimeMode && catalog ? (
          <RuntimeModePicker
            modes={providerWorkModes(catalog).filter((mode) => mode.id === options.runtimeMode)}
            modeId={options.runtimeMode}
            effectiveLabel={options.interactionMode === 'plan' ? planEffectiveLabel(catalog) : undefined}
            onModeChange={ignore}
          />
        ) : undefined
      }
      model={
        selection && (
          <ModelOptionsPicker
            provider={providerMark(selection.provider)}
            models={[{ id: selection.model, label: label(selection.model) }]}
            modelId={selection.model}
            effort={effort ? { valueId: effort, defaultId: effort } : undefined}
            options={[]}
            disabledReason={sessionOptionsFixedReason}
            onModelChange={ignore}
            onEffortChange={ignore}
            onFastChange={ignore}
            onOptionChange={ignore}
          />
        )
      }
      request={
        selected && (
          <OpenSessionDock
            controller={side}
            view={view}
            storageError={undefined}
            modelLabel={label}
            questions={view.conversation?.questions ?? []}
            versionNotice={null}
            onInspect={ignore}
          />
        )
      }
      history={timeline}
    />
  )
}
