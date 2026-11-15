import { useState } from 'react'
import { FileText, ImageIcon } from 'lucide-react'
import { Button } from '@/components/ui/button'
import { Checkbox } from '@/components/ui/checkbox'
import {
  Dialog,
  DialogContent,
  DialogDescription,
  DialogFooter,
  DialogHeader,
  DialogTitle
} from '@/components/ui/dialog'
import type { AttachmentChoiceView } from './attachment-view'

/** Pending shared selection presentation. The source supplies the available files. */
export function AttachmentPicker({
  choices,
  notice,
  onSelect,
  onClose
}: {
  choices: AttachmentChoiceView[]
  notice?: string
  onSelect(ids: string[]): void
  onClose(): void
}) {
  const [selected, setSelected] = useState<string[]>([])
  return (
    <Dialog
      open
      onOpenChange={(open) => {
        if (!open) onClose()
      }}
    >
      <DialogContent>
        <DialogHeader>
          <DialogTitle>Attach files</DialogTitle>
          <DialogDescription>{notice ?? 'Choose files to include with your next message.'}</DialogDescription>
        </DialogHeader>
        <div className="max-h-96 overflow-y-auto rounded-lg border" aria-label="Available attachments">
          {choices.map((choice) => {
            const Icon = choice.kind === 'image' ? ImageIcon : FileText
            return (
              <label
                key={choice.id}
                className="flex cursor-pointer items-center gap-3 border-b px-3 py-2.5 transition-colors last:border-b-0 hover:bg-accent"
              >
                <Checkbox
                  aria-label={`Select ${choice.name}`}
                  checked={selected.includes(choice.id)}
                  onCheckedChange={(checked) =>
                    setSelected((current) =>
                      checked ? [...current, choice.id] : current.filter((id) => id !== choice.id)
                    )
                  }
                />
                <Icon className="size-4 shrink-0 text-muted-foreground" />
                <span className="flex min-w-0 flex-col gap-0.5">
                  <span className="truncate text-sm">{choice.name}</span>
                  <span className="text-xs text-muted-foreground">{choice.detail}</span>
                </span>
              </label>
            )
          })}
        </div>
        <DialogFooter>
          <Button variant="ghost" onClick={onClose}>
            Cancel
          </Button>
          <Button disabled={!selected.length} onClick={() => onSelect(selected)}>
            Attach selected
          </Button>
        </DialogFooter>
      </DialogContent>
    </Dialog>
  )
}
