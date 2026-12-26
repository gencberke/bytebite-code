import { useState } from 'react'
import {
  ChatsIcon,
  CompareIcon,
  FoldersIcon,
  RobotIcon,
  SearchIcon,
  FileDocumentIcon,
  type IconComponent
} from '@/components/ui/icons'
import { ChangeCounts } from '@/components/session-timeline/change-counts'
import { Input } from '@/components/ui/input'
import { RowButton } from '@/components/ui/row-button'
import type { PanelOpenItemView } from './panel-tabs-view'

const icons: Record<PanelOpenItemView['id'], IconComponent> = {
  changes: CompareIcon,
  files: FoldersIcon,
  subagents: RobotIcon
}

const searchPath = (path: string) => path.replaceAll('\\', '/').toLowerCase()

export function PanelOpenPage({
  items,
  onOpen,
  paths = [],
  onOpenFile,
  sideChat
}: {
  items: PanelOpenItemView[]
  onOpen: (id: PanelOpenItemView['id']) => void
  sideChat?: { summary: string; onOpen: () => void }
  paths?: string[]
  onOpenFile?: (path: string) => void
}) {
  const [search, setSearch] = useState('')
  const query = searchPath(search.trim())
  const matches = query ? paths.filter((path) => searchPath(path).includes(query)).slice(0, 50) : []
  return (
    <div
      data-slot="panel-open-page"
      role="group"
      aria-label="Open"
      className="flex min-h-0 flex-1 flex-col gap-2 overflow-y-auto p-4"
    >
      {onOpenFile && (
        <div className="flex h-control-lg shrink-0 items-center gap-2 rounded-md bg-inset px-3 focus-field-within">
          <SearchIcon className="size-4 shrink-0 text-muted-foreground" />
          <Input
            variant="plain"
            aria-label="Search files"
            placeholder="Search files"
            value={search}
            onChange={(event) => setSearch(event.target.value)}
            onKeyDown={(event) => {
              if (event.nativeEvent.isComposing) return
              if (event.key === 'Escape' && search) {
                event.stopPropagation()
                setSearch('')
              }
              if (event.key === 'Enter' && matches[0]) onOpenFile(matches[0])
            }}
          />
        </div>
      )}
      {!query && (
        <ul className="my-auto flex shrink-0 flex-col gap-1">
          {items.map((item) => {
            const Icon = icons[item.id]
            return (
              <li key={item.id} className="min-w-0">
                <RowButton
                  onClick={() => onOpen(item.id)}
                  title={item.detail || item.summary}
                  className="h-control-lg px-2 text-row"
                >
                  <Icon className="size-4 shrink-0 text-muted-foreground" />
                  <span className="shrink-0">{item.title}</span>
                  <span className="ml-auto truncate text-xs tabular-nums text-muted-foreground">{item.summary}</span>
                  {item.counts && <ChangeCounts {...item.counts} />}
                </RowButton>
              </li>
            )
          })}
          {sideChat && (
            <li className="min-w-0">
              <RowButton onClick={sideChat.onOpen} className="h-control-lg px-2 text-row">
                <ChatsIcon className="size-4 shrink-0 text-muted-foreground" />
                <span className="shrink-0">Side chat</span>
                <span className="ml-auto truncate text-xs text-muted-foreground">{sideChat.summary}</span>
              </RowButton>
            </li>
          )}
        </ul>
      )}
      {query && onOpenFile && (
        <div>
          <h3 className="mb-1 text-xs text-muted-foreground">Matching files</h3>
          {matches.map((path) => (
            <RowButton key={path} className="h-control-md px-2 text-row" onClick={() => onOpenFile(path)}>
              <FileDocumentIcon className="size-4 shrink-0 text-muted-foreground" />
              <span title={path} className="truncate">
                {path}
              </span>
            </RowButton>
          ))}
          {!matches.length && (
            <p role="status" className="py-2 text-row text-muted-foreground">
              No matching files
            </p>
          )}
          <p className="py-2 text-xs text-muted-foreground">
            Search includes opened files, changes and loaded folders.
          </p>
        </div>
      )}
    </div>
  )
}
