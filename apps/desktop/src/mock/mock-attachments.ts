import type {
  AttachmentAdmission,
  AttachmentDestination,
  AttachmentInput,
  AttachmentOrigin,
  AttachmentProfile,
  AttachmentSendOutcome,
  AttachmentSendSnapshot,
  AttachmentSettlement,
  AttachmentSource,
  AttachmentState,
  AttachmentTarget,
  DraftAttachment,
  EditorPreference,
  EditorTarget,
  PreparedAttachment,
  SavedAttachment
} from '../app-source/attachment-source'
import { attachmentTargetKey } from '../app-source/attachment-source.ts'
import type { MockClock } from './mock-clock'

type Context = { clock: MockClock; id(): string; choices?: AttachmentInput[] }
type Capture = {
  targetKey: string
  target: AttachmentTarget
  attachments: { attachment: PreparedAttachment; generation: number }[]
  settlement?: AttachmentSettlement
}
type EditorProfile = 'ready' | 'unavailable'

const imageTypes = new Set([
  'image/png',
  'image/jpeg',
  'image/gif',
  'image/webp',
  'image/avif',
  'image/bmp',
  'image/svg+xml'
])
const fileTypes = new Set([
  'application/pdf',
  'application/vnd.openxmlformats-officedocument.wordprocessingml.document',
  'application/json',
  'application/javascript',
  'application/typescript',
  'application/xml',
  'application/yaml',
  'application/x-yaml',
  'application/x-sh'
])
const imageExtensions = new Set(['png', 'jpg', 'jpeg', 'gif', 'webp', 'avif', 'bmp', 'svg'])
const fileExtensions = new Set([
  'txt',
  'md',
  'markdown',
  'csv',
  'tsv',
  'log',
  'json',
  'jsonl',
  'xml',
  'yaml',
  'yml',
  'toml',
  'js',
  'jsx',
  'mjs',
  'cjs',
  'ts',
  'tsx',
  'mts',
  'cts',
  'html',
  'css',
  'scss',
  'sql',
  'sh',
  'py',
  'rs',
  'go',
  'java',
  'c',
  'h',
  'cc',
  'cpp',
  'hpp',
  'cs',
  'rb',
  'php',
  'swift',
  'kt',
  'pdf',
  'docx'
])

/** Metadata only: this is a mock target classification, not file validation. */
function classify(input: AttachmentInput): { kind: 'image' | 'file'; supported: boolean } {
  const type = input.type.toLowerCase().split(';', 1)[0]?.trim() ?? ''
  const name = input.name.toLowerCase()
  const extension = name.includes('.') ? name.slice(name.lastIndexOf('.') + 1) : ''
  const image = imageTypes.has(type) || imageExtensions.has(extension)
  return {
    kind: image || type.startsWith('image/') ? 'image' : 'file',
    supported: image || type.startsWith('text/') || fileTypes.has(type) || fileExtensions.has(extension)
  }
}

/** In-memory simulation only; never reads files, launches programs, or contacts a provider. */
export class MockAttachments implements AttachmentSource {
  readonly selectionNotice = 'Mock files. Choose a sample without opening your workspace.'
  private choices: AttachmentInput[]
  private state: AttachmentState = { drafts: {}, saved: [], editor: { preference: 'system' } }
  private listeners = new Set<() => void>()
  private inputs = new Map<string, AttachmentInput>()
  private profiles = new Map<string, AttachmentProfile>()
  private generations = new Map<string, number>()
  private captures = new Map<string, Capture>()
  private editorProfile: EditorProfile = 'ready'
  private editorGeneration = 0
  private live = true
  private context: Context

  constructor(context: Context) {
    this.context = context
    this.choices = structuredClone(context.choices ?? [])
  }

  get selectionChoices() {
    return structuredClone(this.choices)
  }
  read = () => this.state
  subscribe = (listener: () => void) => {
    this.listeners.add(listener)
    return () => {
      this.listeners.delete(listener)
    }
  }
  private publish() {
    for (const listener of this.listeners) listener()
  }
  draft = (target: AttachmentTarget) => this.state.drafts[attachmentTargetKey(target)] ?? []
  private replaceDraft(key: string, attachments: DraftAttachment[]) {
    this.state = { ...this.state, drafts: { ...this.state.drafts, [key]: attachments } }
  }
  private fence(id: string) {
    const generation = (this.generations.get(id) ?? 0) + 1
    this.generations.set(id, generation)
    return generation
  }
  private schedulePreparation(key: string, id: string, generation: number, profile: AttachmentProfile) {
    this.context.clock.schedule(500, () => {
      if (!this.live || this.generations.get(id) !== generation) return
      const input = this.inputs.get(id)
      const item = this.state.drafts[key]?.find((attachment) => attachment.id === id)
      if (!input || !item || item.status !== 'preparing') return
      const classification = classify(input)
      const error =
        !input.name || !Number.isFinite(input.size) || input.size < 0
          ? 'The attachment metadata is invalid.'
          : profile === 'unsupported' || !classification.supported
            ? 'This attachment type is unsupported in the mock.'
            : profile === 'unreadable'
              ? 'This attachment could not be read. Retry or remove it.'
              : profile === 'scanned-document'
                ? 'Scanned document text is unavailable; OCR is not simulated.'
                : undefined
      const prepared: DraftAttachment = error
        ? { ...item, status: 'error', error }
        : { ...item, status: 'ready', preview: input.sample ? structuredClone(input.sample) : undefined }
      this.replaceDraft(
        key,
        this.state.drafts[key]!.map((current) => (current.id === id ? prepared : current))
      )
      this.publish()
    })
  }
  intake = (target: AttachmentTarget, origin: AttachmentOrigin, inputs: AttachmentInput[]) => {
    if (!this.live || inputs.length === 0) return []
    const key = attachmentTargetKey(target)
    const additions: DraftAttachment[] = []
    for (const original of inputs) {
      const input = structuredClone(original)
      if (!input.sample && (origin === 'drop' || origin === 'paste')) {
        const type = input.type.toLowerCase().split(';', 1)[0]?.trim() ?? ''
        const matchingType = type === 'text/plain' ? 'text/markdown' : type
        const choice =
          this.choices.find((candidate) => candidate.type.toLowerCase() === matchingType && candidate.sample) ??
          (classify(input).kind === 'image'
            ? this.choices.find((candidate) => classify(candidate).kind === 'image' && candidate.sample)
            : undefined)
        if (choice?.sample) input.sample = structuredClone(choice.sample)
      }
      const id = this.context.id()
      const profile = input.profile ?? 'ready'
      this.inputs.set(id, input)
      this.profiles.set(id, profile)
      const generation = this.fence(id)
      additions.push({
        id,
        origin,
        name: input.name,
        type: input.type,
        size: input.size,
        kind: classify(input).kind,
        status: 'preparing'
      })
      this.schedulePreparation(key, id, generation, profile)
    }
    this.replaceDraft(key, [...(this.state.drafts[key] ?? []), ...additions])
    this.publish()
    return additions.map((attachment) => attachment.id)
  }
  remove = (target: AttachmentTarget, id: string) => {
    if (!this.live) return
    const key = attachmentTargetKey(target)
    const current = this.state.drafts[key]
    if (!current?.some((attachment) => attachment.id === id)) return
    this.fence(id)
    this.inputs.delete(id)
    this.profiles.delete(id)
    this.replaceDraft(
      key,
      current.filter((attachment) => attachment.id !== id)
    )
    this.publish()
  }
  /** Change the simulated outcome of the next attempt, without touching its current result. */
  setAttachmentProfile(target: AttachmentTarget, id: string, profile: AttachmentProfile) {
    if (this.live && this.draft(target).some((attachment) => attachment.id === id)) this.profiles.set(id, profile)
  }
  retry = (target: AttachmentTarget, id: string) => {
    if (!this.live) return
    const key = attachmentTargetKey(target)
    const current = this.state.drafts[key]
    if (!current?.some((attachment) => attachment.id === id)) return
    const generation = this.fence(id)
    this.replaceDraft(
      key,
      current.map((item) =>
        item.id === id ? { ...item, status: 'preparing', preview: undefined, error: undefined } : item
      )
    )
    this.schedulePreparation(key, id, generation, this.profiles.get(id) ?? 'ready')
    this.publish()
  }
  admit = (target: AttachmentTarget): AttachmentAdmission => {
    const attachments = this.draft(target)
    const blocked = attachments.filter((attachment) => attachment.status !== 'ready')
    if (!this.live || blocked.length) {
      return {
        ready: false,
        reason: !this.live
          ? 'Attachment source is closed.'
          : blocked.some((attachment) => attachment.status === 'error')
            ? 'Retry or remove attachments that could not be prepared.'
            : 'Wait for attachments to finish preparing.',
        blockingIds: blocked.map((attachment) => attachment.id)
      }
    }
    const id = this.context.id()
    const prepared = attachments.map((attachment) => ({ ...structuredClone(attachment), status: 'ready' as const }))
    this.captures.set(id, {
      targetKey: attachmentTargetKey(target),
      target: { ...target },
      attachments: prepared.map((attachment) => ({
        attachment,
        generation: this.generations.get(attachment.id) ?? 0
      }))
    })
    return { ready: true, snapshot: { id, target: { ...target }, attachments: structuredClone(prepared) } }
  }
  /** Inspect an unsettled capture before admitting the corresponding mock message. */
  pendingSnapshot(snapshotId: string): AttachmentSendSnapshot | undefined {
    const capture = this.captures.get(snapshotId)
    if (!this.live || !capture || capture.settlement) return undefined
    return {
      id: snapshotId,
      target: { ...capture.target },
      attachments: capture.attachments.map(({ attachment }) => structuredClone(attachment))
    }
  }
  settleSend = (snapshotId: string, outcome: AttachmentSendOutcome): AttachmentSettlement | undefined => {
    const capture = this.captures.get(snapshotId)
    if (!this.live || !capture) return undefined
    if (capture.settlement) return structuredClone(capture.settlement)
    if (outcome.accepted && (!outcome.sessionId || !outcome.turnId || !outcome.messageId)) return undefined
    const saved: SavedAttachment[] = outcome.accepted
      ? capture.attachments.map(({ attachment }) => ({
          ...structuredClone(attachment),
          id: this.context.id(),
          draftAttachmentId: attachment.id,
          sessionId: outcome.sessionId,
          turnId: outcome.turnId,
          messageId: outcome.messageId
        }))
      : []
    capture.settlement = { accepted: outcome.accepted, saved }
    if (outcome.accepted) {
      const sent = new Map(capture.attachments.map(({ attachment, generation }) => [attachment.id, generation]))
      const current = this.state.drafts[capture.targetKey] ?? []
      const remaining = current.filter((attachment) => {
        if (sent.get(attachment.id) !== this.generations.get(attachment.id)) return true
        this.fence(attachment.id)
        this.inputs.delete(attachment.id)
        this.profiles.delete(attachment.id)
        return false
      })
      this.state = {
        ...this.state,
        drafts: { ...this.state.drafts, [capture.targetKey]: remaining },
        saved: [...this.state.saved, ...saved]
      }
      this.publish()
    }
    return structuredClone(capture.settlement)
  }
  savedForMessage = (destination: AttachmentDestination) =>
    structuredClone(
      this.state.saved.filter(
        (attachment) =>
          attachment.sessionId === destination.sessionId &&
          attachment.turnId === destination.turnId &&
          attachment.messageId === destination.messageId
      )
    )
  /** Drop only a deleted Session's drafts, captures, and saved message attachments. */
  removeSession(sessionId: string) {
    if (!this.live) return
    const key = attachmentTargetKey({ kind: 'session', id: sessionId })
    const draft = this.state.drafts[key] ?? []
    for (const item of draft) {
      this.fence(item.id)
      this.inputs.delete(item.id)
      this.profiles.delete(item.id)
    }
    for (const [id, capture] of this.captures)
      if (capture.targetKey === key || capture.settlement?.saved.some((item) => item.sessionId === sessionId))
        this.captures.delete(id)
    const saved = this.state.saved.filter((item) => item.sessionId !== sessionId)
    if (!(key in this.state.drafts) && saved.length === this.state.saved.length) return
    const drafts = { ...this.state.drafts }
    delete drafts[key]
    this.state = { ...this.state, drafts, saved }
    this.publish()
  }
  pruneTurns(sessionId: string, removed: Set<string>) {
    if (!this.live) return
    for (const [id, capture] of this.captures)
      if (capture.settlement?.saved.some((item) => item.sessionId === sessionId && removed.has(item.turnId)))
        this.captures.delete(id)
    const saved = this.state.saved.filter((item) => item.sessionId !== sessionId || !removed.has(item.turnId))
    if (saved.length === this.state.saved.length) return
    this.state = { ...this.state, saved }
    this.publish()
  }
  setEditorPreference = (preference: EditorPreference) => {
    if (!this.live || !(['system', 'vscode', 'cursor'] as const).includes(preference)) return
    if (this.state.editor.preference === preference) return
    this.state = { ...this.state, editor: { ...this.state.editor, preference } }
    this.publish()
  }
  /** Change the simulated result of the next editor attempt. */
  setEditorProfile(profile: EditorProfile) {
    if (this.live) this.editorProfile = profile
  }
  editorProfileFor() {
    return this.editorProfile
  }
  reportEditorError = (target: EditorTarget, reason: string) => {
    if (!this.live) return
    this.editorGeneration++
    this.state = {
      ...this.state,
      editor: {
        ...this.state.editor,
        attempt: {
          id: this.context.id(),
          editor: this.state.editor.preference,
          target: structuredClone(target),
          status: 'error',
          error: reason
        }
      }
    }
    this.publish()
  }
  openEditor = (target: EditorTarget) => {
    if (!this.live) return
    const generation = ++this.editorGeneration
    const profile = this.editorProfile
    const attempt = {
      id: this.context.id(),
      editor: this.state.editor.preference,
      target: structuredClone(target),
      status: 'pending' as const
    }
    this.state = { ...this.state, editor: { ...this.state.editor, attempt } }
    this.context.clock.schedule(500, () => {
      if (!this.live || generation !== this.editorGeneration) return
      const validPosition = (position: number | undefined) =>
        position === undefined || (Number.isInteger(position) && position > 0)
      const error =
        typeof attempt.target.path !== 'string' ||
        !attempt.target.path.trim() ||
        !validPosition(attempt.target.line) ||
        !validPosition(attempt.target.column)
          ? 'The file target is invalid.'
          : profile === 'unavailable'
            ? 'The selected editor is unavailable in the mock. Retry or choose another editor.'
            : undefined
      this.state = {
        ...this.state,
        editor: {
          ...this.state.editor,
          attempt: error ? { ...attempt, status: 'error', error } : { ...attempt, status: 'success' }
        }
      }
      this.publish()
    })
    this.publish()
  }
  retryEditor = () => {
    const attempt = this.state.editor.attempt
    if (this.live && attempt) this.openEditor(attempt.target)
  }
  close() {
    this.live = false
    this.editorGeneration++
    this.listeners.clear()
  }
}
