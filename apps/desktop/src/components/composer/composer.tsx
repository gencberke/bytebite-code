import { ArchiveIcon, ComposeEditSquareIcon, PencilIcon, PlusIcon } from '@/components/ui/icons'
import { useEffect, useId, useLayoutEffect, useMemo, useRef, useState, type KeyboardEvent, type ReactNode } from 'react'
import { Button } from '@/components/ui/button'
import { IconButton } from '@/components/ui/icon-button'
import { cn } from '@/lib/class-names'
import { hasModKey } from '@/lib/platform-keys'
import { AttachmentChips } from './attachment-chips'
import type {
  AttachmentView,
  ComposerTurnState,
  FileMentionItem,
  FileMentionsView,
  SendMode,
  SkillPillView,
  SlashItemView,
  SlashMenuView
} from './composer-view'
import { SendButton } from './send-button'
import type { DiffCommentView } from '../changes-panel/changes-view'
import type { QuoteView } from './quote-editor'
import { ReviewCommentPills } from './review-comment-pills'
import { SkillPills } from './skill-pills'
import { SessionReferences, useSessionReferences } from './session-reference'
import { fileMention, fileTokenAt, useFileMentions } from './file-mentions'
import { filterSlashItems, optionId, ComposerMenu, slashHintId } from './slash-menu'
import { useCompactRow } from './use-compact-row'
import { useFittedHeight } from './use-fitted-height'
import { useModifierHeld } from './use-modifier-held'

type ComposerProps = {
  draft: string
  onDraftChange: (draft: string) => void
  sessionReferences?: boolean
  canDropSession?: () => boolean
  turn: ComposerTurnState
  /** What Enter does: send while idle; queue or steer while a turn runs. */
  sendMode: SendMode
  /** What Mod+Enter does instead. Absent when there is no choice. */
  alternateMode?: SendMode
  /** Puts the message that started the last Turn back in the empty box, on ↑ or Edit stopped message. */
  onBringBack?: () => void
  interrupted?: boolean
  /** Why nothing can be sent now. Shown on Send. */
  disabledReason?: string
  /** An action can be unavailable while the other shortcut can still send. */
  modeDisabledReasons?: Partial<Record<SendMode, string>>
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
  attachDisabled?: boolean
  onRemoveAttachment?: (id: string) => void
  onInspectAttachment?: (id: string) => void
  attachmentFeedback?: ReactNode
  /**
   * What a `/query` at the caret offers: commands and Skills at the draft start, Skills after
   * whitespace elsewhere. Without it, `/` is plain text.
   */
  slashMenu?: SlashMenuView
  fileMentions?: FileMentionsView
  /**
   * A chosen row. The composer edits the text itself: a command replaces the `/query` with
   * `/name `; a Skill's `/query` is removed and the screen adds its pill.
   */
  onChooseSlashItem?: (item: SlashItemView) => void
  restoredAttachmentCount?: number
  comments?: (DiffCommentView | QuoteView)[]
  onEditQuote?: (entry: QuoteView, comment: string) => boolean
  onRemoveComment?: (index: number) => void
  skills?: SkillPillView[]
  onRemoveSkill?: (id: string) => void
  /**
   * Pending (GEN-67): what opens the draft's column, above attachments and Skills, such as a fork
   * brought back for the next message.
   */
  draftLead?: ReactNode
  /**
   * The controls on one track in the foot row, after Attach and before Send: the work mode and
   * the model (`CardComposer` arranges them). The draft spans the bar's full width above the row.
   */
  locationControls?: ReactNode
  placeholder?: string
  draftLabel?: string
  maxLength?: number
  /** A destination that requires drafting before delivery replaces the idle Send action. */
  draftAction?: ReactNode
  onSend: (mode: SendMode) => void
  onStop: () => void
  /** The Turn that Stop ends. A first Escape press never counts toward stopping another one. */
  stopTarget?: string
  /**
   * A queued message is loaded into the box: a line names it with Cancel, Enter saves (`sendMode`
   * `save`) and Escape cancels. `id` names the message; a new one takes focus.
   */
  editing?: { id: string; onCancel: () => void }
  autoFocus?: boolean
  className?: string
}

/** How long a first Escape waits for the second one that stops the Turn (GEN-378). */
const stopConfirmMs = 2000

function messageHint(turn: ComposerTurnState, mode: SendMode) {
  if (mode === 'save') return 'Edit the queued message'
  if (mode === 'queue' && turn === 'working') return 'Queue a message'
  if (turn === 'stopping') return 'Queue a message, then choose Resume'
  if (mode === 'steer') return 'Steer the current turn'
  return 'Message ByteBite Code'
}

/**
 * The message bar: the draft across its top, and a foot row with Attach, the controls and Send.
 * Enter sends, Shift+Enter breaks the line, Mod+Enter sends the alternate way, Esc twice stops.
 */
export function Composer({
  draft: message,
  onDraftChange: changeMessage,
  sessionReferences,
  canDropSession,
  turn,
  sendMode,
  alternateMode,
  onBringBack,
  interrupted,
  disabledReason,
  modeDisabledReasons,
  readOnly,
  pending,
  onStartNewSession,
  onRestore,
  attachments = [],
  allowPendingAttachments = false,
  onAttach,
  attachDisabled,
  onRemoveAttachment,
  onInspectAttachment,
  attachmentFeedback,
  slashMenu,
  fileMentions,
  onChooseSlashItem,
  restoredAttachmentCount = 0,
  comments = [],
  onEditQuote,
  onRemoveComment,
  skills = [],
  onRemoveSkill,
  draftLead,
  locationControls,
  placeholder,
  draftLabel = 'Message',
  maxLength,
  draftAction,
  onSend,
  onStop,
  stopTarget,
  editing,
  autoFocus,
  className
}: ComposerProps) {
  const tabMovesFocus = useRef(false)
  const textarea = useRef<HTMLTextAreaElement>(null)
  const manage = useRef<HTMLButtonElement>(null)
  const references = useSessionReferences(
    message,
    changeMessage,
    sessionReferences,
    readOnly || pending ? undefined : canDropSession
  )
  const { draft, onDraftChange } = references
  // Starting an edit puts the caret at the end of the loaded message. Ending it from a Cancel,
  // here or on the queued row, removes the focused button; focus then returns to the box.
  const editingId = editing?.id
  const editedId = useRef(editingId)
  useLayoutEffect(() => {
    const element = textarea.current
    const ended = editedId.current !== undefined && editingId === undefined
    editedId.current = editingId
    // A split may remount an already editing composer behind the active one.
    if (!element || element.closest('[data-pane-active="false"]')) return
    if (editingId) {
      element.focus()
      element.setSelectionRange(element.value.length, element.value.length)
    } else if (ended && (!document.activeElement || document.activeElement === document.body)) element.focus()
  }, [editingId])
  const hasDraft =
    message.trim().length > 0 ||
    restoredAttachmentCount > 0 ||
    comments.length > 0 ||
    skills.length > 0 ||
    attachments.some(
      (attachment) => attachment.status === 'ready' || (allowPendingAttachments && attachment.status === 'pending')
    )
  const modifierHeld = useModifierHeld(turn === 'idle' && alternateMode !== undefined)
  const reasonForMode = (mode: SendMode) => disabledReason ?? modeDisabledReasons?.[mode]
  const primaryReason = reasonForMode(sendMode)
  const alternateReason = alternateMode && reasonForMode(alternateMode)
  // Enter on a draft a working Turn cannot take says why, until that reason changes; the draft stays.
  const [heldReason, setHeldReason] = useState<string>()
  if (heldReason !== undefined && heldReason !== primaryReason && heldReason !== alternateReason)
    setHeldReason(undefined)
  // The first Escape arms Stop for this Turn; time, another key, any change to the draft, leaving the box or
  // the Turn's end disarm it.
  const [armedStop, setArmedStop] = useState<{ target?: string; draft: string }>()
  if (armedStop && (turn !== 'working' || editing || armedStop.target !== stopTarget || armedStop.draft !== draft))
    setArmedStop(undefined)
  useEffect(() => {
    if (!armedStop) return
    const timer = setTimeout(() => setArmedStop(undefined), stopConfirmMs)
    return () => clearTimeout(timer)
  }, [armedStop])
  // A read-only box says why in place of its placeholder; a draft kept in it hides that, so the reason shows here.
  const shownReason = armedStop
    ? 'Press Esc again to stop'
    : hasDraft
      ? readOnly
        ? disabledReason
        : heldReason
      : undefined

  // The `/` menu is open while the caret ends a `/query` that starts the draft or follows
  // whitespace, until Esc dismisses it for that `/query`: typing on keeps it closed, while a new
  // `/` or a query that no longer extends the dismissed one reopens it.
  const menuId = useId()
  const [dismissed, setDismissed] = useState<{ start: number; query: string; file: boolean }>()
  // The highlighted row, by id, so a list that changes under it keeps the highlight on that row.
  const [activeId, setActiveId] = useState<string>()
  // The caret belongs to the text it was read from; a draft replaced from outside puts it at the end.
  const [caret, setCaret] = useState<{ draft: string; at: number }>()
  const position = caret?.draft === draft ? caret.at : draft.length
  const fileToken = fileMentions && !readOnly ? fileTokenAt(draft, position) : undefined
  const token = fileToken ?? (slashMenu && !readOnly && position >= 0 ? slashTokenAt(draft, position) : undefined)
  const tokenStart = token?.start
  const tokenQuery = token?.query
  const menuItems = fileToken ? undefined : slashMenu?.items
  const slashItems = useMemo(
    () => (menuItems && tokenQuery !== undefined ? filterSlashItems(menuItems, tokenQuery, tokenStart === 0) : []),
    [menuItems, tokenQuery, tokenStart]
  )
  // Leaving the `/query`, or replacing it, ends its dismissal.
  const menuDismissed =
    dismissed !== undefined &&
    dismissed.start === tokenStart &&
    dismissed.file === !!fileToken &&
    tokenQuery !== undefined &&
    tokenQuery.startsWith(dismissed.query)
  if (dismissed !== undefined && !menuDismissed) setDismissed(undefined)
  // Elsewhere in the text the menu offers only matching Skills; a path such as `/usr` stays quiet.
  const fileOpen = !!fileToken && !menuDismissed
  const mentions = useFileMentions(fileMentions, fileOpen ? fileToken.query : undefined)
  const menuOpen =
    fileOpen ||
    (slashMenu !== undefined && token !== undefined && !menuDismissed && (token.start === 0 || slashItems.length > 0))
  const items = fileOpen ? mentions.items : slashItems
  const onRetry = fileOpen ? mentions.onRetry : slashMenu?.onRetry
  const retry = menuOpen && onRetry !== undefined
  const optionCount = items.length + (retry ? 1 : 0)
  const optionIds = items.map((item) => item.id)
  if (retry) optionIds.push(retryOption)
  // A disappearing choice must not turn Enter into another action or a send.
  // File mentions keep their own keyboard policy.
  const found = optionIds.indexOf(activeId ?? '')
  const active = found >= 0 ? found : items.length > 0 && (fileOpen || activeId === undefined) ? 0 : -1
  const highlight = (index: number) => setActiveId(optionIds[index])
  const menuStatus = fileOpen
    ? mentions.status
    : (slashMenu?.status ?? (slashItems.length ? undefined : 'No command or Skill matches.'))
  // A `/query` anywhere asks for the list once, also before it has a matching Skill to show, and
  // again when the list it shows belongs to another target.
  const querying = !fileToken && slashMenu !== undefined && token !== undefined && !menuDismissed
  const menuTarget = slashMenu?.target
  const onMenuOpen = useRef(slashMenu?.onOpen)
  onMenuOpen.current = slashMenu?.onOpen
  useEffect(() => {
    if (querying) onMenuOpen.current?.()
  }, [querying, menuTarget])
  // Where the caret goes once a chosen row's text is in the box.
  const nextCaret = useRef<
    number | { start: number; end: number; direction: HTMLTextAreaElement['selectionDirection'] }
  >(undefined)

  // Route text-only edits through the focused editor's Undo stack. The input event owns the
  // draft change on success. A WebView without insertText still gets the controlled edit.
  const replaceText = (
    from: number,
    to: number,
    text: string,
    caret: typeof nextCaret.current = from + text.length
  ) => {
    const field = textarea.current
    if (!field || field.readOnly || field.value !== draft) return
    if (maxLength !== undefined && draft.length + text.length - (to - from) > maxLength) return
    if (typeof caret === 'number' && draft.slice(from, to) === text) {
      nextCaret.current = undefined
      field.setSelectionRange(caret, caret)
      setCaret({ draft, at: caret })
      return
    }
    const doc = field.ownerDocument
    nextCaret.current = caret
    if (doc.activeElement === field && doc.execCommand) {
      field.setSelectionRange(from, to)
      doc.execCommand('insertText', false, text)
      if (field.value !== draft) return
    }
    onDraftChange(draft.slice(0, from) + text + draft.slice(to))
  }

  // Removing a pill keeps the reader typing in the box.
  const removeSkill = (id: string) => {
    onRemoveSkill?.(id)
    textarea.current?.focus()
  }

  const chooseItem = (item: SlashItemView | FileMentionItem) => {
    if (!token) return
    const before = draft.slice(0, token.start)
    const after = draft.slice(position)
    if (item.kind === 'path') {
      const element = textarea.current
      if (
        !fileOpen ||
        element?.value !== draft ||
        element.selectionStart !== position ||
        element.selectionEnd !== position
      )
        return
      const inserted = fileMention(item.path)
      replaceText(token.start, position + Number(after.startsWith(' ')), inserted)
      setActiveId(undefined)
      element.focus()
      return
    }
    onChooseSlashItem?.(item)
    if (item.kind === 'command') {
      const inserted = `${item.token} `
      replaceText(0, draft.length - after.trimStart().length, inserted)
    } else {
      nextCaret.current = before.length
      onDraftChange(before + (token.start === 0 ? after.replace(/^\s+/, '') : after))
    }
    setActiveId(undefined)
  }

  useFittedHeight(textarea, draft)
  useLayoutEffect(() => {
    const element = textarea.current
    const at = nextCaret.current
    if (!element || at === undefined) return
    nextCaret.current = undefined
    if (typeof at === 'number') element.setSelectionRange(at, at)
    else element.setSelectionRange(at.start, at.end, at.direction)
    setCaret({ draft: element.value, at: element.selectionStart })
  }, [draft])

  const handleKeyDown = (event: KeyboardEvent<HTMLTextAreaElement>) => {
    if (event.nativeEvent.isComposing) return
    // Escape that already closed a tooltip or a quote button does not also count toward Stop.
    if (event.key === 'Escape' && event.defaultPrevented) return
    const leave = tabMovesFocus.current
    tabMovesFocus.current = false
    if (armedStop && event.key !== 'Escape') setArmedStop(undefined)
    if (event.key === 'Tab' && (leave || event.shiftKey || event.ctrlKey || event.metaKey || event.altKey)) return
    // Closing an editor can transfer focus while Enter is still down.
    if (event.key === 'Enter' && event.repeat && !event.shiftKey) {
      event.preventDefault()
      return
    }

    if (menuOpen) {
      if (event.key === 'ArrowDown' || event.key === 'ArrowUp') {
        if (event.shiftKey || event.ctrlKey || event.metaKey || event.altKey) return
        event.preventDefault()
        const step = event.key === 'ArrowDown' ? 1 : -1
        if (optionCount > 0)
          highlight(active < 0 ? (step > 0 ? 0 : optionCount - 1) : (active + step + optionCount) % optionCount)
        return
      }
      if ((event.key === 'Enter' && !event.shiftKey) || event.key === 'Tab') {
        const item = items[active]
        if (item || (retry && active === items.length)) {
          event.preventDefault()
          if (item) chooseItem(item)
          else onRetry?.()
          return
        }
        if (!fileOpen && event.key === 'Enter') {
          event.preventDefault()
          return
        }
      }
      if (!fileOpen && event.key === 'Tab' && slashMenu?.onManage) {
        event.preventDefault()
        manage.current?.focus()
        return
      }
      if (event.key === 'Escape') {
        event.preventDefault()
        if (token) setDismissed({ start: token.start, query: token.query, file: fileOpen })
        return
      }
    }

    const element = event.currentTarget
    if (event.key === 'Tab' && !readOnly) {
      event.preventDefault()
      const { selectionStart: start, selectionEnd: end } = element
      const indent = '    '
      if (start === end) {
        replaceText(start, end, indent)
      } else {
        const line = draft.slice(0, start).lastIndexOf('\n') + 1
        // An endpoint at column zero belongs to the previous selected line.
        const selected = draft.slice(line, end)
        const indented = indent + selected.replace(/\n(?!$)/g, '\n' + indent)
        replaceText(line, end, indented, {
          start: start + indent.length,
          end: end + indented.length - selected.length,
          direction: element.selectionDirection
        })
      }
      return
    }
    // Backspace at the very start removes the last skill pill.
    const lastSkill = skills.at(-1)
    if (event.key === 'Backspace' && lastSkill && element.selectionStart === 0 && element.selectionEnd === 0) {
      event.preventDefault()
      onRemoveSkill?.(lastSkill.id)
      return
    }

    if (
      event.key === 'ArrowUp' &&
      onBringBack &&
      !message &&
      !attachments.length &&
      !comments.length &&
      !skills.length &&
      !restoredAttachmentCount &&
      !editing &&
      !readOnly &&
      !(event.metaKey || event.ctrlKey || event.altKey || event.shiftKey)
    ) {
      event.preventDefault()
      onBringBack()
      return
    }

    if (event.key === 'Enter' && !event.shiftKey) {
      event.preventDefault()
      const modified = hasModKey(event)
      const mode = modified && alternateMode ? alternateMode : sendMode
      const reason = reasonForMode(mode)
      if (!hasDraft || reason !== undefined) {
        // The reason is said beside the draft: Stop holds the send slot while a Turn works, and an
        // idle Send names it only on hover (GEN-285). A read-only box already shows it in place of
        // the placeholder, and a short wait shows its progress in the send slot.
        if (hasDraft && !readOnly && !pending) setHeldReason(reason)
        return
      }
      setHeldReason(undefined)
      onSend(mode)
      return
    }

    if (event.key === 'Escape' && !editing) tabMovesFocus.current = true
    if (event.key === 'Escape' && editing) {
      event.preventDefault()
      editing.onCancel()
      return
    }

    if (event.key === 'Escape' && turn === 'working') {
      event.preventDefault()
      // Holding the key repeats it; only a second press confirms.
      if (event.repeat) return
      setArmedStop(armedStop ? undefined : { target: stopTarget, draft })
      if (armedStop) onStop()
    }
  }

  const startNewSession = readOnly && onStartNewSession
  const restore = readOnly && onRestore
  const hasLocation = Boolean(locationControls || startNewSession || restore)
  const controlsRow = useRef<HTMLDivElement>(null)
  const compact = useCompactRow(controlsRow, String(hasLocation))

  const attach = onAttach ? (
    <IconButton
      data-slot="composer-attach"
      size="lg"
      side="top"
      label="Attach file"
      disabled={attachDisabled}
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
          {/* A working Turn keeps Stop in the send slot, so the pointer saves here. */}
          {turn !== 'idle' ? (
            <Button
              size="xs"
              variant="outline"
              aria-label="Save the queued message"
              disabled={!hasDraft || primaryReason !== undefined}
              onClick={() => onSend(sendMode)}
              onMouseDown={(event) => event.preventDefault()}
            >
              Save
            </Button>
          ) : null}
        </div>
      ) : null}
      {draftLead}
      {restoredAttachmentCount > 0 && (
        <p role="status" className="px-1 py-1 text-xs text-muted-foreground">
          Retry checks the previous message with {restoredAttachmentCount} original{' '}
          {restoredAttachmentCount === 1 ? 'attachment' : 'attachments'}. Unsent files may need to be reattached.
        </p>
      )}
      <AttachmentChips attachments={attachments} onRemove={onRemoveAttachment} onInspect={onInspectAttachment} />
      {attachmentFeedback}
      {/* Present while empty, so assistive technology announces the reason when it appears. */}
      <p role="status" data-slot="composer-reason" className="px-1 py-1 text-xs text-muted-foreground empty:hidden">
        {shownReason}
      </p>
      {comments.length > 0 && (
        <ReviewCommentPills
          comments={comments}
          editQuote={onEditQuote}
          remove={
            onRemoveComment &&
            ((index) => {
              onRemoveComment(index)
              textarea.current?.focus()
            })
          }
        />
      )}
      <SkillPills skills={skills} onRemove={onRemoveSkill && removeSkill} />
      <SessionReferences
        ids={references.ids}
        onRemove={
          readOnly || pending
            ? undefined
            : (index) => {
                references.remove(index)
                textarea.current?.focus()
              }
        }
      />
      <textarea
        ref={textarea}
        value={draft}
        rows={1}
        readOnly={readOnly}
        autoFocus={autoFocus}
        aria-label={draftLabel}
        maxLength={maxLength}
        aria-description="Tab indents. Press Escape then Tab to move focus forward."
        onBlur={() => {
          tabMovesFocus.current = false
          setArmedStop(undefined)
        }}
        // A prompt is not prose: macOS autocorrect would rewrite code, paths and other languages.
        spellCheck={false}
        autoCorrect="off"
        autoCapitalize="off"
        placeholder={readOnly && disabledReason ? disabledReason : (placeholder ?? messageHint(turn, sendMode))}
        role={slashMenu || fileMentions ? 'combobox' : undefined}
        aria-autocomplete={slashMenu || fileMentions ? 'list' : undefined}
        aria-expanded={slashMenu || fileMentions ? menuOpen : undefined}
        aria-controls={menuOpen ? menuId : undefined}
        aria-activedescendant={menuOpen && active >= 0 ? optionId(menuId, active) : undefined}
        aria-describedby={menuOpen && slashItems[active]?.hint ? slashHintId(menuId) : undefined}
        onChange={(event) => {
          setActiveId(undefined)
          const { value, selectionStart: at } = event.target
          if ((fileMentions && value.includes('@')) || (slashMenu && value.includes('/')))
            setCaret({ draft: value, at })
          onDraftChange(value)
        }}
        onSelect={(event) => {
          const element = event.currentTarget
          const { value, selectionStart, selectionEnd } = element
          if (!(fileMentions && value.includes('@')) && !(slashMenu && value.includes('/'))) return
          const at = selectionStart === selectionEnd ? selectionStart : -1
          if (at !== position || caret?.draft !== value) setCaret({ draft: value, at })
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
      disabledReason={primaryReason}
      alternateDisabledReason={alternateReason}
      pending={pending}
      onSend={onSend}
      onStop={onStop}
    />
  )
  const controls = hasLocation ? (
    <div
      ref={controlsRow}
      data-slot="composer-controls"
      data-compact={compact || undefined}
      // They fill the foot row up to Send.
      className="@container/controls mr-2 flex min-w-0 flex-1 items-center justify-between gap-2 data-compact:flex-wrap"
    >
      <div data-slot="composer-location" className="flex-1 justify-between composer-track">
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
    </div>
  ) : null

  return (
    <div ref={references.owner} data-slot="composer" className={cn('flex min-w-0 flex-col gap-1.5', className)}>
      <div
        data-slot="composer-bar"
        className="flex min-w-0 flex-col rounded-composer bg-popover p-2 surface-glass transition-control focus-field-within not-focus-within:shadow-none before:hidden"
      >
        {menuOpen ? (
          <ComposerMenu
            files={fileOpen}
            id={menuId}
            items={items}
            status={menuStatus}
            retry={retry}
            activeIndex={active}
            onActiveIndexChange={highlight}
            onChoose={chooseItem}
            onRetry={onRetry}
            manageRef={manage}
            onManage={
              !fileOpen && slashMenu?.onManage
                ? () => slashMenu.onManage?.(tokenQuery ?? '', slashItems.length === 0)
                : undefined
            }
            onReturn={() => textarea.current?.focus()}
          />
        ) : null}
        {draftColumn}
        <div data-slot="composer-foot" className="flex min-w-0 items-center gap-1">
          {attach}
          {controls}
          {turn === 'idle' ? (draftAction ?? send) : send}
        </div>
      </div>
      {interrupted &&
      onBringBack &&
      !message &&
      !attachments.length &&
      !restoredAttachmentCount &&
      !readOnly &&
      !editing &&
      !pending ? (
        <Button
          variant="ghost"
          className="self-start"
          onClick={() => {
            onBringBack()
            textarea.current?.focus()
          }}
        >
          <ComposeEditSquareIcon /> Edit stopped message
        </Button>
      ) : null}
    </div>
  )
}

/** The Retry row's place among the menu's options. */
const retryOption = 'slash-menu:retry'

/**
 * The `/query` the caret ends, when its slash starts the draft or follows whitespace. Names may
 * hold `:` but no further slash, so a path is not a query.
 */
export function slashTokenAt(draft: string, caret: number): { start: number; query: string } | undefined {
  let start = caret
  while (start > 0 && !/\s/.test(draft[start - 1]!)) start--
  const word = draft.slice(start, caret)
  if (!word.startsWith('/') || word.includes('/', 1)) return undefined
  return { start, query: word.slice(1) }
}
