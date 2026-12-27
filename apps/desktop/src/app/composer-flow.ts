import { ComposerDraftStorage, type ComposerDraft } from './composer-draft-storage.ts'
import { splitSessionReferences, withSessionReferences } from '../lib/session-reference-text.ts'
import { messageWithComments, reviewComment, type ReviewComment, type ReplyComment } from './review-comments.ts'
import { attachmentTargetKey } from '../app-source/attachment-source.ts'
import type {
  AttachmentDragEvent,
  AttachmentIntakeResult,
  AttachmentState,
  AttachmentTarget,
  NativeAttachmentSource
} from '../app-source/attachment-source'
import { UnconfirmedCommand, type SessionSource } from '../app-source/session-source.ts'
import type { SendBlock } from './send-block'
import type {
  AttachedMessageTarget,
  Command,
  CommandReceipt,
  HistoryItem,
  MessageAttachment,
  SkillSelection
} from '../generated/contracts'
import type { LaunchPreparation } from './branch-flow'

export type ComposerSendMode = 'send' | 'queue' | 'steer'
type PrimarySendMode = Exclude<ComposerSendMode, 'steer'>
/** Transient composer state of one draft or Session, keyed like its draft. */
export type ComposerTargetStatus = { sending?: boolean; error?: string; dragging?: boolean }
/**
 * A queued message being edited in its Session's composer (T3 Code's queued edit). The Session's
 * own draft stays as it was; Enter saves the edit, Cancel or Escape ends it.
 */
export type QueuedMessageEdit = {
  sessionId: string
  messageId: string
  originalText: string
  text: string
  /** The message's attachments that the edit keeps, in order. */
  attachments: MessageAttachment[]
  /** The message's Skills after the edit, in order (GEN-75). */
  skills: SkillSelection[]
  /** Removing a saved attachment changes the message even when the text is unchanged. */
  removedAttachment?: boolean
  /** A changed Skill selection changes the message even when the text is unchanged. */
  changedSkills?: boolean
  saving?: boolean
}
/** The engine's refusal of an edit whose message started or was removed. */
export const noLongerQueued = 'Queued message is no longer queued'
export type { ComposerDraft } from './composer-draft-storage.ts'
export type ComposerFlowState = {
  drafts: Record<string, ComposerDraft>
  /** Queued message edits, keyed like the Session's draft; they last for the app run. */
  edits: Record<string, QueuedMessageEdit>
  /** The queue above the composer shows only its count and next message; one choice for the app run. */
  queueCollapsed?: boolean
  /** Sending, errors and drags belong to the target that started them, never to the composer in view. */
  targets: Record<string, ComposerTargetStatus>
  attachments?: AttachmentState
}
const idle: ComposerTargetStatus = Object.freeze({})
const PASTED_TEXT_ATTACHMENT_THRESHOLD_BYTES = 100 * 1024
const commentStorageError = 'Could not save review comments. Free local storage or shorten the comment and try again.'
const pendingStorageError = 'Message not sent. Make room for the delivery record in local storage and try again.'
const attachmentWhileSending = 'Wait for this message to finish before adding attachments.'
const restoredAttachmentRefusal = 'Reattach the original files or edit the draft before sending again.'

type ComposerContext = {
  target: AttachmentTarget
  /** The engine's draft revision a first message is written against. */
  draftRevision?: string | null
  turnId?: string
  block?: SendBlock
  archived?: boolean
  isCurrent?: () => boolean
  canSubmitDraft?: () => boolean
  /**
   * Runs before a first message is sent, once the send is under way: New session's pending
   * branch is checked out here. Nothing is sent unless it proceeds.
   */
  prepareLaunch?: (draftRevision: string | null) => Promise<LaunchPreparation>
  /** Runs as an accepted action starts; `mode` says which action the user chose. */
  beforeSend(mode: ComposerSendMode): void
  waitForFork?: (turnId: string) => Promise<string | undefined>
  firstMessageAccepted(sessionId: string): void
}

function archivedTarget({ archived, block }: ComposerContext) {
  return archived || block?.kind === 'archived'
}

/**
 * A send saved with the draft before dispatch. An uncertain receipt can be retried unchanged.
 * A refused restored attachment send stays only to guard against sending without its files.
 */
type UnconfirmedSend = {
  commandId: string
  /** The exact command dispatched; sending again submits it unchanged. */
  command: Command
  /** The action the user chose; only the same action resends this command. */
  mode: ComposerSendMode
  /** A receipt stays on the shortcut that submitted it. */
  viaAlternate?: true
  text: string
  /** The draft text sent, before comments and Skills; words typed after it stay for the next message. */
  draftText?: string
  attachmentIds: string[]
  /** The Skills sent, by name; a changed selection is another message. */
  skillNames?: string[]
  consumeIds?: string[]
  restoredRefused?: true
  /** The Turn a steer was written for. */
  steerTurnId?: string
}

/** A persisted attempt can only repeat its original message action on its original target. */
function validAttempt(key: string, pending: UnconfirmedSend) {
  const command = pending?.command
  const ids = (value: unknown): value is string[] =>
    Array.isArray(value) && value.every((id) => typeof id === 'string' && id.length > 0)
  if (
    !command ||
    typeof command !== 'object' ||
    !('text' in command) ||
    typeof pending.commandId !== 'string' ||
    !pending.commandId ||
    command.commandId !== pending.commandId ||
    typeof pending.text !== 'string' ||
    command.text !== pending.text ||
    !ids(pending.attachmentIds) ||
    (pending.draftText !== undefined && typeof pending.draftText !== 'string') ||
    (pending.skillNames !== undefined && !ids(pending.skillNames))
  )
    return false
  const session = (id: string) => typeof id === 'string' && !!id && key === attachmentTargetKey({ kind: 'session', id })
  const draft = key.startsWith('["draft",')
  const count = pending.attachmentIds.length
  if (!count && pending.consumeIds !== undefined) return false
  if (pending.restoredRefused !== undefined && (pending.restoredRefused !== true || !count)) return false
  if (command.kind === 'submitAttachedMessage') {
    if (!ids(command.attachmentIds) || command.attachmentIds.length !== count) return false
    if (
      count &&
      (!ids(pending.consumeIds) ||
        pending.consumeIds.length !== count ||
        !pending.attachmentIds.every((id, i) => pending.consumeIds?.[i] === id))
    )
      return false
    const target = command.target
    if (target?.kind === 'draft') return draft && pending.mode === 'send'
    if (target?.kind === 'steer')
      return session(target.sessionId) && pending.mode === 'steer' && target.expectedTurnId === pending.steerTurnId
    if (target?.kind === 'queue') return session(target.sessionId) && pending.mode === 'queue'
    return target?.kind === 'session' && session(target.sessionId) && pending.mode === 'send'
  }
  if (count) return false
  switch (command.kind) {
    case 'startSession':
      return draft && pending.mode === 'send'
    case 'sendMessage':
      return session(command.sessionId) && pending.mode === 'send'
    case 'queueMessage':
      return session(command.sessionId) && pending.mode === 'queue'
    case 'steerTurn':
      return session(command.sessionId) && pending.mode === 'steer' && command.expectedTurnId === pending.steerTurnId
    default:
      return false
  }
}

type ComposerSource = Pick<
  SessionSource,
  'attachments' | 'captureAttachedDraft' | 'commandId' | 'submit' | 'workControl' | 'draftScope'
>

function outgoingText(draft: ComposerDraft | undefined) {
  const value = draft?.text ?? ''
  if (!draft?.comments?.length) return value
  const { text, ids } = splitSessionReferences(value)
  return withSessionReferences(messageWithComments(text, draft.comments), ids)
}

/**
 * What was typed after the sent text while its receipt was outstanding. Undefined when the sent
 * text itself was edited: the draft is then another message and stays whole.
 */
function typedAfter(current: ComposerDraft | undefined, sent: ComposerDraft | undefined) {
  const now = splitSessionReferences(current?.text ?? '')
  const before = splitSessionReferences(sent?.text ?? '')
  // Removing or replacing a sent Session reference edits the whole message.
  if (!now.text.startsWith(before.text) || before.ids.some((id) => !now.ids.includes(id))) return undefined
  const added = now.text.slice(before.text.length)
  // "test" that became "tests" is a correction, not more to say.
  if (before.text && /\S$/.test(before.text) && /^\S/.test(added)) return undefined
  // Drop the space that parted the two, but keep the first line's indentation.
  const parting = /^(?:[^\S\n]*\n)+/.exec(added)?.[0]
  return withSessionReferences(
    !added.trim() ? '' : parting ? added.slice(parting.length) : added.trimStart(),
    now.ids.filter((id) => !before.ids.includes(id))
  )
}

type TargetComposerSnapshot = {
  key: string
  draft: ComposerDraft | undefined
  edit: QueuedMessageEdit | undefined
  targetStatus: ComposerTargetStatus
  attachments: ComposerFlowState['attachments']
  queueCollapsed: boolean | undefined
}

/** One window owns the drafts and outstanding receipts, even while their panes are closed. */
class ComposerStore {
  readonly storage: ComposerDraftStorage
  constructor(scope?: string) {
    this.storage = new ComposerDraftStorage(scope)
    this.state = { drafts: this.storage.read(), edits: {}, targets: {} }
  }
  readonly listeners = new Set<() => void>()
  readonly targetListeners = new Set<{ listener: () => void; target: () => string }>()
  readonly unconfirmed = new Map<string, Map<ComposerSendMode, UnconfirmedSend>>()
  readonly restoredFiles = new WeakSet<UnconfirmedSend>()
  state: ComposerFlowState
  closed = false
}

/** Each pane resolves actions against its own current target in the shared window store. */
export class ComposerFlow {
  private readonly store: ComposerStore
  private readonly ownsStore: boolean
  private detached = false
  private readonly stopAttachments?: () => void
  private readonly dragOwners = new Set<() => void>()
  private readonly source: ComposerSource
  private readonly context: () => ComposerContext
  private targetSnapshot?: TargetComposerSnapshot

  constructor(source: ComposerSource, context: () => ComposerContext, owner?: ComposerFlow) {
    this.source = source
    this.context = context
    this.store = owner?.store ?? new ComposerStore(source.draftScope)
    this.ownsStore = !owner
    if (owner) return
    this.store.state.attachments = source.attachments?.read()
    for (const [key, saved] of Object.entries(this.store.storage.readPending())) {
      const attempts = new Map<ComposerSendMode, UnconfirmedSend>()
      if (Array.isArray(saved))
        for (const pending of saved as UnconfirmedSend[])
          if (validAttempt(key, pending)) {
            attempts.set(pending.mode, pending)
            // The renderer loses its local file handles on reload. Only the
            // original host command may resolve this outstanding receipt.
            if (pending.attachmentIds.length && !this.state.attachments?.drafts[key]?.length)
              this.store.restoredFiles.add(pending)
          }
      if (attempts.size) this.store.unconfirmed.set(key, attempts)
    }
    this.stopAttachments = source.attachments?.subscribe(() => {
      const attachments = source.attachments?.read()
      for (const key of this.store.unconfirmed.keys()) {
        const before = this.state.attachments?.drafts[key] ?? []
        const after = attachments?.drafts[key] ?? []
        if (before === after || (before.length === after.length && before.every((file, i) => file.id === after[i]?.id)))
          continue
        // Remote files can be reselected after a reload. Resolve the original
        // intent first, even when its local File objects have been replaced.
        this.editedPayload(key)
      }
      this.update({ attachments })
    })
  }

  private get state() {
    return this.store.state
  }

  private get closed() {
    return this.detached || this.store.closed
  }

  read = () => this.state
  subscribe = (listener: () => void) => {
    if (!this.closed) this.store.listeners.add(listener)
    return () => this.store.listeners.delete(listener)
  }

  /** Target-scoped snapshot so typing in one split pane does not notify or rerender unrelated panes. */
  readTarget = (): TargetComposerSnapshot => {
    const key = attachmentTargetKey(this.target)
    const draft = this.state.drafts[key]
    const edit = this.state.edits[key]
    const targetStatus = this.state.targets[key] ?? idle
    const attachments = this.state.attachments
    const queueCollapsed = this.state.queueCollapsed
    const previous = this.targetSnapshot
    if (
      previous &&
      previous.key === key &&
      previous.draft === draft &&
      previous.edit === edit &&
      previous.targetStatus === targetStatus &&
      previous.attachments === attachments &&
      previous.queueCollapsed === queueCollapsed
    ) {
      return previous
    }
    this.targetSnapshot = { key, draft, edit, targetStatus, attachments, queueCollapsed }
    return this.targetSnapshot
  }

  subscribeTarget = (listener: () => void) => {
    if (this.closed) return () => {}
    const entry = { listener, target: () => attachmentTargetKey(this.target) }
    this.store.targetListeners.add(entry)
    return () => this.store.targetListeners.delete(entry)
  }

  private update(patch: Partial<ComposerFlowState>, targetKey?: string) {
    // A detached pane cannot begin another action, but existing receipts still settle in the window.
    if (this.store.closed) return
    this.store.state = { ...this.state, ...patch }
    for (const listener of this.store.listeners) listener()
    for (const entry of this.store.targetListeners) {
      if (!targetKey || entry.target() === targetKey) entry.listener()
    }
  }

  private patch(key: string, patch: ComposerTargetStatus) {
    this.update({ targets: { ...this.state.targets, [key]: { ...this.state.targets[key], ...patch } } }, key)
  }

  /** The sending, error and drag state of a target; the composer in view by default. */
  status = (target = this.target): ComposerTargetStatus => this.state.targets[attachmentTargetKey(target)] ?? idle

  /** A newer error from another action replaces this target's composer error. */
  dismissError(target = this.target) {
    const key = attachmentTargetKey(target)
    if (this.state.targets[key]?.error !== undefined) this.patch(key, { error: undefined })
  }

  get native(): NativeAttachmentSource | undefined {
    return this.source.attachments
  }

  get target() {
    return this.context().target
  }

  get draftAttachments() {
    return this.source.attachments?.draft(this.target) ?? []
  }

  get attachmentBlockReason(): string | undefined {
    const blocked = this.draftAttachments.filter((item) => item.status !== 'ready')
    if (!blocked.length) return undefined
    if (blocked.some((item) => item.status === 'error'))
      return 'Retry or remove attachments that could not be prepared.'
  }

  readDraft = (target = this.target) => this.state.drafts[attachmentTargetKey(target)]?.text

  /** Session drafts to reconcile against the engine's authoritative saved Sessions. */
  savedSessionIds(): string[] {
    const keys = new Set(this.store.unconfirmed.keys())
    for (const [key, draft] of Object.entries(this.state.drafts)) {
      if (draft.text || draft.skills?.length || draft.comments?.length) keys.add(key)
    }
    for (const [key, files] of Object.entries(this.state.attachments?.drafts ?? {})) {
      if (files.length) keys.add(key)
    }
    const ids: string[] = []
    for (const key of keys) {
      if (!key.startsWith('["session",')) continue
      try {
        const target: unknown = JSON.parse(key)
        if (Array.isArray(target) && target.length === 2 && typeof target[1] === 'string' && target[1])
          ids.push(target[1])
      } catch {
        // An invalid saved key does not name a Session.
      }
    }
    return ids
  }

  setDraft = (value: string) => {
    const context = this.context()
    const key = attachmentTargetKey(context.target)
    if (this.closed || archivedTarget(context) || (this.state.drafts[key]?.text ?? '') === value) return
    // A remote edit can be undone even after a reload. retryOf checks the actual
    // payload before using the saved ID, so different text still starts a new send.
    const attempts = this.store.unconfirmed.get(key)
    if (attempts && !this.source.draftScope) {
      for (const pending of [...attempts.values()]) {
        // Keep an uncertain send only while the draft still starts with what it sent;
        // editing the sent text still starts another message.
        if (
          pending.restoredRefused ||
          typedAfter({ text: value }, { text: pending.draftText ?? pending.text }) === undefined
        )
          this.forget(key, pending)
      }
    }
    this.store.storage.write(key, value)
    this.update({ drafts: { ...this.state.drafts, [key]: { ...this.state.drafts[key], text: value } } }, key)
  }

  readComments = (): ReviewComment[] => {
    const target = this.target
    if (target.kind !== 'session' || this.editing(target)) return []
    return this.state.drafts[attachmentTargetKey(target)]?.comments ?? []
  }

  private setComments(key: string, comments: ReviewComment[]) {
    if (!this.store.storage.writeComments(key, comments)) {
      this.patch(key, { error: commentStorageError })
      return false
    }
    this.editedPayload(key)
    const draft = { ...(this.state.drafts[key] ?? { text: '' }), comments: comments.length ? comments : undefined }
    this.update({ drafts: { ...this.state.drafts, [key]: draft } }, key)
    const error = this.state.targets[key]?.error
    if (error === commentStorageError || error === pendingStorageError) this.patch(key, { error: undefined })
    return true
  }

  addComment = (sessionId: string, value: ReviewComment) => this.saveComment(sessionId, value)

  editQuote = (sessionId: string, original: ReplyComment, comment: string) =>
    this.saveComment(sessionId, { quote: original.quote, comment }, original)

  private saveComment(sessionId: string, value: ReviewComment, original?: ReplyComment): boolean {
    const { target, block, archived } = this.context()
    if (
      this.closed ||
      target.kind !== 'session' ||
      !sessionId ||
      target.id !== sessionId ||
      archived ||
      block?.kind === 'archived' ||
      block?.kind === 'sending' ||
      this.editing(target) ||
      this.status(target).sending
    )
      return false
    const comment = reviewComment(value)
    if (!comment) return false
    const key = attachmentTargetKey(target)
    const comments = this.state.drafts[key]?.comments ?? []
    if (!original) return this.setComments(key, [...comments, comment])
    // Identical passages may have different notes. Reject stale editors after removal or replacement.
    if (!comments.includes(original)) return false
    if ('quote' in comment && original.comment === comment.comment && original.quote === comment.quote) return true
    return this.setComments(
      key,
      comments.map((entry) => (entry === original ? comment : entry))
    )
  }

  removeComment = (index: number) => {
    const { target, block, archived } = this.context()
    const comments = this.readComments()
    if (
      this.closed ||
      archived ||
      block?.kind === 'archived' ||
      this.status(target).sending ||
      !Number.isInteger(index) ||
      !comments[index]
    )
      return
    this.setComments(
      attachmentTargetKey(target),
      comments.filter((_, i) => i !== index)
    )
  }

  /** The Skills chosen for a draft, the composer in view by default. */
  readSkills = (target = this.target): SkillSelection[] => this.state.drafts[attachmentTargetKey(target)]?.skills ?? []

  private setSkills(key: string, skills: SkillSelection[]) {
    this.editedPayload(key)
    this.store.storage.writeSkills(key, skills)
    const draft = { ...(this.state.drafts[key] ?? { text: '' }), skills: skills.length ? skills : undefined }
    this.update({ drafts: { ...this.state.drafts, [key]: draft } }, key)
  }

  /** Adds a Skill pill after the others; one already chosen is not added twice. */
  addSkill = (skill: SkillSelection) => {
    const context = this.context()
    const { target } = context
    if (this.closed || archivedTarget(context) || this.status(target).sending) return
    const key = attachmentTargetKey(target)
    const edit = this.state.edits[key]
    if (edit) {
      if (!edit.saving && !edit.skills.some((chosen) => sameSkill(chosen, skill)))
        this.setEdit(key, { ...edit, skills: [...edit.skills, skill], changedSkills: true })
      return
    }
    const skills = this.readSkills(target)
    if (skills.some((chosen) => sameSkill(chosen, skill))) return
    this.setSkills(key, [...skills, skill])
  }

  removeSkill = (name: string) => {
    const context = this.context()
    const { target } = context
    if (this.closed || archivedTarget(context) || this.status(target).sending) return
    const key = attachmentTargetKey(target)
    const edit = this.state.edits[key]
    if (edit) {
      if (!edit.saving && edit.skills.some((skill) => skill.name === name))
        this.setEdit(key, {
          ...edit,
          skills: edit.skills.filter((skill) => skill.name !== name),
          changedSkills: true
        })
      return
    }
    const skills = this.readSkills(target)
    if (!skills.some((skill) => skill.name === name)) return
    this.setSkills(
      key,
      skills.filter((skill) => skill.name !== name)
    )
  }

  /** New session moved to another instance or folder: pills chosen for the earlier one leave. */
  keepSkillsOf(target: AttachmentTarget, providerInstance: string, workspace: string) {
    const skills = this.readSkills(target)
    const kept = skills.filter((skill) => skill.providerInstance === providerInstance && skill.workspace === workspace)
    if (!this.closed && !this.status(target).sending && kept.length !== skills.length)
      this.setSkills(attachmentTargetKey(target), kept)
  }

  removeSession(sessionId: string) {
    if (this.closed) return
    this.native?.removeSession(sessionId)
    const key = attachmentTargetKey({ kind: 'session', id: sessionId })
    this.forgetAll(key)
    if (!(key in this.state.drafts) && !(key in this.state.targets) && !(key in this.state.edits)) return
    const drafts = { ...this.state.drafts }
    const targets = { ...this.state.targets }
    const edits = { ...this.state.edits }
    delete drafts[key]
    delete targets[key]
    delete edits[key]
    this.store.storage.write(key, '')
    this.store.storage.writeSkills(key, undefined)
    this.store.storage.writeComments(key, undefined)
    this.update({ drafts, targets, edits })
  }

  private showIntake(target: AttachmentTarget, { reason }: AttachmentIntakeResult) {
    this.patch(attachmentTargetKey(target), { error: reason })
  }

  pick = async () => {
    const context = this.context()
    const { target, isCurrent = () => true } = context
    if (archivedTarget(context) || this.status(target).sending) return
    try {
      if (this.native && !this.closed) {
        const result = await this.native.pick(
          target,
          () => isCurrent() && !archivedTarget(this.context()) && !this.status(target).sending
        )
        if (isCurrent() && (result.ids.length || result.reason)) this.showIntake(target, result)
      }
    } catch (error) {
      if (isCurrent()) this.patch(attachmentTargetKey(target), { error: String(error) })
    }
  }

  files = (origin: 'drop' | 'paste', files: File[]) => {
    const { target, block, archived } = this.context()
    if (this.closed || archived || block?.kind === 'archived') return
    const reason = this.status(target).sending
      ? attachmentWhileSending
      : this.editing(target)
        ? editAttachmentReason
        : undefined
    if (reason) {
      this.patch(attachmentTargetKey(target), { error: reason })
      return
    }
    if (this.native) this.showIntake(target, this.native.files(target, origin, files))
  }

  /** Puts a saved message's text and copies of its files in its Session's empty box; review comments there stay. */
  restoreSent = (message: HistoryItem, text: string) => {
    const context = this.context()
    const { target } = context
    if (this.closed || archivedTarget(context) || this.status(target).sending || this.editing(target)) return
    if (target.kind !== 'session' || target.id !== message.sessionId) return
    const pending = this.store.unconfirmed.get(attachmentTargetKey(target))
    const hasRestored = pending ? [...pending.values()].some((entry) => this.store.restoredFiles.has(entry)) : false
    if (this.readDraft(target) || this.draftAttachments.length || hasRestored) return
    this.setDraft(text)
    if (message.attachments?.length) this.native?.restoreSent(target.id, message.id, message.attachments)
  }

  pasteText = (text: string) => {
    if (
      !this.native ||
      archivedTarget(this.context()) ||
      this.status().sending ||
      this.editing() ||
      !text ||
      (text.length < PASTED_TEXT_ATTACHMENT_THRESHOLD_BYTES &&
        new TextEncoder().encode(text).byteLength < PASTED_TEXT_ATTACHMENT_THRESHOLD_BYTES)
    )
      return false
    const names = new Set(this.draftAttachments.map((item) => item.name.toLowerCase()))
    let name = 'pasted-text.txt'
    for (let i = 2; names.has(name); i++) name = `pasted-text-${i}.txt`
    this.files('paste', [new File([text], name, { type: 'text/plain' })])
    return true
  }

  /**
   * Native file drops for a mounted, visible composer. Nothing listens while no
   * composer is in view, and `accepts` refuses a gesture while the composer is
   * covered or switching, so such a drop attaches nothing. Returns the release.
   */
  listenDrag = (accepts: () => boolean) => {
    const native = this.native
    if (!native || this.closed) return () => {}
    let owned = true
    let stopListening: (() => void) | undefined
    let drop: { id: number; target: AttachmentTarget; isCurrent: () => boolean } | undefined
    const end = () => {
      if (drop) this.patch(attachmentTargetKey(drop.target), { dragging: false })
      drop = undefined
    }
    const onDrag = (event: AttachmentDragEvent) => {
      if (!owned || this.closed) return
      if (event.kind === 'enter') {
        end()
        if (!accepts()) return
        const context = this.context()
        if (archivedTarget(context)) return
        const { target, isCurrent = () => true } = context
        drop = { id: event.id, target, isCurrent }
        this.patch(attachmentTargetKey(target), { dragging: true })
      } else if (drop?.id === event.id) {
        const { target, isCurrent } = drop
        end()
        if (event.kind === 'drop' && accepts() && isCurrent() && !archivedTarget(this.context())) {
          const result = this.status(target).sending
            ? { ids: [], reason: attachmentWhileSending }
            : native.paths(target, 'drop', event.paths, event.id)
          this.showIntake(target, result)
        }
      }
    }
    const release = () => {
      owned = false
      this.dragOwners.delete(release)
      stopListening?.()
      end()
    }
    this.dragOwners.add(release)
    native.listenDrag(onDrag).then(
      (stop) => {
        if (owned) stopListening = stop
        else stop()
      },
      (error: unknown) => {
        if (owned) this.patch(attachmentTargetKey(this.target), { error: String(error) })
      }
    )
    return release
  }

  removeAttachment = (id: string) => {
    const context = this.context()
    const { target } = context
    if (this.closed || archivedTarget(context) || this.status(target).sending) return
    const result = this.source.attachments?.remove(target, id)
    if (result) void result.catch((error: unknown) => this.patch(attachmentTargetKey(target), { error: String(error) }))
  }

  retryAttachment = (id: string) => {
    const context = this.context()
    const { target, isCurrent = () => true } = context
    if (this.closed || archivedTarget(context)) return
    const mayRetry = () => isCurrent() && !archivedTarget(this.context())
    void this.source.attachments?.retry(target, id, mayRetry).catch((error: unknown) => {
      if (mayRetry()) this.patch(attachmentTargetKey(target), { error: String(error) })
    })
  }

  setQueueCollapsed = (collapsed: boolean) => {
    if (!this.closed && !!this.state.queueCollapsed !== collapsed) this.update({ queueCollapsed: collapsed })
  }

  /** The queued message edit of a Session, the one in view by default. */
  editing = (target = this.target): QueuedMessageEdit | undefined =>
    target.kind === 'session' ? this.state.edits[attachmentTargetKey(target)] : undefined

  private setEdit(key: string, edit: QueuedMessageEdit | undefined) {
    const edits = { ...this.state.edits }
    if (edit) edits[key] = edit
    else delete edits[key]
    this.update({ edits }, key)
  }

  /** Loads a queued message into its Session's composer; an edit of another message there ends. */
  beginEdit = (
    sessionId: string,
    message: { id: string; text: string; attachments?: MessageAttachment[]; skills?: SkillSelection[] }
  ) => {
    const context = this.context()
    if (this.closed || (context.target.id === sessionId && archivedTarget(context))) return
    const key = attachmentTargetKey({ kind: 'session', id: sessionId })
    if (this.state.edits[key]?.saving) return
    this.setEdit(key, {
      sessionId,
      messageId: message.id,
      originalText: message.text,
      text: message.text,
      attachments: message.attachments ?? [],
      skills: message.skills ?? []
    })
    this.dismissError({ kind: 'session', id: sessionId })
  }

  setEditText = (text: string) => {
    const context = this.context()
    if (archivedTarget(context)) return
    const key = attachmentTargetKey(context.target)
    const edit = this.state.edits[key]
    if (!edit || edit.saving || edit.text === text) return
    this.setEdit(key, { ...edit, text })
  }

  removeEditAttachment = (id: string) => {
    const context = this.context()
    if (archivedTarget(context)) return
    const key = attachmentTargetKey(context.target)
    const edit = this.state.edits[key]
    if (!edit || edit.saving) return
    this.setEdit(key, {
      ...edit,
      removedAttachment: true,
      attachments: edit.attachments.filter((attachment) => attachment.id !== id)
    })
  }

  /** Ends the edit; the queued message stays as it was. */
  cancelEdit = (target = this.target) => {
    const key = attachmentTargetKey(target)
    if (this.state.edits[key] && !this.state.edits[key].saving) this.setEdit(key, undefined)
  }

  /** Saves the edit. A refusal because the message left the queue puts the edited text in the draft. */
  saveEdit = async () => {
    const context = this.context()
    if (archivedTarget(context)) return
    const key = attachmentTargetKey(context.target)
    const edit = this.state.edits[key]
    const work = this.source.workControl
    if (this.closed || !edit || edit.saving || (!edit.text.trim() && !edit.attachments.length && !edit.skills.length))
      return
    const saving = { ...edit, saving: true }
    this.setEdit(key, saving)
    this.patch(key, { error: undefined })
    let receipt: CommandReceipt
    try {
      const commandId = this.source.commandId()
      const built = work?.editCommand?.(
        edit.sessionId,
        edit.messageId,
        edit.text,
        edit.attachments.map((attachment) => attachment.id),
        commandId,
        edit.changedSkills ? edit.skills : undefined,
        edit.originalText
      ) ?? {
        refused: {
          commandId,
          sessionId: edit.sessionId,
          projectId: null,
          turnId: null,
          accepted: false,
          error: 'Queued messages cannot be edited here.'
        }
      }
      receipt = 'command' in built ? await this.source.submit(built.command) : built.refused
    } catch (error) {
      receipt = {
        commandId: '',
        sessionId: edit.sessionId,
        projectId: null,
        turnId: null,
        accepted: false,
        error: String(error)
      }
    }
    // A Session removed meanwhile keeps no edit.
    if (this.store.closed || this.state.edits[key] !== saving) return
    if (receipt.accepted) this.setEdit(key, undefined)
    // Reconciling skipped this edit while it saved; a message that left the queue meanwhile
    // (steered, started or removed) is gone whatever the refusal or transport error said.
    else if (receipt.error === noLongerQueued || this.leftQueue(saving)) this.recoverEdit(key)
    else {
      this.setEdit(key, { ...saving, saving: false })
      this.patch(key, { error: receipt.error ?? 'The queued message was not saved.' })
    }
  }

  /**
   * Ends the edits whose message left the queue, started or removed. `queue` lists a Session's
   * waiting message ids, or nothing when its queue is not known.
   */
  reconcileEdits(queue: (sessionId: string) => string[] | undefined) {
    for (const [key, edit] of Object.entries(this.state.edits)) {
      // A save in flight learns the outcome from its receipt.
      if (edit.saving) continue
      if (queue(edit.sessionId)?.includes(edit.messageId) === false) this.recoverEdit(key)
    }
  }

  /** The edited message is missing from its Session's known queue. */
  private leftQueue(edit: QueuedMessageEdit) {
    const work = this.source.workControl?.read().sessions[edit.sessionId]
    return !!work && !work.partialQueue && !work.queue.some((message) => message.id === edit.messageId)
  }

  /** The message is no longer queued: changed text joins the Session's draft instead of being lost. */
  private recoverEdit(key: string) {
    const edit = this.state.edits[key]
    if (!edit) return
    this.setEdit(key, undefined)
    const changed = edit.text !== edit.originalText || edit.removedAttachment || edit.changedSkills
    if (!changed) return
    const hasText = !!edit.text.trim()
    if (!hasText && !edit.skills.length) {
      this.patch(key, { error: `${noLongerQueued}. The edit was not saved.` })
      return
    }
    // The edited text and Skills join the draft, after what it already holds.
    const draft = this.state.drafts[key]
    const current = splitSessionReferences(draft?.text ?? '')
    const recovered = splitSessionReferences(edit.text)
    const text = withSessionReferences([current.text, recovered.text].filter(Boolean).join('\n\n'), [
      ...new Set([...current.ids, ...recovered.ids])
    ])
    const held = draft?.skills ?? []
    const skills = [...held, ...edit.skills.filter((skill) => !held.some((chosen) => sameSkill(chosen, skill)))]
    this.forgetAll(key)
    this.store.storage.write(key, text)
    this.store.storage.writeSkills(key, skills.length ? skills : undefined)
    this.update(
      {
        drafts: { ...this.state.drafts, [key]: { ...draft, text, skills: skills.length ? skills : undefined } }
      },
      key
    )
    this.patch(key, {
      error: `${noLongerQueued}. ${hasText ? 'The edited text is in the draft.' : 'The edited Skills are in the draft.'}`
    })
  }

  /** Enter keeps resolving the latest uncertain primary action after the live mode changes. */
  retryPrimaryMode(): PrimarySendMode | undefined {
    const target = this.target
    const attempts = this.store.unconfirmed.get(attachmentTargetKey(target))
    let mode: PrimarySendMode | undefined
    if (attempts)
      for (const pending of attempts.values()) {
        if (
          pending.mode !== 'steer' &&
          !pending.restoredRefused &&
          !pending.viaAlternate &&
          this.retriable(target, pending)
        )
          mode = pending.mode
      }
    return mode
  }

  steerRetry(turnId: string) {
    const pending = this.retryOf(this.target, 'steer', turnId)
    if (pending) return { viaAlternate: pending.viaAlternate }
  }

  /** File count for a receipt retry whose original files are no longer in the renderer. */
  restoredAttachmentCount(mode: ComposerSendMode): number {
    if (this.editing()) return 0
    const pending = this.retryOf(this.target, mode)
    return pending && this.store.restoredFiles.has(pending) ? pending.attachmentIds.length : 0
  }

  restoredAttachmentRefusal(target = this.target): string | undefined {
    if (this.editing(target)) return
    const attempts = this.store.unconfirmed.get(attachmentTargetKey(target))
    if (
      attempts &&
      [...attempts.values()].some((attempt) => attempt.restoredRefused && this.unchanged(target, attempt))
    )
      return restoredAttachmentRefusal
  }

  queueRetry() {
    const pending = this.retryOf(this.target, 'queue')
    if (!pending) return
    const { command, viaAlternate } = pending
    const target = command.kind === 'submitAttachedMessage' ? command.target : command
    return {
      viaAlternate,
      stoppingTurnId: target.kind === 'queue' || target.kind === 'queueMessage' ? target.stoppingTurnId : undefined
    }
  }

  send = async (
    mode: ComposerSendMode = 'send',
    expectedTurnId?: string,
    { viaAlternate, stopping }: { viaAlternate?: boolean; stopping?: boolean } = {}
  ) => {
    const context = this.context()
    const { target, turnId, block, archived, canSubmitDraft, beforeSend, draftRevision = null } = context
    const key = attachmentTargetKey(target)
    // One send at a time per target; other drafts and Sessions stay usable.
    if (this.closed || archived || block?.kind === 'archived' || this.status(target).sending || this.editing(target))
      return
    const fail = (error: string | undefined) => this.patch(key, { error })
    const targetTurnId = expectedTurnId ?? turnId
    // Capture the view that offered Queue, before preparing attachments or waiting for IPC.
    const stoppingTurnId = mode === 'queue' && stopping ? targetTurnId : undefined
    const unconfirmed = this.retryOf(target, mode, targetTurnId)
    if (unconfirmed) return this.resend(unconfirmed, context)
    if (this.source.draftScope) {
      const prior = [...(this.store.unconfirmed.get(key)?.values() ?? [])].find(
        (attempt) => attempt.attachmentIds.length && !attempt.restoredRefused
      )
      if (prior) return this.resend(prior, context)
    }
    const refusal = this.restoredAttachmentRefusal(target)
    if (refusal) {
      const previous = this.state.targets[key]?.error
      fail(previous?.startsWith(refusal) ? previous : refusal)
      return
    }
    if (
      this.restoredAttachmentCount('steer') ||
      this.restoredAttachmentCount('queue') ||
      this.restoredAttachmentCount('send')
    ) {
      fail('Retry the previous action with the original attachments, or edit the draft first.')
      return
    }
    // Another action gets a new id. Keep this draft's earlier retry information if the
    // new action is refused, so it still resolves to the original command when repeated.
    const selected = target.kind === 'session' ? target.id : undefined
    const work = this.source.workControl
    if (mode !== 'send' && (!selected || !work)) {
      fail('Work control is unavailable for this session.')
      return
    }
    if (mode === 'steer' && (!work?.steerCommand || !targetTurnId)) {
      fail('Steering is unavailable for this session.')
      return
    }
    // Queue and Steer reach a working or finishing Turn; a plain Send waits, and the composer shows why.
    const busyTurn = block?.kind === 'turn-working' || block?.kind === 'turn-finishing'
    if (block && !(busyTurn && mode !== 'send' && work)) return
    const capturedText = this.state.drafts[key]
    const text = outgoingText(capturedText)
    const native = this.native
    const attachments = native?.draft(target) ?? []
    const skills = capturedText?.skills ?? []
    if (!text.trim() && !attachments.length && !skills.length) return
    beforeSend(mode)
    this.patch(key, { sending: true, error: undefined })
    let pending: UnconfirmedSend | undefined
    try {
      if (!selected && context.prepareLaunch) {
        const prepared = await context.prepareLaunch(draftRevision)
        if (this.closed) return
        if (!prepared.proceed) {
          if (prepared.error !== undefined) fail(prepared.error)
          return
        }
        // Preparing the branch waited on the engine; the draft may target something else now.
        if (canSubmitDraft && !canSubmitDraft()) {
          fail('The draft changed before its branch was ready. Send again from the intended draft.')
          return
        }
      }
      let receipt: CommandReceipt
      const commandId = this.source.commandId()
      // Saved before dispatch: a reload while the receipt is outstanding keeps the command id.
      const dispatching = (command: Command, consumeIds?: string[]) => {
        const pending: UnconfirmedSend = {
          commandId,
          command,
          mode,
          viaAlternate: viaAlternate ? true : undefined,
          text,
          draftText: capturedText?.comments?.length ? capturedText.text : undefined,
          attachmentIds: attachments.map((item) => item.id),
          skillNames: skills.length ? skills.map((skill) => skill.name) : undefined,
          consumeIds,
          steerTurnId: mode === 'steer' ? targetTurnId : undefined
        }
        this.rememberUnconfirmed(key, pending, !!this.source.draftScope || !!capturedText?.comments?.length)
        return pending
      }
      // Capture the original destination before waiting for native preparation.
      if ((native && attachments.length) || (skills.length && mode !== 'steer')) {
        const control = selected ? work?.read().sessions[selected] : undefined
        const modelSelection = control?.next.selection
        let submission: AttachedMessageTarget =
          selected && mode === 'queue' && modelSelection
            ? { kind: 'queue', sessionId: selected, modelSelection, ...(stoppingTurnId && { stoppingTurnId }) }
            : selected
              ? { kind: 'session', sessionId: selected }
              : { kind: 'draft', expectedDraftRevision: draftRevision }
        if (mode === 'steer') {
          if (
            !selected ||
            !targetTurnId ||
            !control?.imageSteeringInstance ||
            !control.canSteer ||
            control.steerableTurnId !== targetTurnId
          ) {
            fail('Image steering is unavailable for this turn.')
            return
          }
          submission = {
            kind: 'steer',
            sessionId: selected,
            expectedTurnId: targetTurnId,
            expectedProviderInstance: control.imageSteeringInstance
          }
        }
        if (mode === 'queue' && submission.kind !== 'queue') {
          fail('The current model is unavailable for queued work.')
          return
        }
        const launch =
          submission.kind === 'draft' && attachments.length ? this.source.captureAttachedDraft?.() : undefined
        const prepared =
          native && attachments.length
            ? await native.prepareSend(
                target,
                attachments.map((item) => item.id)
              )
            : { ready: true as const, attachmentIds: [] as string[], clientIds: [] as string[] }
        if (this.store.closed) return
        if (!prepared.ready) {
          fail(prepared.reason)
          return
        }
        // A new draft has no saved Session identifier at the host. Refuse a
        // delayed Send if navigation or reconfiguration replaced that target.
        if (!selected && canSubmitDraft && !canSubmitDraft()) {
          fail('The draft changed before its attachments were ready. Send again from the intended draft.')
          return
        }
        const command = {
          kind: 'submitAttachedMessage',
          commandId,
          target: submission,
          text,
          attachmentIds: prepared.attachmentIds,
          ...(skills.length ? { skills } : {})
        } as const
        pending = dispatching(command, attachments.length ? prepared.clientIds : undefined)
        receipt = await (launch ? launch(command, canSubmitDraft ?? (() => true)) : this.source.submit(command))
      } else if (selected && mode !== 'send' && work) {
        // Built before dispatch, so a resend repeats this command even when steering or
        // the next model is unavailable by then. A local refusal dispatches nothing.
        const built =
          mode === 'steer'
            ? work.steerCommand!(selected, text, commandId, targetTurnId!, skills.length ? skills : undefined)
            : work.queueCommand(selected, text, commandId, stoppingTurnId)
        if ('command' in built) {
          pending = dispatching(built.command)
          receipt = await this.source.submit(built.command)
        } else receipt = built.refused
      } else {
        const message = selected
          ? ({ kind: 'sendMessage', commandId, sessionId: selected, text } as const)
          : ({ kind: 'startSession', commandId, text, expectedDraftRevision: draftRevision } as const)
        pending = dispatching(message)
        receipt = await this.source.submit(message)
      }
      // Once dispatch returned a receipt, a failed fork read or file restore must
      // leave the saved command available for an idempotent retry.
      const dispatched = pending
      pending = undefined
      await this.settle(receipt, context, capturedText, dispatched)
    } catch (error) {
      if (this.store.closed) return
      if (pending) {
        if (error instanceof UnconfirmedCommand) {
          pending.command = error.command
          if (this.store.unconfirmed.get(key)?.get(mode) === pending) this.rememberUnconfirmed(key, pending)
        } else this.forget(key, pending)
      }
      if (!(key in this.state.targets)) return
      fail(sendErrorText(error))
    } finally {
      // A Session removed meanwhile keeps no state.
      if (key in this.state.targets) this.patch(key, { sending: false })
    }
  }

  private rememberUnconfirmed(key: string, pending: UnconfirmedSend, requireStorage = false) {
    const attempts = new Map(this.store.unconfirmed.get(key))
    // Keep at most one attempt per mode in order of the user's actions.
    attempts.delete(pending.mode)
    attempts.set(pending.mode, pending)
    if (!this.store.storage.writePending(key, [...attempts.values()]) && requireStorage)
      throw new Error(pendingStorageError)
    this.store.unconfirmed.set(key, attempts)
  }

  private forget(key: string, pending: UnconfirmedSend) {
    const attempts = this.store.unconfirmed.get(key)
    if (attempts?.get(pending.mode) !== pending) return
    attempts.delete(pending.mode)
    if (attempts.size) this.store.storage.writePending(key, [...attempts.values()])
    else this.forgetAll(key)
  }

  private editedPayload(key: string) {
    if (!this.source.draftScope) return this.forgetAll(key)
    for (const pending of this.store.unconfirmed.get(key)?.values() ?? []) {
      if (pending.restoredRefused) this.forget(key, pending)
    }
  }

  private forgetAll(key: string) {
    if (this.store.unconfirmed.delete(key)) this.store.storage.writePending(key, undefined)
    if (this.state.targets[key]?.error?.startsWith(restoredAttachmentRefusal)) this.patch(key, { error: undefined })
  }

  private retryOf(target: AttachmentTarget, mode: ComposerSendMode, steerTurnId?: string) {
    const pending = this.store.unconfirmed.get(attachmentTargetKey(target))?.get(mode)
    if (!pending || pending.restoredRefused || !this.retriable(target, pending)) return undefined
    // A restored image retry only ever replays the saved command with its original Turn and id.
    if (pending.mode === 'steer' && pending.steerTurnId !== steerTurnId && !this.store.restoredFiles.has(pending))
      return undefined
    return pending
  }

  private samePayload(target: AttachmentTarget, unconfirmed: UnconfirmedSend) {
    const ids = this.source.attachments?.draft(target).map((item) => item.id) ?? []
    const skills = this.readSkills(target).map((skill) => skill.name)
    const sent = unconfirmed.skillNames ?? []
    return (
      skills.length === sent.length &&
      skills.every((name, index) => name === sent[index]) &&
      ((ids.length === 0 && this.store.restoredFiles.has(unconfirmed)) ||
        (ids.length === unconfirmed.attachmentIds.length &&
          ids.every((id, index) => id === unconfirmed.attachmentIds[index])))
    )
  }

  private unchanged(target: AttachmentTarget, unconfirmed: UnconfirmedSend) {
    const draft = this.state.drafts[attachmentTargetKey(target)]
    return this.samePayload(target, unconfirmed) && outgoingText(draft) === unconfirmed.text
  }

  private retriable(target: AttachmentTarget, unconfirmed: UnconfirmedSend) {
    if (!this.samePayload(target, unconfirmed)) return false
    const draft = this.state.drafts[attachmentTargetKey(target)]
    if (outgoingText(draft) === unconfirmed.text) return true
    const original = { ...draft, text: unconfirmed.draftText ?? unconfirmed.text }
    return outgoingText(original) === unconfirmed.text && typedAfter(draft, original) !== undefined
  }

  /** Resolve an unconfirmed send with its original command id, content and target. */
  private async resend(unconfirmed: UnconfirmedSend, context: ComposerContext) {
    const key = attachmentTargetKey(context.target)
    context.beforeSend(unconfirmed.mode)
    const current = this.state.drafts[key]
    // Remember what was sent so words typed after it stay in the draft once this resolves.
    // Older saved attempts have no raw sent text; an unchanged draft still leaves comments to clear.
    const capturedText =
      unconfirmed.draftText !== undefined
        ? { text: unconfirmed.draftText }
        : this.unchanged(context.target, unconfirmed)
          ? current
          : { text: unconfirmed.text }
    this.patch(key, { sending: true, error: undefined })
    try {
      const receipt = await this.source.submit(unconfirmed.command)
      if (this.store.closed || !(key in this.state.targets)) return
      if (this.source.draftScope && unconfirmed.attachmentIds.length && !this.retriable(context.target, unconfirmed)) {
        // This was a delivery check, not a new Send. A fresh file handle
        // can point at different bytes even when the file name is the same.
        this.forget(key, unconfirmed)
        this.patch(key, {
          error: receipt.accepted
            ? 'The previous message was already delivered. Review this draft before sending it separately.'
            : 'The previous message was not delivered. Review this draft and send it again.'
        })
        return
      }
      await this.settle(receipt, context, capturedText, unconfirmed)
    } catch (error) {
      if (this.store.closed) return
      if (
        error instanceof UnconfirmedCommand &&
        this.store.unconfirmed.get(key)?.get(unconfirmed.mode) === unconfirmed
      ) {
        unconfirmed.command = error.command
        this.rememberUnconfirmed(key, unconfirmed)
      }
      if (key in this.state.targets) this.patch(key, { error: sendErrorText(error) })
    } finally {
      // A Session removed meanwhile keeps no state.
      if (key in this.state.targets) this.patch(key, { sending: false })
    }
  }

  private async settle(
    receipt: CommandReceipt,
    { target, firstMessageAccepted, waitForFork }: ComposerContext,
    capturedText: ComposerDraft | undefined,
    pending: UnconfirmedSend | undefined
  ) {
    const key = attachmentTargetKey(target)
    if (this.store.closed || !(key in this.state.targets)) return
    // Keep the original command recoverable until the opening Turn has bound or failed.
    const failedItem = receipt.accepted && waitForFork && receipt.turnId ? await waitForFork(receipt.turnId) : undefined
    if (this.store.closed || !(key in this.state.targets)) return
    const consumeIds = pending?.consumeIds
    // Reload loses local file handles. Don't let Enter silently omit the files.
    if (
      (!receipt.accepted || failedItem) &&
      pending &&
      this.store.restoredFiles.has(pending) &&
      this.store.unconfirmed.get(key)?.get(pending.mode) === pending
    ) {
      pending.restoredRefused = true
      this.rememberUnconfirmed(key, pending)
      this.patch(key, { error: `${restoredAttachmentRefusal} ${receipt.error ?? 'Message was rejected.'}` })
      return
    }
    if (failedItem && consumeIds) {
      await this.native?.restoreForkFiles?.(target, consumeIds, failedItem)
      if (this.store.closed || !(key in this.state.targets)) return
    }
    if (pending) this.forget(key, pending)
    if (!receipt.accepted) {
      this.patch(key, { error: receipt.error ?? 'Message was rejected' })
      return
    }
    if (failedItem) return
    if (this.state.targets[key]?.error === attachmentWhileSending) this.patch(key, { error: undefined })
    if (consumeIds) this.native?.consume(target, consumeIds)
    const current = this.state.drafts
    const rest = typedAfter(current[key], capturedText)
    if (rest !== undefined) {
      this.forgetAll(key)
      // Words typed after a first message belong to the Session it started.
      const session = target.kind !== 'session' && receipt.sessionId
      const restKey = session ? attachmentTargetKey({ kind: 'session', id: session }) : key
      if (current[key]) {
        this.store.storage.write(key, '')
        this.store.storage.writeSkills(key, undefined)
        this.store.storage.writeComments(key, undefined)
        this.update({ drafts: { ...current, [key]: { text: '' } } }, key)
      }
      if (rest) {
        // That Session may already hold a draft; the words join it.
        const kept = this.state.drafts[restKey]
        const parts = [kept?.text ?? '', rest].map(splitSessionReferences)
        const text = withSessionReferences(
          parts
            .map((part) => part.text)
            .filter(Boolean)
            .join('\n\n'),
          [...new Set(parts.flatMap((part) => part.ids))]
        )
        this.forgetAll(restKey)
        this.store.storage.write(restKey, text)
        this.update({ drafts: { ...this.state.drafts, [restKey]: { ...kept, text } } }, restKey)
      }
    }
    if (!this.store.closed && target.kind !== 'session' && receipt.sessionId) firstMessageAccepted(receipt.sessionId)
  }

  close() {
    for (const release of [...this.dragOwners]) release()
    this.detached = true
    if (!this.ownsStore) return
    this.store.closed = true
    this.stopAttachments?.()
    this.store.listeners.clear()
    this.store.targetListeners.clear()
  }
}

const sameSkill = (a: SkillSelection, b: SkillSelection) =>
  a.name === b.name && a.providerInstance === b.providerInstance && a.workspace === b.workspace

const editAttachmentReason = 'Attachments cannot be added while editing a queued message.'

function sendErrorText(error: unknown) {
  if (error instanceof Error && error.message === pendingStorageError) return pendingStorageError
  return error instanceof UnconfirmedCommand
    ? `The message may not have been sent (${error.message}). Repeat the same action to retry it.`
    : String(error)
}
