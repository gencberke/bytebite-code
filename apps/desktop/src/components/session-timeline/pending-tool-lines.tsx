// Pending GEN-250 rows (not approved): a created file told apart from an edited one, and
// reasoning that has no text. Approved `ToolLine` and `ReasoningRow` stay as they are.
import { Brain, FilePen, FilePlus } from 'lucide-react'
import type { ReactNode } from 'react'
import { Spinner } from '@/components/ui/spinner'
import { cn } from '@/lib/class-names'
import type { FileWriteView } from './pending-turn-view'
import { ChangeCountLabels } from './turn-changes-line'

const writeVerb: Record<FileWriteView['change'], Record<FileWriteView['status'], string>> = {
  created: { running: 'Creating', succeeded: 'Created', failed: 'Tried to create' },
  edited: { running: 'Editing', succeeded: 'Edited', failed: 'Tried to edit' }
}

/** A static transcript line: the layout of a disclosure row without its button and chevron. */
function StaticLine({ icon, children, trailing }: { icon: ReactNode; children: ReactNode; trailing?: ReactNode }) {
  return (
    <div className="flex min-h-control-sm min-w-0 items-center gap-2 px-1 text-sm text-chat-foreground-faint">
      <span className="flex min-w-0 flex-1 items-center gap-1">
        <span className="flex size-4 shrink-0 items-center justify-center">{icon}</span>
        <span className="flex min-w-0 flex-1 items-center gap-2">{children}</span>
      </span>
      {trailing}
      {/* Keeps trailing text in the column of the chevrons above and below. */}
      <span className="size-3.5 shrink-0" />
    </div>
  )
}

/**
 * A file the agent wrote: "Created src/pty/limits.rs +24" with a file-plus mark, or "Edited
 * src/pty/reader.rs +12 −3" with the pen. Drawn folded; it opens to its diff as today's line does.
 */
export function FileWriteLine({ write }: { write: FileWriteView }) {
  const Icon = write.change === 'created' ? FilePlus : FilePen
  const failed = write.status === 'failed'
  return (
    <StaticLine
      icon={<Icon aria-hidden="true" className={cn('size-3.5', failed && 'text-destructive')} />}
      trailing={
        write.status === 'running' ? (
          <Spinner role="img" aria-hidden={false} aria-label="Running" className="size-3.5" />
        ) : failed ? (
          <span className="shrink-0 text-xs text-destructive">failed</span>
        ) : (
          <>
            <ChangeCountLabels additions={write.additions} deletions={write.deletions} />
            <span className="sr-only">
              {write.additions} added, {write.deletions} removed
            </span>
          </>
        )
      }
    >
      <span className="shrink-0">{writeVerb[write.change][write.status]}</span>
      <span className="min-w-0 truncate text-chat-foreground">{write.path}</span>
    </StaticLine>
  )
}

/**
 * Reasoning the provider reported without text ("Thought for 4s"): a plain line with no chevron,
 * no pointer response and no button, so nothing suggests there is more to open.
 */
export function EmptyReasoningLine({ label }: { label: string }) {
  return (
    <div data-slot="reasoning-row">
      <StaticLine icon={<Brain aria-hidden="true" className="size-3.5" />}>
        <span className="truncate">{label}</span>
      </StaticLine>
    </div>
  )
}
