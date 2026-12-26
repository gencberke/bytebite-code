import { useRef, useState } from 'react'
import { Button } from '@/components/ui/button'
import {
  Dialog,
  DialogContent,
  DialogDescription,
  DialogFooter,
  DialogHeader,
  DialogTitle
} from '@/components/ui/dialog'
import { outputPeriods } from '@/lib/archive-periods'
import { ChoiceRow, SettingsNote } from './settings-rows'

export type OutputRetentionProps = {
  days: number | null
  preview: (days: number) => Promise<{ byteLength: string }>
  save: (days: number | null) => Promise<{ accepted: boolean }>
}

const label = 'Delete old command and tool output'
const description = 'Messages, file changes and what each command did stay. Deleted output cannot be restored.'
const options = { off: 'Off', ...Object.fromEntries(outputPeriods.map((day) => [`days-${day}`, `${day} days`])) }

function amount(bytes: number) {
  const [scale, unit] = bytes >= 1e9 ? [1e9, 'GB'] : bytes >= 1e6 ? [1e6, 'MB'] : [1e3, 'KB']
  return `${(bytes / scale).toLocaleString(undefined, { maximumFractionDigits: 2 })} ${unit}`
}

export function OutputRetentionRow({ days, preview, save }: OutputRetentionProps) {
  const trigger = useRef<HTMLButtonElement>(null)
  const [proposal, setProposal] = useState<{ days: number; bytes: number; previous: number | null }>()
  const confirmation = proposal?.previous === days ? proposal : undefined
  const [pending, setPending] = useState(false)
  const [error, setError] = useState<string>()
  async function choose(next: number | null, confirmed = false) {
    if (pending || next === days) return
    setPending(true)
    setError(undefined)
    const needsPreview = !confirmed && next !== null && (days === null || next < days)
    try {
      if (needsPreview) {
        const bytes = Number((await preview(next)).byteLength)
        if (!Number.isSafeInteger(bytes) || bytes < 0) throw new Error('Invalid output size')
        setProposal({ days: next, bytes, previous: days })
      } else if (!(await save(next)).accepted) {
        setError('The output setting could not be saved. Your last saved choice is still in use.')
      }
    } catch {
      setError(
        needsPreview
          ? 'Could not calculate the output size. Choose a period to try again.'
          : 'Could not save the output setting. Try again.'
      )
    } finally {
      if (confirmed) setProposal(undefined)
      setPending(false)
    }
  }
  return (
    <>
      <ChoiceRow
        triggerRef={trigger}
        label={label}
        description={description}
        disabled={pending}
        options={options}
        value={days === null ? 'off' : `days-${days}`}
        onChange={(choice: string) => void choose(choice === 'off' ? null : Number(choice.slice(5)))}
      />
      {error && (
        <SettingsNote>
          <span role="alert">{error}</span>
        </SettingsNote>
      )}
      {confirmation && (
        <Dialog
          open
          onOpenChange={(open) => {
            if (!open && !pending) setProposal(undefined)
          }}
        >
          <DialogContent
            showCloseButton={!pending}
            onCloseAutoFocus={(event) => {
              event.preventDefault()
              trigger.current?.focus()
            }}
          >
            <DialogHeader>
              <DialogTitle>{label}?</DialogTitle>
              <DialogDescription>
                {confirmation.bytes
                  ? `This deletes about ${amount(confirmation.bytes)} of output now. `
                  : 'No output will be deleted now. '}
                After {confirmation.days} days of session inactivity, successful calls lose output larger than 4 KiB.
                Pinned sessions and sessions with pending work are skipped. {description}
              </DialogDescription>
            </DialogHeader>
            <DialogFooter>
              <Button disabled={pending} variant="ghost" onClick={() => setProposal(undefined)}>
                Cancel
              </Button>
              <Button disabled={pending} variant="destructive" onClick={() => void choose(confirmation.days, true)}>
                {confirmation.bytes ? 'Delete output' : 'Enable deletion'}
              </Button>
            </DialogFooter>
          </DialogContent>
        </Dialog>
      )}
    </>
  )
}
