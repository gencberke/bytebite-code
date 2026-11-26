import { FileUploadIcon, PencilIcon, TrashIcon } from '@/components/ui/icons'
import { useContext, useMemo, useState } from 'react'
import { ChangeCounts } from './change-counts'
import { CopyButton } from './copy-button'
import { diffText } from './diff-lines'
import { DeferredFileChangeDiff } from './deferred-file-change-diff'
import { DisclosureRow } from './disclosure-row'
import { OpenFileContext } from './file-reference'
import { FileTargetLink } from './file-target-link'
import type { DeferredFileChangeView, FileChangeView } from './timeline-view'

type CardFile = FileChangeView | DeferredFileChangeView

const verb: Record<FileChangeView['change'], string> = {
  added: 'Created',
  modified: 'Edited',
  deleted: 'Deleted',
  renamed: 'Renamed'
}

const icon = { added: FileUploadIcon, modified: PencilIcon, deleted: TrashIcon, renamed: PencilIcon }

function baseName(path: string) {
  return path.split('/').at(-1) ?? path
}

function readHunks(file: CardFile) {
  return 'hunks' in file ? file.hunks : file.readHunks()
}

/** The row cache belongs to the open body and goes away with it. */
function OpenDiff({ file }: { file: CardFile }) {
  const hunks = useMemo(() => readHunks(file), [file])
  return <DeferredFileChangeDiff hunks={hunks} />
}

/** A file change Item: verb, file name and counts; opens to its patch. */
export function FileChangeCard({
  file,
  defaultExpanded = false,
  copyDisabled = false
}: {
  file: CardFile
  defaultExpanded?: boolean
  copyDisabled?: boolean
}) {
  const [expanded, setExpanded] = useState(defaultExpanded)
  const Icon = icon[file.change]
  const hasPatch = 'hunks' in file ? file.hunks.length > 0 : file.hasPatch
  // A file that still exists opens from its name; the rest of the row folds its patch.
  const linked = useContext(OpenFileContext) !== undefined && file.change !== 'deleted'

  return (
    <div data-slot="file-change-card" data-file-path={file.path} className="group/file flex flex-col">
      <div className="flex items-center gap-1">
        <DisclosureRow
          expanded={expanded}
          onToggle={() => setExpanded((value) => !value)}
          icon={<Icon aria-hidden="true" className="size-3.5" />}
          className="flex-1"
          nested={linked}
        >
          <span className="shrink-0">{verb[file.change]}</span>
          {file.previousPath && (
            <span className="truncate text-chat-foreground-faint line-through">{baseName(file.previousPath)}</span>
          )}
          {linked ? (
            <FileTargetLink path={file.path} className="text-chat-foreground">
              {baseName(file.path)}
            </FileTargetLink>
          ) : (
            <span title={file.path} className="truncate text-chat-foreground">
              {baseName(file.path)}
            </span>
          )}
          <ChangeCounts additions={file.additions} deletions={file.deletions} />
        </DisclosureRow>
        {hasPatch && (
          <CopyButton
            text={() => diffText(readHunks(file))}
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
            <OpenDiff file={file} />
          ) : (
            <p className="text-xs text-chat-foreground-faint">No line changes to show.</p>
          )}
          {file.truncated && <p className="text-xs text-chat-foreground-faint">Diff truncated.</p>}
        </div>
      )}
    </div>
  )
}
