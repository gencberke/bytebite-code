// DRAFT, not approved (owner asked for it on 2027-01-01): file edits fold into the run like
// commands and reads do. The run's sentence counts them, each edit opens to its own lines, and no
// separate box repeats them under the reply. Nothing in the app does this yet.
import { useState } from 'react'
import { languageOf, ReaderCode, type ReaderLineView } from '@/components/files-panel/reader-code-draft'
import { IconButton } from '@/components/ui/icon-button'
import { FileUploadIcon, FoldersIcon, PencilIcon, TrashIcon } from '@/components/ui/icons'
import { pathParts } from '@/lib/path-names'
import { ChangeCounts } from './change-counts'
import { CopyButton } from './copy-button'
import { DisclosureRow } from './disclosure-row'
import { ToolLine, toolKindIcon } from './tool-line'
import type { ToolCallView } from './timeline-view'

export type EditView = {
  kind: 'file-edit'
  id: string
  path: string
  verb: 'Edited' | 'Created' | 'Deleted' | 'Editing'
  additions: number
  deletions: number
  lines: ReaderLineView[]
}
export type RunStep = ToolCallView | EditView

const icons = { Edited: PencilIcon, Editing: PencilIcon, Created: FileUploadIcon, Deleted: TrashIcon }
const isEdit = (step: RunStep): step is EditView => step.kind === 'file-edit'

/** One edit inside the run. It opens to the lines it changed, drawn as Files draws them. */
function EditLine({ edit, defaultExpanded = false }: { edit: EditView; defaultExpanded?: boolean }) {
  const [expanded, setExpanded] = useState(defaultExpanded)
  const Icon = icons[edit.verb]
  const { folder, name } = pathParts(edit.path)
  return (
    <div data-slot="edit-line" className="flex flex-col">
      <DisclosureRow
        expanded={expanded}
        onToggle={() => setExpanded(!expanded)}
        icon={<Icon aria-hidden="true" className="size-3.5" />}
        trailing={<ChangeCounts additions={edit.additions} deletions={edit.deletions} />}
      >
        <span className="shrink-0">{edit.verb}</span>
        <span className="shrink-0 text-chat-foreground">{name}</span>
        <span title={edit.path} className="min-w-0 truncate text-xs">
          {folder}
        </span>
      </DisclosureRow>
      {expanded ? (
        <div className="surface-inset group/edit relative mt-1 mb-2 ml-6 overflow-hidden">
          <ReaderCode lines={edit.lines} language={languageOf(edit.path)} className="max-h-80 overflow-y-auto" />
          <div className="absolute top-1 right-1 flex rounded-md bg-chat-canvas can-hover:opacity-0 can-hover:group-hover/edit:opacity-100 can-hover:group-focus-within/edit:opacity-100">
            <CopyButton text={edit.lines.map(({ text }) => text).join('\n')} label="Copy changed lines" />
            <IconButton size="xs" label="Open in Files">
              <FoldersIcon />
            </IconButton>
          </div>
        </div>
      ) : null}
    </div>
  )
}

export function EditRun({
  summary,
  steps,
  activity,
  defaultExpanded = false,
  openEdits = []
}: {
  /** "Edited 3 files, ran 2 commands" */
  summary: string
  steps: RunStep[]
  /** What the run is doing now. */
  activity?: string
  defaultExpanded?: boolean
  openEdits?: string[]
}) {
  const [expanded, setExpanded] = useState(defaultExpanded)
  const edits = steps.filter(isEdit)
  const total = (side: 'additions' | 'deletions') => edits.reduce((sum, edit) => sum + edit[side], 0)
  const Icon = edits.length ? PencilIcon : toolKindIcon.command
  return (
    <div data-slot="edit-run" className="flex flex-col">
      <DisclosureRow
        inline
        expanded={expanded}
        onToggle={() => setExpanded(!expanded)}
        icon={<Icon aria-hidden="true" className="size-3.5" />}
        trailing={
          <>
            {edits.length ? <ChangeCounts additions={total('additions')} deletions={total('deletions')} /> : null}
            {activity ? <span className="min-w-0 max-w-md truncate text-xs">{activity}</span> : null}
          </>
        }
      >
        <span className={activity ? 'truncate text-chat-foreground' : 'truncate'}>{summary}</span>
      </DisclosureRow>
      {expanded ? (
        <div className="ml-3 flex flex-col border-l border-chat-code-border pl-3">
          {steps.map((step) =>
            isEdit(step) ? (
              <EditLine key={step.id} edit={step} defaultExpanded={openEdits.includes(step.id)} />
            ) : (
              <ToolLine key={step.id} call={step} />
            )
          )}
        </div>
      ) : null}
    </div>
  )
}
