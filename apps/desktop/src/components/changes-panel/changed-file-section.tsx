import { ChevronRightMdIcon, FileDocumentIcon } from '@/components/ui/icons'
import { ChangeCounts } from '@/components/session-timeline/change-counts'
import { DeferredFileChangeDiff } from '@/components/session-timeline/deferred-file-change-diff'
import { CopyButton } from '@/components/session-timeline/copy-button'
import { DiffLines } from '@/components/session-timeline/diff-lines'
import { Button } from '@/components/ui/button'
import { IconButton } from '@/components/ui/icon-button'
import { RowButton } from '@/components/ui/row-button'
import { Spinner } from '@/components/ui/spinner'
import { cn } from '@/lib/class-names'
import type { ChangedFileView } from './changes-view'

const status = {
  added: { letter: 'A', label: 'Added', tone: 'text-git-decoration-added' },
  modified: { letter: 'M', label: 'Modified', tone: 'text-git-decoration-modified' },
  deleted: { letter: 'D', label: 'Deleted', tone: 'text-git-decoration-deleted' },
  renamed: { letter: 'R', label: 'Renamed', tone: 'text-git-decoration-renamed' }
} as const

function splitPath(path: string) {
  const slash = path.lastIndexOf('/')
  return slash < 0 ? { name: path, directory: '' } : { name: path.slice(slash + 1), directory: path.slice(0, slash) }
}

type ChangedFileSectionProps = {
  file: ChangedFileView
  expanded: boolean
  onExpandedChange: (expanded: boolean) => void
  wrap: boolean
  onOpenFile?: () => void
  onLoadDiff?: () => void
}

/** One file in the changes panel: a sticky header that folds its patch. */
export function ChangedFileSection({
  file,
  expanded,
  onExpandedChange,
  wrap,
  onLoadDiff,
  onOpenFile
}: ChangedFileSectionProps) {
  const { name, directory } = splitPath(file.path)
  const mark = status[file.change]

  return (
    <section
      aria-label={file.layerLabel ? `${file.path} (${file.layerLabel})` : file.path}
      data-change-id={file.id}
      data-change-path={file.path}
      data-change-layer={file.layer}
      data-expanded={expanded || undefined}
      // An opened diff ends with a rule under which the next file's sticky header passes; closed files are a plain list.
      className="data-expanded:border-b data-expanded:border-border"
    >
      <div className="group/row sticky top-0 z-10 flex items-center bg-editor-surface">
        <RowButton
          aria-expanded={expanded}
          onClick={() => onExpandedChange(!expanded)}
          className="h-control-md flex-1 rounded-none px-3 text-xs"
        >
          <ChevronRightMdIcon
            className={cn(
              'size-3.5 shrink-0 text-muted-foreground transition-transform motion-reduce:transition-none',
              expanded && 'rotate-90'
            )}
          />
          <span title={mark.label} className={cn('w-3 shrink-0 font-mono font-medium', mark.tone)}>
            {mark.letter}
          </span>
          <span className="min-w-0 truncate text-foreground">{name}</span>
          {file.previousPath ? (
            <span className="truncate text-muted-foreground line-through">{splitPath(file.previousPath).name}</span>
          ) : null}
          <span className="min-w-0 flex-1 truncate text-muted-foreground">{directory}</span>
          {file.layerLabel ? <span className="shrink-0 text-muted-foreground">{file.layerLabel}</span> : null}
          {!file.availability ? <ChangeCounts additions={file.additions} deletions={file.deletions} /> : null}
        </RowButton>
        {onOpenFile ? (
          <IconButton
            size="xs"
            label={`Open ${name}`}
            onClick={onOpenFile}
            // Shown with the row's hover or focus, so a narrow list keeps its room for names.
            className="mr-1 shrink-0 text-muted-foreground can-hover:opacity-0 can-hover:group-hover/row:opacity-100 can-hover:group-focus-within/row:opacity-100"
          >
            <FileDocumentIcon />
          </IconButton>
        ) : null}
        {file.patch ? <CopyButton text={file.patch} label="Copy diff" className="mr-1 shrink-0" /> : null}
      </div>
      {expanded ? (
        file.availability === 'binary' ? (
          <p className="px-3 py-3 text-xs text-muted-foreground">Binary file changed. A line diff is not available.</p>
        ) : file.availability === 'loading' ? (
          <p role="status" className="flex items-center gap-2 px-3 py-3 text-xs text-muted-foreground">
            <Spinner className="size-3.5" />
            Loading file diff…
          </p>
        ) : file.availability === 'large' ||
          file.availability === 'conflict' ||
          file.availability === 'unsupported' ||
          file.availability === 'metadata' ? (
          <p role="status" className="px-3 py-3 text-xs text-muted-foreground">
            {file.previewMessage ?? 'Line diff unavailable.'}
          </p>
        ) : file.tooLarge ? (
          <div className="flex items-center gap-3 px-3 py-3 text-xs text-muted-foreground">
            <span className="min-w-0 flex-1">This diff is large, so it is not loaded yet.</span>
            {onLoadDiff ? (
              <Button variant="secondary" size="xs" onClick={onLoadDiff}>
                Load diff
              </Button>
            ) : null}
          </div>
        ) : file.patch ? (
          <DeferredFileChangeDiff patch={file.patch} wrap={wrap} surface="editor" />
        ) : file.hunks.length > 0 ? (
          <DiffLines hunks={file.hunks} wrap={wrap} className="rounded-none border-0 bg-editor-surface" />
        ) : (
          <p className="px-3 py-3 text-xs text-muted-foreground">No line changes to show.</p>
        )
      ) : null}
    </section>
  )
}
