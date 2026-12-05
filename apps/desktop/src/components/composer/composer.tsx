import { ArchiveIcon, ComposeEditSquareIcon, PencilIcon, PlusIcon } from '@/components/ui/icons'
import { useId, useLayoutEffect, useRef, useState, type KeyboardEvent, type ReactNode } from 'react'
import { Button } from '@/components/ui/button'
import { IconButton } from '@/components/ui/icon-button'
import { cn } from '@/lib/class-names'
import { hasModKey } from '@/lib/platform-keys'
import { AttachmentChips } from './attachment-chips'
import type {
  AttachmentView,
  ComposerTurnState,
  SendMode,
  SkillPillView,
  SlashItemView,
  SlashMenuView
} from './composer-view'
import { SendButton } from './send-button'
import { SkillPills } from './skill-pills'
import { filterSlashItems, optionId, SlashMenu } from './slash-menu'
import { useCompactRow } from './use-compact-row'
import { useModifierHeld } from './use-modifier-held'

type ComposerProps = {
  draft: string
  onDraftChange: (draft: string) => void
  turn: ComposerTurnState
  /** What Enter does: send while idle; queue or steer while a turn runs. */
  sendMode: SendMode
  /** What Mod+Enter does instead. Absent when there is no choice. */
  alternateMode?: SendMode
  /** Why nothing can be sent now. Shown on Send. */
  disabledReason?: string
  /** Typing is pointless: the box shows `disabledReason` in place of the placeholder. */
  readOnly?: boolean
  /** `disabledReason` is a short wait, such as a message being sent: Send shows progress. */
  pending?: boolean
  /** Offered in a read-only box whose session can take no more messages. */
  onStartNewSession?: () => void
  /** Offered in a read-only box whose session is archived: restoring it lets it take messages again. */
  onRestore?: () => void
  attachments?: AttachmentView[]
  allowPendingAttachments?: boolean
  onAttach?: () => void
  onRemoveAttachment?: (id: string) => void
  onInspectAttachment?: (id: string) => void
  attachmentFeedback?: ReactNode
  /** What `/` at the start of the draft offers. Without it, `/` is plain text. */
  slashMenu?: SlashMenuView
  /** A command runs, a skill becomes a pill; the composer clears the `/query` itself. */
  onChooseSlashItem?: (item: SlashItemView) => void
  skills?: SkillPillView[]
  onRemoveSkill?: (id: string) => void
  locationControls?: ReactNode
  /**
   * Where the location and run controls sit: on their own row under the bar (default), or in a
   * foot row inside the bar, after Attach and before Send, with the draft across the bar's full
   * width above it (`foot`).
   */
  controlsPlacement?: 'below' | 'foot'
  placeholder?: string
  /** Runtime and interaction modes, before the model controls. */
  leadingControls?: ReactNode
  /** Model, effort and context controls. */
  trailingControls?: ReactNode
  onSend: (mode: SendMode, modifiedEnter?: boolean) => void
  onStop: () => void
  /**
   * A queued message is loaded into the box: a line names it with Cancel, Enter saves (`sendMode`
   * `save`) and Escape cancels. `id` names the message; a new one takes focus.
   */
  editing?: { id: string; onCancel: () => void }
  autoFocus?: boolean
  className?: string
}

function messageHint(turn: ComposerTurnState, mode: SendMode, slashMenu?: SlashMenuView) {
  if (mode === 'save') return 'Edit the queued message'
  if (mode === 'queue' && turn === 'working') return 'Queue a message'
  if (mode === 'queue' && turn === 'stopping') return 'Queue a message to run after the stop'
  if (mode === 'steer') return 'Steer the current turn'
  return slashMenu ? 'Ask anything, @ to mention files, / for commands' : 'Ask anything'
}

/**
 * The message bar and the location and run controls beneath it.
 * Enter sends, Shift+Enter breaks the line, Mod+Enter sends the alternate way, Esc stops.
 */
export function Composer({
  draft,
  onDraftChange,
  turn,
  sendMode,
  alternateMode,
  disabledReason,
  readOnly,
  pending,
  onStartNewSession,
  onRestore,
  attachments = [],
  allowPendingAttachments = false,
  onAttach,
  onRemoveAttachment,
  onInspectAttachment,
  attachmentFeedback,
  slashMenu,
  onChooseSlashItem,
  skills = [],
  onRemoveSkill,
  locationControls,
  controlsPlacement = 'below',
  placeholder,
  leadingControls,
  trailingControls,
  onSend,
  onStop,
  editing,
  autoFocus,
  className
}: ComposerProps) {
  const textarea = useRef<HTMLTextAreaElement>(null)
  // Starting an edit puts the caret at the end of the loaded message. Ending it from a Cancel,
  // here or on the queued row, removes the focused button; focus then returns to the box.
  const editingId = editing?.id
  const editedId = useRef(editingId)
  useLayoutEffect(() => {
    const element = textarea.current
    const ended = editedId.current !== undefined && editingId === undefined
    editedId.current = editingId
    if (!element) return
    if (editingId) {
      element.focus()
      element.setSelectionRange(element.value.length, element.value.length)
    } else if (ended && (!document.activeElement || document.activeElement === document.body)) element.focus()
  }, [editingId])
  const hasDraft =
    draft.trim().length > 0 ||
    skills.length > 0 ||
    attachments.some(
      (attachment) => attachment.status === 'ready' || (allowPendingAttachments && attachment.status === 'pending')
    )
  const modifierHeld = useModifierHeld(turn === 'idle' && alternateMode !== undefined)
  const canSend = hasDraft && disabledReason === undefined
  // Enter on a draft a working Turn cannot take says why, until that reason changes; the draft stays.
  const [heldReason, setHeldReason] = useState<string>()
  if (heldReason !== undefined && heldReason !== disabledReason) setHeldReason(undefined)
  // A read-only box says why in place of its placeholder; a draft kept in it hides that, so the reason shows here.
  const shownReason = hasDraft && (readOnly || heldReason === disabledReason) ? disabledReason : undefined

  // The `/` menu is open while the whole draft is `/query`, until Esc dismisses it for this draft.
  const menuId = useId()
  const [dismissedDraft, setDismissedDraft] = useState<string>()
  const [activeIndex, setActiveIndex] = useState(0)
  const slashQuery = slashMenu ? /^\/(\S*)$/.exec(draft)?.[1] : undefined
  const menuOpen = slashMenu !== undefined && slashQuery !== undefined && dismissedDraft !== draft
  const slashItems = menuOpen ? filterSlashItems(slashMenu, slashQuery) : []
  const active = Math.min(activeIndex, Math.max(slashItems.length - 1, 0))

  const chooseSlashItem = (item: SlashItemView) => {
    onChooseSlashItem?.(item)
    onDraftChange('')
  }

  // Grow with the text up to the max height, then scroll. Measured in JS because
  // `field-sizing: content` is not available in every WebKit that Tauri may use.
  useLayoutEffect(() => {
    const element = textarea.current
    if (!element) return
    fitDraft(element)
  }, [draft])

  // A panel can change wrapping without changing the draft.
  useLayoutEffect(() => {
    const element = textarea.current
    if (!element || typeof ResizeObserver === 'undefined') return
    let width = element.clientWidth
    const observer = new ResizeObserver(() => {
      if (width === element.clientWidth) return
      width = element.clientWidth
      fitDraft(element)
    })
    observer.observe(element)
    return () => observer.disconnect()
  }, [])

  const handleKeyDown = (event: KeyboardEvent<HTMLTextAreaElement>) => {
    if (event.nativeEvent.isComposing) return

    if (menuOpen) {
      if (event.key === 'ArrowDown' || event.key === 'ArrowUp') {
        event.preventDefault()
        const step = event.key === 'ArrowDown' ? 1 : -1
        if (slashItems.length > 0) setActiveIndex((active + step + slashItems.length) % slashItems.length)
        return
      }
      if ((event.key === 'Enter' && !event.shiftKey) || event.key === 'Tab') {
        const item = slashItems[active]
        if (item) {
          event.preventDefault()
          chooseSlashItem(item)
          return
        }
      }
      if (event.key === 'Escape') {
        event.preventDefault()
        setDismissedDraft(draft)
        return
      }
    }

    // Backspace at the very start removes the last skill pill.
    const element = event.currentTarget
    const lastSkill = skills.at(-1)
    if (event.key === 'Backspace' && lastSkill && element.selectionStart === 0 && element.selectionEnd === 0) {
      event.preventDefault()
      onRemoveSkill?.(lastSkill.id)
      return
    }

    if (event.key === 'Enter' && !event.shiftKey) {
      event.preventDefault()
      if (!canSend) {
        // The reason is said beside the draft: Stop holds the send slot while a Turn works, and an
        // idle Send names it only on hover (GEN-285). A read-only box already shows it in place of
        // the placeholder, and a short wait shows its progress in the send slot.
        if (hasDraft && !readOnly && !pending) setHeldReason(disabledReason)
        return
      }
      const modified = hasModKey(event)
      onSend(modified && alternateMode ? alternateMode : sendMode, modified)
      return
    }

    if (event.key === 'Escape' && editing) {
      event.preventDefault()
      editing.onCancel()
      return
    }

    if (event.key === 'Escape' && turn === 'working') {
      event.preventDefault()
      onStop()
    }
  }

  const startNewSession = readOnly && onStartNewSession
  const restore = readOnly && onRestore
  const hasLocation = Boolean(locationControls || startNewSession || restore)
  const hasRunControls = Boolean(leadingControls || trailingControls)
  const controlsRow = useRef<HTMLDivElement>(null)
  const compact = useCompactRow(controlsRow, `${hasLocation}-${hasRunControls}-${controlsPlacement}`)

  const attach = onAttach ? (
    <IconButton
      data-slot="composer-attach"
      size="lg"
      side="top"
      label="Attach file"
      className="size-control-lg rounded-full bg-accent p-0 hover:bg-accent-pressed"
      onClick={onAttach}
    >
      <PlusIcon className="size-5" />
    </IconButton>
  ) : null
  // Attachments and skills sit in the text's column, so they share its leading edge (GEN-281).
  const draftColumn = (
    <div data-slot="composer-draft" className="flex min-w-0 flex-1 flex-col">
      {editing ? (
        <div data-slot="composer-editing" className="flex min-w-0 items-center gap-2 pl-1">
          <PencilIcon aria-hidden="true" className="size-3.5 shrink-0 text-chat-foreground-faint" />
          <span className="min-w-0 flex-1 truncate text-xs text-chat-foreground-strong">Editing a queued message</span>
          <Button
            size="xs"
            variant="ghost"
            aria-label="Cancel editing the queued message"
            onClick={editing.onCancel}
            onMouseDown={(event) => event.preventDefault()}
          >
            Cancel
          </Button>
        </div>
      ) : null}
      <AttachmentChips attachments={attachments} onRemove={onRemoveAttachment} onInspect={onInspectAttachment} />
      {attachmentFeedback}
      {/* Present while empty, so assistive technology announces the reason when it appears. */}
      <p role="status" data-slot="composer-reason" className="px-1 py-1 text-xs text-muted-foreground empty:hidden">
        {shownReason}
      </p>
      <SkillPills skills={skills} onRemove={onRemoveSkill} />
      <textarea
        ref={textarea}
        value={draft}
        rows={1}
        readOnly={readOnly}
        autoFocus={autoFocus}
        aria-label="Message"
        // A prompt is not prose: macOS autocorrect would rewrite code, paths and other languages.
        spellCheck={false}
        autoCorrect="off"
        autoCapitalize="off"
        placeholder={
          readOnly && disabledReason ? disabledReason : (placeholder ?? messageHint(turn, sendMode, slashMenu))
        }
        role={slashMenu ? 'combobox' : undefined}
        aria-autocomplete={slashMenu ? 'list' : undefined}
        aria-expanded={slashMenu ? menuOpen : undefined}
        aria-controls={menuOpen ? menuId : undefined}
        aria-activedescendant={menuOpen && slashItems.length > 0 ? optionId(menuId, active) : undefined}
        onChange={(event) => {
          setActiveIndex(0)
          onDraftChange(event.target.value)
        }}
        onKeyDown={handleKeyDown}
        // ui-check-ignore bare-outline-none: the message bar shows focus (focus-field-within)
        className="max-h-42 min-h-control-lg min-w-0 resize-none bg-transparent px-1 composer-draft text-chat-foreground-strong outline-none placeholder:truncate placeholder:text-chat-foreground-faint"
      />
    </div>
  )
  const send = (
    <SendButton
      turn={turn}
      hasDraft={hasDraft}
      sendMode={sendMode}
      alternateMode={alternateMode}
      modifierHeld={modifierHeld}
      disabledReason={disabledReason}
      pending={pending}
      onSend={onSend}
      onStop={onStop}
    />
  )
  const controls =
    hasLocation || hasRunControls ? (
      <div
        ref={controlsRow}
        data-slot="composer-controls"
        data-compact={compact || undefined}
        className={cn(
          'flex min-w-0 justify-between gap-2 data-compact:flex-wrap',
          controlsPlacement === 'below' && 'items-start px-1.5',
          // In the foot they fill the row up to Send.
          controlsPlacement === 'foot' && 'flex-1 items-center'
        )}
      >
        {hasLocation ? (
          <div data-slot="composer-location" className="composer-track">
            {locationControls}
            {startNewSession ? (
              <Button variant="ghost" onClick={onStartNewSession}>
                <ComposeEditSquareIcon />
                <span>New session</span>
              </Button>
            ) : null}
            {restore ? (
              <Button variant="ghost" onClick={onRestore}>
                <ArchiveIcon />
                <span>Restore</span>
              </Button>
            ) : null}
          </div>
        ) : null}
        {hasRunControls ? (
          // How the agent works (access, Plan) and what runs it (model with its harness, context) are
          // separate tracks, so the model chip never reads as part of the access choice.
          <div
            data-slot="composer-run-controls"
            className="ml-auto flex shrink-0 items-start gap-1 [[data-compact]_&]:min-w-0 [[data-compact]_&]:shrink [[data-compact]_&]:flex-wrap [[data-compact]_&]:justify-end"
          >
            {leadingControls ? (
              <div data-slot="composer-work-modes" className="composer-track">
                {leadingControls}
              </div>
            ) : null}
            {trailingControls ? (
              <div data-slot="composer-model" className="composer-track">
                {trailingControls}
              </div>
            ) : null}
          </div>
        ) : null}
      </div>
    ) : null

  return (
    <div data-slot="composer" className={cn('flex min-w-0 flex-col gap-1.5', className)}>
      <div
        data-slot="composer-bar"
        className="flex min-w-0 flex-col rounded-composer p-composer-inset surface-glass transition-control focus-field-within"
      >
        {menuOpen ? (
          <SlashMenu
            id={menuId}
            items={slashItems}
            loadingSkills={slashMenu.loadingSkills}
            activeIndex={active}
            onActiveIndexChange={setActiveIndex}
            onChoose={chooseSlashItem}
          />
        ) : null}
        {controlsPlacement === 'foot' ? (
          <>
            {draftColumn}
            <div data-slot="composer-foot" className="flex min-w-0 items-center gap-2">
              {attach}
              {controls}
              {send}
            </div>
          </>
        ) : (
          <div className="flex min-w-0 items-end gap-2">
            {attach}
            {draftColumn}
            {send}
          </div>
        )}
      </div>
      {controlsPlacement === 'below' ? controls : null}
    </div>
  )
}

// An empty draft keeps one line: WebKit counts a wrapping placeholder in the scroll height.
function fitDraft(element: HTMLTextAreaElement) {
  element.style.height = 'auto'
  if (element.value) element.style.height = `${element.scrollHeight}px`
}
