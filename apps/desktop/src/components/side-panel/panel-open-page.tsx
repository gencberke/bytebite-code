import { FolderTree, GitCompareArrows, type LucideIcon } from 'lucide-react'
import { ChangeCounts } from '@/components/session-timeline/change-counts'
import { Kbd } from '@/components/ui/kbd'
import { RowButton } from '@/components/ui/row-button'
import type { PanelOpenItemView } from './panel-tabs-view'

const icons: Record<PanelOpenItemView['id'], LucideIcon> = { changes: GitCompareArrows, files: FolderTree }
/** T3 Code's launcher keys, as the approved tool list has them. */
const keys: Record<PanelOpenItemView['id'], string> = { changes: 'D', files: 'F' }

/**
 * Pending design (GEN-250, D-62): what "+" opens, and the panel when nothing else is open; the
 * successor of the approved tool list. After the Codex app's new-tab page (owner reference,
 * 2026-11-24): an "Open" group of quiet tiles, each with what it holds now and its letter key.
 */
export function PanelOpenPage({ items, onOpen }: { items: PanelOpenItemView[]; onOpen: (id: PanelOpenItemView['id']) => void }) {
  return (
    <div role="group" aria-labelledby="panel-open-heading" className="flex flex-col gap-2 px-3 pt-2 pb-3">
      <h2 id="panel-open-heading" className="text-xs text-muted-foreground">
        Open
      </h2>
      <ul className="grid grid-cols-2 gap-2">
        {items.map((item) => {
          const Icon = icons[item.id]
          return (
            <li key={item.id} className="min-w-0">
              <RowButton onClick={() => onOpen(item.id)} className="flex-col items-start gap-3 rounded-lg bg-inset p-3">
                <span className="flex w-full items-center justify-between text-muted-foreground">
                  <Icon aria-hidden="true" className="size-4" />
                  <Kbd aria-hidden="true">{keys[item.id]}</Kbd>
                </span>
                <span className="flex w-full min-w-0 flex-col gap-0.5">
                  <span className="text-row text-foreground">{item.title}</span>
                  <span className="flex min-w-0 items-center gap-1.5 text-xs text-muted-foreground tabular-nums">
                    <span className="truncate">{item.summary}</span>
                    {item.counts ? <ChangeCounts {...item.counts} /> : null}
                  </span>
                </span>
              </RowButton>
            </li>
          )
        })}
      </ul>
    </div>
  )
}
