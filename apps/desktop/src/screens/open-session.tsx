import { memo, useMemo, useSyncExternalStore, type ReactNode } from 'react'
import type { AttachmentPreviewTarget } from '@/app-source/attachment-source'
import type { ProviderState } from '@/app-source/provider-source'
import type { SessionController } from '@/app/session-controller'
import { SessionView, type TaskNavigation } from '@/components/session-view/session-view'
import type { DraftState, HistoryItem } from '@/generated/contracts'
import { SessionScene } from '@/components/session-view/session-scene'
import { useChosenScene } from './custom-scenes'
import type { ModelLabel } from './model-labels'
import { OpenSessionDock } from './open-session-dock'
import { OpenSessionTimeline } from './open-session-timeline'
import { providerTarget, versionNoticeOf, type VersionWarnings } from './provider-target'
import { shownBlock } from './session-composer'
import { SenderSessions } from './message-sender'
import { SessionBackgroundTasks } from './session-background-tasks'
import { SessionSubagentNotch } from './session-subagent-notch'
import { useSessionFind, type FindOpening } from '@/app/use-session-find'
import { SessionFind } from '@/components/session-search/session-find'
import { useSessionPaging } from './use-session-paging'

/** The selected Session's timeline and docks; it renders when that Session's live record changes. */
export const OpenSession = memo(function OpenSession({
  controller,
  providers,
  setup,
  storageError,
  inspectorOpen,
  taskRequest,
  find,
  managed,
  notices,
  modelLabelFor,
  onOpenChanges,
  onOpenSubagent,
  selectedSubagentId,
  subagentsOpen,
  savedMessageAttachments,
  onInspect,
  versionWarnings,
  sceneMoving,
  composer
}: {
  controller: SessionController
  providers: ProviderState | undefined
  setup: DraftState | null | undefined
  storageError: string | null | undefined
  inspectorOpen?: boolean
  taskRequest?: TaskNavigation
  find?: FindOpening
  managed: boolean
  notices: ReactNode
  modelLabelFor: (defaultInstance?: string) => ModelLabel
  onOpenChanges?: () => void
  /** Opens the side panel's Subagents tab on a child, or on its list (GEN-308). */
  onOpenSubagent?: (childItemId?: string) => void
  selectedSubagentId?: string
  /** The Subagents tab is in front. */
  subagentsOpen: boolean
  savedMessageAttachments: (message: HistoryItem, inheritedFrom?: string) => ReactNode
  onInspect: (target: AttachmentPreviewTarget) => void
  versionWarnings: VersionWarnings
  /** Whether a scene behind the conversation may move: this pane is in use and nothing covers it. */
  sceneMoving: boolean
  composer: ReactNode
}) {
  const view = useSyncExternalStore(controller.selectedSession.subscribe, controller.selectedSession.read)
  const { selected, conversation, work: control } = view
  const session = view.control?.summary
  const target = providerTarget(controller, providers, selected, session, setup)
  const versionNotice = versionNoticeOf(controller, target, versionWarnings)
  const modelLabel = useMemo(() => modelLabelFor(target.instanceId), [modelLabelFor, target.instanceId])
  const search = useSessionFind(controller, view, find)
  const paging = useSessionPaging(view.timeline, controller, taskRequest ?? search.navigation)
  // A delegated child's question shows in its parent, where the user follows the child (GEN-69).
  const questions = useMemo(
    () =>
      conversation?.questions.filter(
        (request) => request.sessionId === selected || request.parentSessionId === selected
      ) ?? [],
    [conversation?.questions, selected]
  )
  const block = useMemo(() => shownBlock(view.block, !!control), [view.block, control])
  const { inSessions, scene, movement, strength, behindText } = useChosenScene(controller.source, 'session')
  return (
    <SenderSessions.Provider value={controller}>
      <SessionScene
        inspectorOpen={inspectorOpen}
        view={inSessions && scene !== 'none' ? { scene, movement, strength, behindText } : undefined}
        moving={sceneMoving}
      >
        <SessionView
          key={JSON.stringify([controller.source.draftScope, selected])}
          sessionId={selected}
          readingPositions={controller.readingPositions}
          history={paging}
          findBar={search.bar && <SessionFind {...search.bar} />}
          match={search.match}
          latestRequest={view.latestRequest}
          timeline={
            <OpenSessionTimeline
              controller={controller}
              view={view}
              notices={notices}
              managed={managed}
              modelLabel={modelLabel}
              questions={questions}
              block={block}
              onOpenChanges={onOpenChanges}
              onOpenSubagent={onOpenSubagent}
              selectedSubagentId={selectedSubagentId}
              savedMessageAttachments={savedMessageAttachments}
            />
          }
          dock={
            <OpenSessionDock
              controller={controller}
              view={view}
              storageError={storageError}
              modelLabel={modelLabel}
              questions={questions}
              versionNotice={versionNotice}
              notch={
                view.timeline && onOpenSubagent ? (
                  <SessionBackgroundTasks.Provider value={controller}>
                    <SessionSubagentNotch
                      controller={controller}
                      history={view.timeline}
                      control={view.control}
                      tabOpen={subagentsOpen}
                      onOpen={() => onOpenSubagent()}
                    />
                  </SessionBackgroundTasks.Provider>
                ) : undefined
              }
              onInspect={onInspect}
            />
          }
          composer={composer}
        />
      </SessionScene>
    </SenderSessions.Provider>
  )
})
