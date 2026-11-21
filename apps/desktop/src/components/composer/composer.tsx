import { Plus, SquarePen } from 'lucide-react'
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
  /** Offered in a read-only box whose session can take no more messages. */
  onStartNewSession?: () => void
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
  /** Toolbar controls after the attach button: Runtime mode, Interaction mode. */
  leadingControls?: ReactNode
  /** Toolbar controls before Send: provider, model and options, context usage. */
  trailingControls?: ReactNode
  onSend: (mode: SendMode, modifiedEnter?: boolean) => void
  onStop: () => void
  autoFocus?: boolean
  className?: string
}

const placeholder: Record<ComposerTurnState, string> = {
  idle: 'Ask anything, @ to mention files, / for commands',
  working: 'Ask anything, @ to mention files, / for commands',
  stopping: 'Queue a message to run after the stop'
}

/** Without mentions, commands or a queue, the placeholder promises none of them. */
const plainPlaceholder = 'Ask anything'

/**
 * The message box under the timeline. A card with attachments, the draft and a toolbar.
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
  onStartNewSession,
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
  leadingControls,
  trailingControls,
  onSend,
  onStop,
  autoFocus,
  className
}: ComposerProps) {
  const textarea = useRef<HTMLTextAreaElement>(null)
  const hasDraft =
    draft.trim().length > 0 ||
    skills.length > 0 ||
    attachments.some(
      (attachment) => attachment.status === 'ready' || (allowPendingAttachments && attachment.status === 'pending')
    )
  const modifierHeld = useModifierHeld(turn === 'idle' && alternateMode !== undefined)
  const canSend = hasDraft && disabledReason === undefined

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
    element.style.height = 'auto'
    element.style.height = `${element.scrollHeight}px`
  }, [draft])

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
      if (!canSend) return
      const modified = hasModKey(event)
      onSend(modified && alternateMode ? alternateMode : sendMode, modified)
      return
    }

    if (event.key === 'Escape' && turn === 'working') {
      event.preventDefault()
      onStop()
    }
  }

  return (
    <div
      data-slot="composer"
      className={cn(
        // The card is the field: its edge firms up while the draft inside it has focus.
        'flex flex-col rounded-xl p-1.5 surface-glass transition-control focus-field-within',
        className
      )}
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
      <AttachmentChips attachments={attachments} onRemove={onRemoveAttachment} onInspect={onInspectAttachment} />
      {attachmentFeedback}
      <SkillPills skills={skills} onRemove={onRemoveSkill} />
      <textarea
        ref={textarea}
        value={draft}
        rows={1}
        readOnly={readOnly}
        autoFocus={autoFocus}
        aria-label="Message"
        placeholder={
          readOnly && disabledReason
            ? disabledReason
            : slashMenu
              ? placeholder[turn]
              : // A queue without a slash menu still promises what it can do while stopping.
                turn === 'stopping' && sendMode === 'queue'
                ? placeholder.stopping
                : plainPlaceholder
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
        // ui-check-ignore bare-outline-none: the composer card shows the focus (focus-field-within)
        className="max-h-42 min-h-12 w-full resize-none bg-transparent px-2 py-1.5 text-sm text-chat-foreground-strong outline-none placeholder:text-chat-foreground-faint"
      />
      <div className="flex flex-wrap items-center justify-between gap-2 text-chat-foreground-faint">
        <div className="flex min-w-0 flex-wrap items-center gap-0.5">
          {onAttach ? (
            <IconButton size="xs" side="top" label="Attach file" onClick={onAttach}>
              <Plus />
            </IconButton>
          ) : null}
          {leadingControls}
          {readOnly && onStartNewSession ? (
            <Button variant="outline" size="xs" onClick={onStartNewSession}>
              <SquarePen />
              New session
            </Button>
          ) : null}
        </div>
        <div className="ml-auto flex min-w-0 items-center gap-1.5">
          {trailingControls}
          <SendButton
            turn={turn}
            hasDraft={hasDraft}
            sendMode={sendMode}
            alternateMode={alternateMode}
            modifierHeld={modifierHeld}
            disabledReason={disabledReason}
            onSend={onSend}
            onStop={onStop}
          />
        </div>
      </div>
    </div>
  )
}
