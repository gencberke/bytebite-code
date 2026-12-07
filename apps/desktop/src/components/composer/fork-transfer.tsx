// Pending (GEN-67): a fork brought back, staged for the source's next message, in the two variants
// the owner compares. Remove is open question 3 of the spec; both variants show it.
import { BranchAltIcon, XIcon } from '@/components/ui/icons'
import { Button } from '@/components/ui/button'
import { IconButton } from '@/components/ui/icon-button'
import { cn } from '@/lib/class-names'
import type { StagedTransferView } from './fork-transfer-view'

/** The draft's placeholder while a transfer is staged. */
export const stagedTransferPlaceholder = "Add a message to send with the fork's work"

const removeLabel = (view: StagedTransferView) => `Remove ${view.forkTitle} from the next message`

/** Present while empty, so assistive technology announces a refusal when it appears. */
function Refusal({ view }: { view: StagedTransferView }) {
  return (
    <p role="status" className="px-1 py-1 text-xs text-muted-foreground empty:hidden">
      {view.refusal}
    </p>
  )
}

/**
 * Variant A (recommended): a pill in the draft's column, where attachments and Skill pills sit,
 * since it goes with the next message as they do. Its remove mark keeps focus in the draft.
 */
export function StagedTransferPill({ view, onRemove }: { view: StagedTransferView; onRemove?: () => void }) {
  return (
    <div data-slot="staged-transfer" className="flex flex-col">
      <div className="flex px-1 pt-1.5">
        <div
          role="group"
          aria-label={`Brings back ${view.forkTitle}, ${view.turnsLabel}, with the next message`}
          className={cn(
            'flex h-control-xs max-w-full min-w-0 items-center gap-1 rounded-md bg-accent pl-1.5 text-xs text-accent-foreground',
            onRemove ? 'pr-0.5' : 'pr-1.5'
          )}
        >
          <BranchAltIcon className="size-3 shrink-0 text-muted-foreground" aria-hidden="true" />
          <span className="min-w-0 truncate">{view.forkTitle}</span>
          <span className="shrink-0 text-muted-foreground">· {view.turnsLabel}</span>
          {onRemove ? (
            <IconButton
              size="2xs"
              side="top"
              label={removeLabel(view)}
              tooltip="Remove"
              onMouseDown={(event) => event.preventDefault()}
              onClick={onRemove}
              // The mark stays small; a transparent edge grows its hit area to the control-xs step.
              className="relative shrink-0 text-muted-foreground before:absolute before:top-1/2 before:left-1/2 before:size-control-xs before:-translate-1/2 hover:text-foreground"
            >
              <XIcon className="size-3" />
            </IconButton>
          ) : null}
        </div>
      </div>
      <Refusal view={view} />
    </div>
  )
}

/**
 * Variant B: a tray on top of the card, as the queue's, saying in words what the next message
 * carries, with Remove on its row.
 */
export function StagedTransferTray({ view, onRemove }: { view: StagedTransferView; onRemove?: () => void }) {
  return (
    <section
      data-slot="staged-transfer"
      aria-label={`Bringing back ${view.forkTitle}`}
      className="mx-composer-tray -mb-2 flex flex-col rounded-t-lg rounded-b-none border-b-0 surface-glass px-3 pt-1 pb-3 text-xs text-chat-foreground"
    >
      <div className="flex min-h-control-sm min-w-0 items-center gap-2">
        <BranchAltIcon aria-hidden="true" className="size-3.5 shrink-0 text-chat-foreground-faint" />
        <p className="min-w-0 flex-1 truncate">
          <span className="text-chat-foreground-faint">Bringing back </span>
          <span className="text-chat-foreground-strong">{view.forkTitle}</span>
          <span className="text-chat-foreground-faint"> · {view.turnsLabel} · goes with your next message</span>
        </p>
        {onRemove ? (
          <Button variant="ghost" size="xs" aria-label={removeLabel(view)} onClick={onRemove}>
            Remove
          </Button>
        ) : null}
      </div>
      {view.refusal ? (
        <p role="status" className="pb-1 pl-6 text-muted-foreground">
          {view.refusal}
        </p>
      ) : null}
    </section>
  )
}
