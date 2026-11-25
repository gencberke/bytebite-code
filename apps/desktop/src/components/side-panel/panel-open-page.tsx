import { CompareIcon, FoldersIcon, type IconComponent } from '@/components/ui/icons'
import { ChangeCounts } from '@/components/session-timeline/change-counts'
import { RowButton } from '@/components/ui/row-button'
import type { PanelOpenItemView } from './panel-tabs-view'

const icons: Record<PanelOpenItemView['id'], IconComponent> = { changes: CompareIcon, files: FoldersIcon }

/** The Open page offers the available tabs and summarizes what each contains. */
export function PanelOpenPage({
  items,
  onOpen
}: {
  items: PanelOpenItemView[]
  onOpen: (id: PanelOpenItemView['id']) => void
}) {
  return (
    <div
      data-slot="panel-open-page"
      role="group"
      aria-labelledby="panel-open-heading"
      className="flex flex-col gap-3 p-4"
    >
      <h2 id="panel-open-heading" className="px-1 text-xs text-muted-foreground">
        Open
      </h2>
      <ul className="grid grid-cols-2 gap-2">
        {items.map((item) => {
          const Icon = icons[item.id]
          return (
            <li key={item.id} className="min-w-0">
              {/* A tile separates by tone alone; the icon leads and the name and summary settle at its foot. */}
              <RowButton
                onClick={() => onOpen(item.id)}
                className="min-h-24 flex-col items-start justify-between gap-4 rounded-xl bg-inset p-4"
              >
                <Icon aria-hidden="true" className="size-4 text-muted-foreground" />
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
