import { useState } from 'react'
import {
  CompareIcon,
  FoldersIcon,
  RobotIcon,
  SearchIcon,
  FileDocumentIcon,
  type IconComponent
} from '@/components/ui/icons'
import { Input } from '@/components/ui/input'
import { RowButton } from '@/components/ui/row-button'
import type { PanelOpenItemView } from './panel-tabs-view'

const icons: Record<PanelOpenItemView['id'], IconComponent> = {
  changes: CompareIcon,
  files: FoldersIcon,
  subagents: RobotIcon
}

export function PanelOpenPage({
  items,
  onOpen,
  recent = [],
  paths = [],
  onOpenFile
}: {
  items: PanelOpenItemView[]
  onOpen: (id: PanelOpenItemView['id']) => void
  recent?: string[]
  paths?: string[]
  onOpenFile?: (path: string) => void
}) {
  const [search, setSearch] = useState('')
  const query = search.trim().toLowerCase()
  const matches = query ? paths.filter((path) => path.toLowerCase().includes(query)).slice(0, 50) : recent
  return (
    <div
      data-slot="panel-open-page"
      role="group"
      aria-label="Open"
      className="flex min-h-0 flex-1 flex-col gap-4 overflow-y-auto p-4"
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
              if (event.key === 'Enter' && !event.nativeEvent.isComposing && matches[0]) onOpenFile(matches[0])
            }}
          />
        </div>
      )}
      {!query && (
        <>
          <h2 className="text-row text-muted-foreground">Open</h2>
          <ul className="flex flex-col gap-1">
            {items.map((item) => {
              const Icon = icons[item.id]
              return (
                <li key={item.id} className="min-w-0">
                  <RowButton onClick={() => onOpen(item.id)} className="h-control-lg px-2 text-row">
                    <Icon className="size-4 shrink-0 text-muted-foreground" />
                    {item.title}
                    <span className="ml-auto truncate text-xs text-muted-foreground">{item.summary}</span>
                    {item.counts && (
                      <span className="sr-only">
                        {item.counts.additions} added, {item.counts.deletions} removed
                      </span>
                    )}
                  </RowButton>
                </li>
              )
            })}
          </ul>
        </>
      )}
      {onOpenFile && (
        <div>
          <h3 className="mb-1 text-xs text-muted-foreground">{query ? 'Matching files' : 'Recent files'}</h3>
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
              {query ? 'No matching files' : 'No recent files'}
            </p>
          )}
          {query && (
            <p className="py-2 text-xs text-muted-foreground">
              Searching recent files, changes and folders loaded in Files.
            </p>
          )}
        </div>
      )}
    </div>
  )
}
