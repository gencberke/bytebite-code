import { ChevronRight, GitBranchPlus, SquareArrowOutUpRight } from 'lucide-react'
import { useState } from 'react'
import { Button } from '@/components/ui/button'
import { cn } from '@/lib/class-names'
import { ChangeCounts } from './change-counts'
import { DiffLines } from './diff-lines'
import type { FileChangeView } from './timeline-view'

const FIRST_FILES = 5

function splitPath(path: string) {
  const index = path.lastIndexOf('/')
  return index === -1 ? { name: path, dir: '' } : { name: path.slice(index + 1), dir: path.slice(0, index) }
}

function FileRow({ file, open, onToggle }: { file: FileChangeView; open: boolean; onToggle: () => void }) {
  const { name, dir } = splitPath(file.path)
  return (
    <div className="flex flex-col">
      <button
        type="button"
        aria-expanded={open}
        onClick={onToggle}
        className={cn(
          'flex h-7 min-w-0 items-center gap-2 rounded-md px-1.5 text-left hover:bg-accent',
          'focus-visible:ring-2 focus-visible:ring-ring focus-visible:outline-none',
          open && 'bg-accent/60'
        )}
      >
        <ChevronRight
          aria-hidden="true"
          className={cn('size-3.5 shrink-0 text-chat-foreground-faint transition-transform motion-reduce:transition-none', open && 'rotate-90')}
        />
        <span className="shrink-0 font-mono font-medium text-chat-foreground">{name}</span>
        <span className="min-w-0 flex-1 truncate text-right font-mono text-chat-foreground-faint">{dir}</span>
        <ChangeCounts additions={file.additions} deletions={file.deletions} />
      </button>
      {open && <DiffLines hunks={file.hunks} className="mt-1 mb-2 ml-6 max-h-72" />}
    </div>
  )
}

type TurnChangesCardProps = {
  files: FileChangeView[]
  /** The diff could not be read in full. */
  partial?: boolean
  onOpenDiff?: () => void
}

/** The workspace changes of one settled Turn, from its checkpoints. The bridge to the diff view. */
export function TurnChangesCard({ files, partial, onOpenDiff }: TurnChangesCardProps) {
  const [openPaths, setOpenPaths] = useState<string[]>([])
  const [showAll, setShowAll] = useState(false)
  const additions = files.reduce((sum, file) => sum + file.additions, 0)
  const deletions = files.reduce((sum, file) => sum + file.deletions, 0)
  const shown = showAll ? files : files.slice(0, FIRST_FILES)
  const hidden = files.length - shown.length

  const toggle = (path: string) =>
    setOpenPaths((current) => (current.includes(path) ? current.filter((item) => item !== path) : [...current, path]))

  return (
    <section data-slot="turn-changes-card" className="flex flex-col gap-1 rounded-lg border p-2 text-xs">
      <header className="flex items-center gap-2 px-1.5">
        <span className="text-chat-foreground-faint">
          {files.length} changed {files.length === 1 ? 'file' : 'files'}
        </span>
        <ChangeCounts additions={additions} deletions={deletions} />
        {partial && <span className="text-chat-warning">Partial diff</span>}
        {onOpenDiff && (
          <Button variant="ghost" size="icon-xs" aria-label="Open in diff view" onClick={onOpenDiff} className="ml-auto text-chat-foreground-faint">
            <SquareArrowOutUpRight />
          </Button>
        )}
      </header>
      {shown.map((file) => (
        <FileRow key={file.path} file={file} open={openPaths.includes(file.path)} onToggle={() => toggle(file.path)} />
      ))}
      {hidden > 0 && (
        <Button variant="ghost" size="xs" className="self-start text-chat-foreground-faint" onClick={() => setShowAll(true)}>
          Show {hidden} more
        </Button>
      )}
    </section>
  )
}

/** In a folder without Git there are no checkpoints, so a Turn's changes cannot be shown (D-8). */
export function TurnChangesUnavailable({ onInitializeGit }: { onInitializeGit?: () => void }) {
  return (
    <section data-slot="turn-changes-unavailable" className="flex items-center gap-3 rounded-lg border p-2 pl-3.5 text-xs text-chat-foreground-faint">
      <span className="min-w-0 flex-1">
        Changes per turn need Git. This folder is not a Git repository, so no checkpoints were taken.
      </span>
      {onInitializeGit && (
        <Button variant="outline" size="xs" onClick={onInitializeGit}>
          <GitBranchPlus />
          Initialize Git
        </Button>
      )}
    </section>
  )
}
