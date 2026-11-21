import { FileMinus2, FilePen, FilePlus2 } from 'lucide-react'
import { useState } from 'react'
import { ChangeCounts } from './change-counts'
import { CopyButton } from './copy-button'
import { diffText } from './diff-lines'
import { FileChangeDiff } from './file-change-diff'
import { DisclosureRow } from './disclosure-row'
import type { FileChangeView } from './timeline-view'

const verb: Record<FileChangeView['change'], string> = {
  added: 'Created',
  modified: 'Edited',
  deleted: 'Deleted',
  renamed: 'Renamed'
}

const icon = { added: FilePlus2, modified: FilePen, deleted: FileMinus2, renamed: FilePen }

function baseName(path: string) {
  return path.split('/').at(-1) ?? path
}

/** A file change Item: verb, file name and counts; opens to its patch. */
export function FileChangeCard({
  file,
  defaultExpanded = false,
  copyDisabled = false
}: {
  file: FileChangeView
  defaultExpanded?: boolean
  copyDisabled?: boolean
}) {
  const [expanded, setExpanded] = useState(defaultExpanded)
  const Icon = icon[file.change]
  const hasPatch = file.hunks.length > 0

  return (
    <div data-slot="file-change-card" className="group/file flex flex-col">
      <div className="flex items-center gap-1">
        <DisclosureRow
          expanded={expanded}
          onToggle={() => setExpanded((value) => !value)}
          icon={<Icon aria-hidden="true" className="size-3.5" />}
          className="flex-1"
        >
          <span className="shrink-0">{verb[file.change]}</span>
          {file.previousPath && (
            <span className="truncate text-chat-foreground-faint line-through">{baseName(file.previousPath)}</span>
          )}
          <span title={file.path} className="truncate text-chat-foreground">
            {baseName(file.path)}
          </span>
          <ChangeCounts additions={file.additions} deletions={file.deletions} />
        </DisclosureRow>
        {hasPatch && (
          <CopyButton
            text={() => diffText(file.hunks)}
            label="Copy diff"
            disabled={copyDisabled}
            className="can-hover:opacity-0 can-hover:group-hover/file:opacity-100 can-hover:group-focus-within/file:opacity-100"
          />
        )}
      </div>
      {expanded && (
        <div className="mt-1 mb-2 ml-6 flex flex-col gap-1">
          {file.diffUnavailable ? (
            <p role="status" className="text-xs text-chat-foreground-faint">
              Line diff unavailable.
            </p>
          ) : hasPatch ? (
            <FileChangeDiff hunks={file.hunks} />
          ) : (
            <p className="text-xs text-chat-foreground-faint">No line changes to show.</p>
          )}
          {file.truncated && <p className="text-xs text-chat-foreground-faint">Diff truncated.</p>}
        </div>
      )}
    </div>
  )
}
