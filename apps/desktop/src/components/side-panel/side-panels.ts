export type PanelTool = 'side-chat' | 'changes' | 'files' | 'subagents'
export type FileTabTarget = {
  path: string
  line?: number
  endLine?: number
  column?: number
  reveal?: number
  deleted?: boolean
  transient?: boolean
}
export type SidePanelTab =
  | { id: 'side-chat'; kind: 'side-chat' }
  | { id: 'changes' | 'files'; kind: 'changes' | 'files' }
  /** The Session's subagents (GEN-308): the list, or one child's detail when `childId` is set. */
  | { id: 'subagents'; kind: 'subagents'; childId?: string }
  | ({ id: string; kind: 'file' } & FileTabTarget)
  | { id: 'new'; kind: 'new' }

export type SidePanel = { open: boolean; tabs: SidePanelTab[]; activeTabId: string; fileLimitReached?: boolean }
export type SidePanels = Record<string, SidePanel>

export const newPanelTab = { id: 'new', kind: 'new' } as const
export const fileTabId = (path: string) => `file:${path}`
export const fileTabLimit = 32
let revealSequence = 0

const closed: SidePanel = { open: false, tabs: [], activeTabId: '' }

export const sidePanelOf = (panels: SidePanels, sessionId: string) => panels[sessionId] ?? closed

const set = (panels: SidePanels, sessionId: string, panel: SidePanel): SidePanels => ({ ...panels, [sessionId]: panel })

export function toggleSidePanel(panels: SidePanels, sessionId: string): SidePanels {
  const panel = sidePanelOf(panels, sessionId)
  if (!panel.tabs.length) return showNewPanelTab(panels, sessionId)
  return set(panels, sessionId, { ...panel, open: !panel.open })
}

/** Show the panel on its current tab, or on the Open page when it has none. */
export function openSidePanel(panels: SidePanels, sessionId: string): SidePanels {
  const panel = sidePanelOf(panels, sessionId)
  if (panel.open) return panels
  return panel.tabs.length ? set(panels, sessionId, { ...panel, open: true }) : showNewPanelTab(panels, sessionId)
}

export function closeSidePanel(panels: SidePanels, sessionId: string): SidePanels {
  const panel = sidePanelOf(panels, sessionId)
  return panel.open ? set(panels, sessionId, { ...panel, open: false }) : panels
}

export function selectPanelTab(panels: SidePanels, sessionId: string, id: string): SidePanels {
  const panel = sidePanelOf(panels, sessionId)
  if (!panel.tabs.some((tab) => tab.id === id)) return panels
  if (panel.open && panel.activeTabId === id) return panels
  return set(panels, sessionId, { ...panel, open: true, activeTabId: id })
}

export function showNewPanelTab(panels: SidePanels, sessionId: string): SidePanels {
  const panel = sidePanelOf(panels, sessionId)
  if (panel.tabs.some((tab) => tab.kind === 'new')) return selectPanelTab(panels, sessionId, 'new')
  return set(panels, sessionId, { open: true, tabs: [...panel.tabs, newPanelTab], activeTabId: 'new' })
}

function showContentTab(panels: SidePanels, sessionId: string, target: SidePanelTab): SidePanels {
  const panel = sidePanelOf(panels, sessionId)
  const existing = panel.tabs.find((tab) => tab.id === target.id)
  const consumeNew = panel.activeTabId === 'new'
  if (existing && !consumeNew && target.kind !== 'file') return selectPanelTab(panels, sessionId, target.id)

  const tabs = panel.tabs.flatMap((tab) => {
    if (consumeNew && tab.kind === 'new') return existing ? [] : [target]
    if (tab.id === target.id && tab.kind === 'file' && target.kind === 'file') {
      if (target.line !== undefined) return [target]
      if (target.deleted !== undefined && target.deleted !== tab.deleted) return [{ ...tab, deleted: target.deleted }]
    }
    return [tab]
  })
  if (!existing && !consumeNew) tabs.push(target)
  return set(panels, sessionId, { open: true, tabs, activeTabId: target.id })
}

export function showPanelTool(panels: SidePanels, sessionId: string, tool: PanelTool): SidePanels {
  return showContentTab(
    panels,
    sessionId,
    tool === 'side-chat'
      ? { id: tool, kind: tool }
      : tool === 'subagents'
        ? { id: 'subagents', kind: 'subagents' }
        : { id: tool, kind: tool }
  )
}

/** Show the Subagents tab on one child's detail, or on its list when `childId` is absent. */
export function showSubagentTab(panels: SidePanels, sessionId: string, childId?: string): SidePanels {
  const shown = showPanelTool(panels, sessionId, 'subagents')
  const panel = sidePanelOf(shown, sessionId)
  const tabs = panel.tabs.map((tab) => (tab.kind === 'subagents' ? { ...tab, childId } : tab))
  return set(shown, sessionId, { ...panel, tabs })
}

export function togglePanelTool(panels: SidePanels, sessionId: string, tool: PanelTool): SidePanels {
  const panel = sidePanelOf(panels, sessionId)
  if (panel.open && panel.activeTabId === tool) return closeSidePanel(panels, sessionId)
  if (panel.tabs.some((tab) => tab.id === tool)) return selectPanelTab(panels, sessionId, tool)
  return showPanelTool(panels, sessionId, tool)
}

function needsTransientTab(path: string) {
  return (
    path.startsWith('/') ||
    path.startsWith('\\\\') ||
    path.includes('://') ||
    path.includes('\0') ||
    path.split('/').includes('..')
  )
}

export function canOpenFileTab(tabs: readonly SidePanelTab[], path: string): boolean {
  const files = tabs.filter((tab) => tab.kind === 'file')
  return (
    needsTransientTab(path) ||
    files.some((tab) => tab.path === path) ||
    files.filter((tab) => !tab.transient).length < fileTabLimit
  )
}

export function showFileTab(panels: SidePanels, sessionId: string, file: FileTabTarget): SidePanels {
  const panel = sidePanelOf(panels, sessionId)
  if (!canOpenFileTab(panel.tabs, file.path)) return panels
  const transient = file.transient || needsTransientTab(file.path)
  const current =
    transient || panel.fileLimitReached
      ? set(panels, sessionId, {
          ...panel,
          ...(panel.fileLimitReached ? { fileLimitReached: false } : {}),
          tabs: transient
            ? panel.tabs.filter((tab) => tab.kind !== 'file' || !tab.transient || tab.path === file.path)
            : panel.tabs
        })
      : panels
  return showContentTab(current, sessionId, {
    ...file,
    transient,
    ...(file.line === undefined ? {} : { reveal: ++revealSequence }),
    id: fileTabId(file.path),
    kind: 'file'
  })
}

export function closePanelTab(panels: SidePanels, sessionId: string, id: string): SidePanels {
  const panel = sidePanelOf(panels, sessionId)
  const index = panel.tabs.findIndex((tab) => tab.id === id)
  const closing = panel.tabs[index]
  if (!closing) return panels
  const tabs = panel.tabs.filter((tab) => tab.id !== id)
  if (!tabs.length) {
    return closing.kind === 'new'
      ? set(panels, sessionId, closed)
      : set(panels, sessionId, { ...panel, tabs: [newPanelTab], activeTabId: 'new' })
  }
  const activeTabId = panel.activeTabId === id ? ((tabs[index] ?? tabs[index - 1])?.id ?? 'new') : panel.activeTabId
  return set(panels, sessionId, {
    ...panel,
    ...(panel.fileLimitReached && closing.kind === 'file' ? { fileLimitReached: false } : {}),
    tabs,
    activeTabId
  })
}

/** Move to the destination's original index, keeping the same active tab. */
export function movePanelTab(panels: SidePanels, sessionId: string, id: string, destinationId: string): SidePanels {
  const panel = sidePanelOf(panels, sessionId)
  const from = panel.tabs.findIndex((tab) => tab.id === id)
  const to = panel.tabs.findIndex((tab) => tab.id === destinationId)
  const tab = panel.tabs[from]
  if (!tab || to < 0 || from === to) return panels
  const tabs = [...panel.tabs]
  tabs.splice(from, 1)
  tabs.splice(to, 0, tab)
  return set(panels, sessionId, { ...panel, tabs })
}
