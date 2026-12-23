import { useMemo, useRef, useState } from 'react'
import { Button } from '@/components/ui/button'
import {
  Dialog,
  DialogContent,
  DialogDescription,
  DialogFooter,
  DialogHeader,
  DialogTitle
} from '@/components/ui/dialog'
import { Input } from '@/components/ui/input'
import { NativeSelect } from '@/components/ui/native-select'
import { hasModKey } from '@/lib/platform-keys'
import { parseFileChangePatch } from '../session-timeline/file-change-patch'
import { selectDiffComment, type DiffCommentSelection } from '../session-timeline/diff-comment-selection'
import type { ChangedFileView, DiffCommentView } from './changes-view'

type Props = {
  file: ChangedFileView
  trigger?: HTMLButtonElement | null
  draftAvailable?: boolean
  selection?: DiffCommentSelection
  changed: boolean
  add: (comment: DiffCommentView) => boolean
  close: () => void
}

/** Hold one immutable patch from the time the editor opens. Refreshing
 * Changes cannot move an in-progress comment onto replacement lines. */
export function DiffCommentEditor({ file, trigger, draftAvailable = true, selection, changed, add, close }: Props) {
  const [body, setBody] = useState('')
  const [line, setLine] = useState('')
  const [section, setSection] = useState(0)
  const [side, setSide] = useState<'additions' | 'deletions'>(file.change === 'deleted' ? 'deletions' : 'additions')
  const [failed, setFailed] = useState(false)
  const accepted = useRef(false)
  const sections = useMemo(() => (selection ? [] : parseFileChangePatch(file.patch ?? '')), [file.patch, selection])
  const selected = useMemo(() => {
    if (selection) return selection
    const patch = sections[section]
    if (!patch || !line) return
    const number = Number(line)
    return selectDiffComment(patch, section, { start: number, end: number, side })
  }, [line, side, section, sections, selection])
  const tooLarge = selected && selected.diff.length > 32000
  const canAdd = draftAvailable && selected && !tooLarge && body.trim().length > 0 && body.length <= 16000
  function submit() {
    if (!canAdd || !selected || !file.layer || accepted.current) return
    const { label, diff, sectionIndex } = selected
    if (!add({ path: file.path, layer: file.layer, label, sectionIndex, diff, comment: body.trim() })) {
      setFailed(true)
      return
    }
    accepted.current = true
    close()
  }
  return (
    <Dialog
      open
      onOpenChange={(open) => {
        if (!open) close()
      }}
    >
      <DialogContent
        className="max-h-[calc(100dvh-2rem)] overflow-y-auto sm:max-w-lg"
        onCloseAutoFocus={(event) => {
          event.preventDefault()
          if (!accepted.current && trigger?.isConnected) {
            trigger.focus({ preventScroll: true })
            return
          }
          document
            .querySelector<HTMLTextAreaElement>('textarea[aria-label="Message"]:not([data-pane-active="false"] *)')
            ?.focus({ preventScroll: true })
        }}
      >
        <DialogHeader>
          <DialogTitle>Comment on diff</DialogTitle>
          <DialogDescription className="break-all">
            {file.path} · {file.layerLabel}
            {selected ? ' · ' + selected.label : ''}
          </DialogDescription>
        </DialogHeader>
        {!selection && (
          <div className="flex items-center gap-2">
            {sections.length > 1 && (
              <NativeSelect
                aria-label="Diff section"
                value={section}
                onChange={(e) => setSection(Number(e.currentTarget.value))}
              >
                {sections.map((_, i) => (
                  <option key={i} value={i}>
                    Section {i + 1}
                  </option>
                ))}
              </NativeSelect>
            )}
            <NativeSelect
              aria-label="Diff side"
              value={side}
              onChange={(e) => setSide(e.currentTarget.value === 'deletions' ? 'deletions' : 'additions')}
            >
              <option value="additions">New or unchanged</option>
              <option value="deletions">Removed</option>
            </NativeSelect>
            <Input
              aria-label="Line number"
              type="number"
              min="1"
              step="1"
              placeholder="Line"
              value={line}
              onChange={(e) => setLine(e.currentTarget.value)}
            />
          </div>
        )}
        {tooLarge ? (
          <p role="alert" className="text-row text-destructive">
            Select fewer lines to add a comment.
          </p>
        ) : selected ? (
          <pre
            aria-label="Selected lines"
            className="surface-inset max-h-40 overflow-auto p-3 font-mono text-xs whitespace-pre-wrap break-all"
          >
            {selected.diff}
          </pre>
        ) : (
          line && (
            <p role="status" className="text-row text-muted-foreground">
              That line is not shown on this side of the diff.
            </p>
          )
        )}
        {changed && (
          <p role="status" className="text-row text-status-warning-text">
            The diff changed. This comment will keep the original lines.
          </p>
        )}
        <textarea
          aria-label="Review comment"
          placeholder="Write a comment…"
          rows={3}
          maxLength={16000}
          value={body}
          className="surface-inset focus-ring w-full resize-y px-3 py-2 text-row placeholder:text-muted-foreground"
          onChange={(e) => setBody(e.currentTarget.value)}
          onKeyDown={(event) => {
            if (event.key === 'Enter' && hasModKey(event) && !event.nativeEvent.isComposing) {
              event.preventDefault()
              event.stopPropagation()
              submit()
            }
          }}
        />
        {!draftAvailable && (
          <p role="status" className="text-row text-muted-foreground">
            Finish sending or editing the queued message before adding this comment.
          </p>
        )}
        {failed && (
          <p role="alert" className="text-row text-destructive">
            Could not add this comment to the current draft. Check the session and try again.
          </p>
        )}
        <DialogFooter>
          <Button variant="ghost" onClick={close}>
            Cancel
          </Button>
          <Button disabled={!canAdd} onClick={submit}>
            Add to draft
          </Button>
        </DialogFooter>
      </DialogContent>
    </Dialog>
  )
}
