import { SideChatPane, sideChatLabel } from './side-chat-pane'
import { useCallback, useMemo, useSyncExternalStore, type ComponentProps } from 'react'
import type { WorkspaceChangesState } from '@/app-source/workspace-changes-source'
import type { WorkspaceFilesSource } from '@/app-source/workspace-files-source'
import { useWorkspaceFiles } from '@/app-source/use-workspace-files'
import { FileBrowser } from '@/components/files-panel/file-browser'
import { FileTree } from '@/components/files-panel/file-tree'
import { FileViewer } from '@/components/files-panel/file-viewer'
import { FilesActions, FileTabNotice } from '@/components/files-panel/files-actions'
import { filesTitle, fileTabLimitNotice, unnamedWorkspace } from '@/components/files-panel/files-wording'
import type { FileTreeRowView } from '@/components/files-panel/files-view'
import { workspaceTreeReader } from './workspace-files-mapping'
import { workspaceFileView } from './file-viewer-mapping'
import type { SessionController } from '@/app/session-controller'
import { ChangesPanel, ChangesRefreshButton } from '@/components/changes-panel/changes-panel'
import { PanelOpenPage } from '@/components/side-panel/panel-open-page'
import { PanelTabs } from '@/components/side-panel/panel-tabs'
import type { PanelTabView } from '@/components/side-panel/panel-tabs-view'
import { useRecentFiles, type useSidePanel } from '@/components/side-panel/use-side-panel'
import { newTabTitle, subagentsTitle } from '@/components/side-panel/panel-tool-wording'
import { WithSubagentSummary } from './session-inspector-pane'
import { subagentCountsLabel } from '@/components/session-timeline/child-work-wording'
import { changesOpenItem } from './side-panel-mapping'
import { SessionEditorNotice } from './session-editor-notice'
import { workspaceChangesCounts, workspaceChangesView } from './workspace-changes-mapping'
import { childWaitingKey, childWaitingOf } from './child-work-mapping'
import { SessionBackgroundTasks } from './session-background-tasks'
import type { ModelLabel } from './model-labels'
import { SenderSessions } from './message-sender'
import { SubagentsPane } from './subagents-pane'
import { HistoryContent } from '@/components/session-timeline/history-content'
import { fileNameOf } from '@/lib/path-names'

const unsubscribe = () => () => undefined
const basename = (path: string) => fileNameOf(path) || path

export function SidePanelPane({
  controller,
  selected,
  modelLabelFor,
  sidePanel
}: {
  controller: SessionController
  selected: string
  modelLabelFor: (instance?: string) => ModelLabel
  sidePanel: ReturnType<typeof useSidePanel>
}) {
  const chatTitle = useSyncExternalStore(controller.sideChats.subscribe, () =>
    sideChatLabel(controller.sideChats.read(selected), true)
  )
  const chatStatus = useSyncExternalStore(controller.sideChats.subscribe, () =>
    sideChatLabel(controller.sideChats.read(selected), false)
  )
  const draftAvailable = useSyncExternalStore(
    controller.composer.subscribe,
    () => !controller.composer.editing() && !controller.composerStatus.sending
  )
  const canComment = useSyncExternalStore(controller.composerView.subscribe, () => {
    const view = controller.composerView.read()
    return view.selected === selected && !view.session?.archive && view.block?.kind !== 'archived'
  })
  const workspaceChanges = controller.source.workspaceChanges
  const subscribeChanges = useCallback(
    (listener: () => void) => workspaceChanges?.subscribe(listener) ?? unsubscribe(),
    [workspaceChanges]
  )
  const changes = useSyncExternalStore(subscribeChanges, () => workspaceChanges?.read())
  const current = changes?.sessionId === selected ? changes : undefined
  const changesView = useMemo(() => workspaceChangesView(current), [current])
  const source = controller.source.workspaceFiles
  const active = sidePanel.tabs.find((tab) => tab.id === sidePanel.activeTabId)
  useWorkspaceFiles(
    source,
    active?.kind === 'files' || active?.kind === 'new'
      ? { kind: 'files', sessionId: selected }
      : active?.kind === 'file'
        ? { ...active, sessionId: selected }
        : undefined,
    selected
  )
  useSyncExternalStore(source?.subscribe ?? unsubscribe, () => source?.version())
  const settings = controller.source.settings
  const subscribeSettings = useCallback(
    (listener: () => void) => settings?.subscribe(listener) ?? unsubscribe(),
    [settings]
  )
  const editor = useSyncExternalStore(subscribeSettings, () => settings?.read().committed.editor)
  const tree = source?.tree(selected)
  const readPaths = controller.source.readWorkspaceMentions
  const root = tree?.workspace
  const findFiles = useMemo(
    () =>
      readPaths && root && !tree?.unavailable
        ? async () => {
            const paths = await readPaths(selected, root)
            return paths ? { ...paths, folders: [] } : null
          }
        : undefined,
    [readPaths, root, selected, tree?.unavailable]
  )
  const preview = active?.kind === 'file' ? source?.file(selected, active.path) : undefined
  const openPath = (path: string, deleted = false) => {
    source?.selectPath(selected, path)
    sidePanel.showFile({ path, deleted })
  }
  const openRow = (row: FileTreeRowView) => {
    if (row.action) {
      if (row.action.kind === 'error') source?.refreshFolder(selected, row.action.folder)
      else if (row.action.kind === 'more') source?.loadMore(selected, row.action.folder)
    } else {
      openPath(row.id, row.change === 'deleted')
    }
  }
  // Only what the Subagents tab shows, so the rest of the Session's updates leave the panel be.
  const selectedSession = controller.selectedSession
  const history = useSyncExternalStore(selectedSession.subscribe, () => {
    const timeline = selectedSession.read().timeline
    return timeline?.scope.sessionId === selected ? timeline : undefined
  })
  const provider = useSyncExternalStore(
    selectedSession.subscribe,
    () => selectedSession.read().control?.summary.provider ?? ''
  )
  const providerInstance = useSyncExternalStore(
    selectedSession.subscribe,
    () => selectedSession.read().control?.summary.providerInstance
  )
  const waitingKey = useSyncExternalStore(selectedSession.subscribe, () => {
    const view = selectedSession.read()
    return view.workEndedUnsaved
      ? childWaitingKey([])
      : childWaitingKey(view.control?.pendingRequests ?? [], view.control?.summary.childRequests)
  })
  const waiting = useMemo(() => childWaitingOf(waitingKey), [waitingKey])
  // A delegated child opens as its own Session, while it still exists (GEN-69).
  const sessionIds = useSyncExternalStore(controller.frame.subscribe, () => controller.frame.read().sessionIds)
  const openChildSession = useCallback(
    (sessionId: string) => (sessionIds.includes(sessionId) ? () => void controller.select(sessionId) : undefined),
    [controller, sessionIds]
  )
  const branch = useSyncExternalStore(selectedSession.subscribe, () => {
    const control = selectedSession.read().control
    return control?.sessionId === selected ? control.checkout?.label : undefined
  })
  const recent = useRecentFiles(selected, active?.kind === 'file' && !active.transient ? active : undefined)
  const paths = new Map(recent)
  if (active?.kind === 'new') {
    for (const tab of sidePanel.tabs) {
      if (tab.kind === 'file' && !tab.transient) paths.set(tab.path, !!tab.deleted)
    }
    for (const folder of tree?.folders.values() ?? []) {
      for (const entry of folder.page?.entries ?? []) {
        if (entry.kind === 'file' || entry.kind === 'deleted') paths.set(entry.path, entry.kind === 'deleted')
      }
    }
    const data = current?.snapshot?.data
    if (data?.kind === 'ready') for (const file of data.files) paths.set(file.path, file.change === 'deleted')
  }
  const counts = workspaceChangesCounts(current)
  const item = changesOpenItem(current, counts)
  const showingChanges = sidePanel.activeTabId === 'changes'
  const refreshing = !current || current.pending || Boolean(current.countsOnly)
  const tabs: PanelTabView[] = sidePanel.tabs.flatMap((tab): PanelTabView[] => {
    if (tab.kind === 'changes')
      return [{ id: 'changes', kind: 'changes', title: item.title, files: counts?.files, truncated: counts?.truncated }]
    if (tab.kind === 'side-chat') return [{ ...tab, title: chatTitle }]
    if (tab.kind === 'new') return [{ ...tab, title: newTabTitle }]
    if (source && tab.kind === 'files') return [{ ...tab, kind: 'files', id: 'files', title: filesTitle }]
    if (source && tab.kind === 'file') return [{ ...tab, title: basename(tab.path) }]
    if (tab.kind === 'subagents') return [{ id: 'subagents', kind: 'subagent', title: subagentsTitle }]
    return []
  })
  const currentId = tabs.some((tab) => tab.id === sidePanel.activeTabId) ? sidePanel.activeTabId : 'new'
  const hasNew = tabs.some((tab) => tab.kind === 'new')
  if (currentId === 'new' && !hasNew) tabs.push({ id: 'new', kind: 'new', title: newTabTitle })
  return (
    <PanelTabs
      tabs={tabs}
      currentId={currentId}
      onSelect={sidePanel.selectTab}
      onCloseTab={(id) =>
        id === 'side-chat'
          ? void controller.sideChats.discard(selected)
          : id === 'new' && !hasNew
            ? sidePanel.close()
            : sidePanel.closeTab(id)
      }
      onMoveTab={sidePanel.moveTab}
      onNewTab={sidePanel.showNew}
      onClosePanel={sidePanel.close}
      actions={
        showingChanges && workspaceChanges ? (
          <ChangesRefreshButton refreshing={refreshing} onRefresh={workspaceChanges.refresh} />
        ) : null
      }
    >
      {sidePanel.fileLimitReached ? <FileTabNotice message={fileTabLimitNotice} /> : null}
      {active?.kind === 'file' && controller.source.editor ? (
        <div className="px-2 pt-2 empty:hidden">
          <SessionEditorNotice
            source={controller.source.editor}
            sessionId={selected}
            origin="panel"
            filePath={active.path}
            onRetry={controller.retryEditor}
          />
        </div>
      ) : null}
      {workspaceChanges && tabs.some((tab) => tab.kind === 'changes') && (
        <ChangesPanel
          key={selected}
          visible={showingChanges}
          branch={branch}
          state={changesView}
          draftAvailable={draftAvailable}
          onRetry={workspaceChanges.refresh}
          onAddComment={
            canComment
              ? (comment) => !controller.read().selectionPending && controller.composer.addComment(selected, comment)
              : undefined
          }
          onOpenFile={source ? (path, deleted) => sidePanel.showFile({ path, deleted }) : undefined}
        />
      )}
      {active?.kind === 'side-chat' ? (
        <SideChatPane key={selected} controller={controller} parent={selected} modelLabelFor={modelLabelFor} />
      ) : active?.kind === 'subagents' ? (
        // The tab waits for the Session's history rather than showing the Open page.
        !history ? (
          <HistoryContent view={{ pending: true }} onRetry={() => undefined} />
        ) : (
          <SessionBackgroundTasks.Provider value={controller}>
            <SenderSessions.Provider value={controller}>
              <SubagentsPane
                key={selected}
                history={history}
                provider={provider}
                modelLabel={modelLabelFor(providerInstance)}
                waiting={waiting}
                selectedId={active.childId}
                onSelect={sidePanel.showSubagent}
                onBack={() => sidePanel.showSubagent()}
                childHistories={controller.childHistories}
                onOpenSession={openChildSession}
              />
            </SenderSessions.Provider>
          </SessionBackgroundTasks.Provider>
        )
      ) : showingChanges && workspaceChanges ? null : active?.kind === 'files' && source && tree ? (
        <FileBrowser
          key={selected}
          load={findFiles}
          initialSearch={tree.search}
          rememberSearch={(query) => source.rememberTreeSearch(selected, query)}
          onOpen={openPath}
          actions={
            <FilesActions
              refreshing={[...tree.folders.values()].some((folder) => folder.pending)}
              canCollapse={tree.expanded.size > 0}
              refresh={() => {
                // The tree's Git marks come from Changes, so both read the workspace again.
                source.refreshFiles(selected)
                workspaceChanges?.refresh()
              }}
              collapse={() => source.collapseFolders(selected)}
            />
          }
        >
          <PanelFileTree
            tree={tree}
            changes={current}
            initialScrollTop={tree.scrollTop}
            onScrollTop={(top) => source.rememberTreeScroll(selected, top)}
            onToggle={(row) => source.toggleFolder(selected, row.id)}
            onOpen={openRow}
            onRetry={() => source.refreshFiles(selected)}
            onRetryFolder={(row) => source.refreshFolder(selected, row.id)}
          />
        </FileBrowser>
      ) : active?.kind === 'file' && source ? (
        <FileViewer
          key={JSON.stringify([selected, active.path])}
          view={workspaceFileView(active, preview, editor, tree?.unavailable)}
          sessionId={selected}
          mediaUrl={controller.source.audioUrl}
          readRange={controller.source.readDocumentRange}
          openPage={controller.source.openPagePreview}
          position={{
            anchor: preview?.anchor,
            reveal:
              active.line === undefined ||
              !preview?.result ||
              preview.pending ||
              preview.positionedReveal !== (active.reveal ?? 0) ||
              preview.handledReveal === (active.reveal ?? 0)
                ? undefined
                : (active.reveal ?? 0),
            remember: (anchor, reveal) => source.rememberFilePosition(selected, active.path, anchor, reveal)
          }}
          onWrapChange={(wrap) => source.setWrap(selected, active.path, wrap)}
          onTableSourceChange={(show) => source.setTableSource(selected, active.path, show)}
          onModeChange={(mode) => source.setMode(selected, active.path, mode)}
          onRetry={() => source.refreshFile(selected, active.path)}
          onOpenInEditor={
            controller.source.editor
              ? () => controller.openEditor({ path: active.path, line: active.line, column: active.column }, 'panel')
              : undefined
          }
        />
      ) : (
        <WithSubagentSummary history={history} latest={undefined}>
          {(summary) => (
            <PanelOpenPage
              sideChat={
                controller.source.createPane && controller.source.sidePanels && canComment
                  ? { summary: chatStatus, onOpen: () => controller.sideChats.open(selected) }
                  : undefined
              }
              items={[
                ...(workspaceChanges ? [item] : []),
                ...(tree
                  ? [
                      {
                        id: 'files' as const,
                        title: filesTitle,
                        detail: tree.workspace ?? undefined,
                        summary: basename(tree.workspace ?? '') || unnamedWorkspace
                      }
                    ]
                  : []),
                {
                  id: 'subagents',
                  title: subagentsTitle,
                  summary: summary && (summary.active || summary.done) ? subagentCountsLabel(summary) : ''
                }
              ]}
              paths={[...paths.keys()]}
              onOpenFile={source ? (path) => sidePanel.showFile({ path, deleted: paths.get(path) }) : undefined}
              onOpen={(id) => (id === 'subagents' ? sidePanel.showSubagent() : sidePanel.showTool(id))}
            />
          )}
        </WithSubagentSummary>
      )}
    </PanelTabs>
  )
}

/** The last listing belongs to the open tree. Switching tabs or Sessions releases its rows. */
function PanelFileTree({
  tree,
  changes,
  ...props
}: Omit<ComponentProps<typeof FileTree>, 'state'> & {
  tree: ReturnType<WorkspaceFilesSource['tree']>
  changes?: WorkspaceChangesState
}) {
  const readTree = useMemo(workspaceTreeReader, [])
  return <FileTree {...props} state={readTree(tree, changes)} />
}
