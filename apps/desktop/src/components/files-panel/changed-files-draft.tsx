// DRAFT, not approved (owner asked for it on 2027-01-01): uncommitted work lives in Files. One
// button beside the search narrows the tree to what changed, whoever changed it.
import { useState } from 'react'
import { ChangeCounts } from '@/components/session-timeline/change-counts'
import { Button } from '@/components/ui/button'
import { IconButton } from '@/components/ui/icon-button'
import { ArrowRotateCwIcon, CompareIcon, SearchIcon } from '@/components/ui/icons'
import { Input } from '@/components/ui/input'
import { RowButton } from '@/components/ui/row-button'
import { cn } from '@/lib/class-names'
import { fileGlyph } from './file-glyph'
import { FileTree } from './file-tree'
import { treeRows } from './files-samples'

type ChangedFile = { path: string; additions: number; deletions: number; letter: 'M' | 'A' | 'D' }

const changed: { folder: string; files: ChangedFile[] }[] = [
  {
    folder: 'apps/desktop/src/app',
    files: [{ path: 'appearance-root.ts', additions: 7, deletions: 2, letter: 'M' }]
  },
  {
    folder: 'apps/desktop/src/components/side-panel',
    files: [
      { path: 'panel-tabs.tsx', additions: 64, deletions: 0, letter: 'A' },
      { path: 'side-panels.ts', additions: 12, deletions: 31, letter: 'M' }
    ]
  },
  {
    folder: '',
    files: [
      { path: 'Cargo.lock', additions: 3, deletions: 3, letter: 'M' },
      { path: 'old-notes.md', additions: 0, deletions: 18, letter: 'D' }
    ]
  }
]
const files = changed.flatMap((group) => group.files)
const sum = (side: 'additions' | 'deletions') => files.reduce((total, file) => total + file[side], 0)
const tone = {
  M: 'text-git-decoration-modified',
  A: 'text-git-decoration-added',
  D: 'text-git-decoration-deleted'
}
const word = { M: 'Modified', A: 'Added', D: 'Deleted' }

export function ChangedFilesDraft({ initialOnlyChanged = false }: { initialOnlyChanged?: boolean }) {
  const [onlyChanged, setOnlyChanged] = useState(initialOnlyChanged)
  return (
    <div className="flex min-h-0 flex-1 flex-col bg-editor-surface">
      <div className="flex shrink-0 items-center gap-1 px-2 py-1">
        <div className="flex h-control-sm min-w-0 flex-1 items-center gap-1.5 rounded-md bg-inset px-2 focus-field-within">
          <SearchIcon className="size-3.5 shrink-0 text-muted-foreground" />
          <Input variant="plain" className="h-full" placeholder="Find a file" aria-label="Find a file" />
        </div>
        <Button
          size="sm"
          variant="ghost"
          aria-pressed={onlyChanged}
          onClick={() => setOnlyChanged(!onlyChanged)}
          className={cn(onlyChanged ? 'bg-accent' : 'text-muted-foreground')}
        >
          <CompareIcon />
          Changed
          <span className="text-xs text-muted-foreground tabular-nums">{files.length}</span>
        </Button>
        <IconButton size="sm" label="Refresh files" className="text-muted-foreground">
          <ArrowRotateCwIcon />
        </IconButton>
      </div>
      {onlyChanged ? (
        <div className="min-h-0 flex-1 overflow-y-auto px-1 pb-4">
          {changed.map(({ folder, files: rows }) => (
            <section key={folder} aria-label={folder || 'Workspace root'} className="pt-2">
              <p title={folder} className="truncate px-2 py-1 text-xs text-muted-foreground">
                {folder || 'Workspace root'}
              </p>
              {rows.map(({ path, additions, deletions, letter }) => {
                const Glyph = fileGlyph(path)
                return (
                  <RowButton key={path} className="h-control-sm gap-1.5 px-2 text-row">
                    <Glyph className="size-4 shrink-0 text-muted-foreground" />
                    <span className={cn('min-w-0 flex-1 truncate', letter === 'D' && 'line-through')}>{path}</span>
                    <ChangeCounts additions={additions} deletions={deletions} />
                    <span title={word[letter]} className={cn('w-4 text-center font-mono font-medium', tone[letter])}>
                      {letter}
                    </span>
                  </RowButton>
                )
              })}
            </section>
          ))}
          <p className="flex items-center gap-2 px-2 pt-4 text-xs text-muted-foreground">
            {files.length} files not committed
            <ChangeCounts additions={sum('additions')} deletions={sum('deletions')} />
          </p>
        </div>
      ) : (
        <FileTree state={{ kind: 'ready', rows: treeRows }} />
      )}
    </div>
  )
}
