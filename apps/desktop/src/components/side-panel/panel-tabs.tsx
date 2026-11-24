import { FolderTree, GitCompareArrows, SquareTerminal, X, type LucideIcon } from 'lucide-react'
import type { ReactNode } from 'react'
import { ChangeCounts } from '@/components/session-timeline/change-counts'
import { IconButton } from '@/components/ui/icon-button'
import { WorkingRing } from '@/components/ui/spinner'
import { Tabs, TabsContent, TabsList, TabsTrigger } from '@/components/ui/tabs'
import { Tooltip, TooltipContent, TooltipTrigger } from '@/components/ui/tooltip'
import type { PanelTabId, PanelTabView } from './panel-tabs-view'

const icons: Record<PanelTabId, LucideIcon> = { changes: GitCompareArrows, files: FolderTree, tasks: SquareTerminal }

type PanelTabsProps = {
  tabs: PanelTabView[]
  tab: PanelTabId
  onTabChange: (tab: PanelTabId) => void
  /**
   * The narrowest widths: each tab drops to its icon and its count, and its name stays its
   * accessible name and tooltip, as the composer's chips do when their labels stop fitting.
   */
  compact?: boolean
  /** The shown tab's own actions, before Close (Changes: Refresh). */
  actions?: ReactNode
  onClose: () => void
  /** What each tab shows. */
  panels: Record<PanelTabId, ReactNode>
}

/**
 * Pending design (GEN-250, D-62): the side panel as tabs, after T3 Code's right panel. The
 * strip replaces the tool list and its back button: the panel opens on the tab the Session
 * showed last, Changes the first time. The strip is the panel's header bar, so it drags the
 * window where nothing else sits.
 */
export function PanelTabs({ tabs, tab, onTabChange, compact = false, actions, onClose, panels }: PanelTabsProps) {
  return (
    <Tabs
      data-slot="panel-tabs"
      value={tab}
      onValueChange={(value) => onTabChange(value as PanelTabId)}
      activationMode="automatic"
      className="min-h-0 flex-1"
    >
      <header data-tauri-drag-region className="flex h-bar shrink-0 items-center gap-1 px-1.5">
        <TabsList aria-label="Side panel">
          {tabs.map((entry) => (
            <PanelTab key={entry.id} tab={entry} compact={compact} />
          ))}
        </TabsList>
        <div data-tauri-drag-region className="min-w-2 flex-1 self-stretch" />
        {actions}
        <IconButton size="sm" label="Close side panel" onClick={onClose} className="text-muted-foreground">
          <X />
        </IconButton>
      </header>
      {tabs.map((entry) => (
        <TabsContent key={entry.id} value={entry.id}>
          {panels[entry.id]}
        </TabsContent>
      ))}
    </Tabs>
  )
}

function PanelTab({ tab, compact }: { tab: PanelTabView; compact: boolean }) {
  const Icon = icons[tab.id]
  const name = accessibleName(tab)
  const trigger = (
    <TabsTrigger value={tab.id} aria-label={name}>
      {compact ? <Icon /> : <span>{tab.title}</span>}
      <TabSummary tab={tab} compact={compact} />
    </TabsTrigger>
  )
  if (!compact) return trigger
  return (
    <Tooltip>
      <TooltipTrigger asChild>{trigger}</TooltipTrigger>
      <TooltipContent side="bottom">{tab.title}</TooltipContent>
    </Tooltip>
  )
}

/** A tab's quiet count: files and lines for Changes, running tasks for Background tasks. */
function TabSummary({ tab, compact }: { tab: PanelTabView; compact: boolean }) {
  if (tab.changes && tab.changes.files > 0) {
    const { files, additions, deletions } = tab.changes
    return (
      <span aria-hidden="true" className="flex items-center gap-1.5 text-xs text-muted-foreground tabular-nums">
        {files}
        {!compact && additions !== undefined && deletions !== undefined ? (
          <ChangeCounts additions={additions} deletions={deletions} />
        ) : null}
      </span>
    )
  }
  if (tab.running) {
    return (
      <span aria-hidden="true" className="flex items-center gap-1 text-xs text-muted-foreground tabular-nums">
        <WorkingRing />
        {tab.running}
      </span>
    )
  }
  return null
}

function accessibleName(tab: PanelTabView) {
  if (tab.changes && tab.changes.files > 0) {
    const { files, additions, deletions } = tab.changes
    const lines = additions !== undefined && deletions !== undefined ? `, ${additions} added, ${deletions} removed` : ''
    return `${tab.title}, ${files === 1 ? '1 file' : `${files} files`}${lines}`
  }
  if (tab.running) return `${tab.title}, ${tab.running} running`
  return tab.title
}
