import type { SkillSelection } from '../generated/contracts'
import { reviewComment, type ReviewComment } from './review-comments.ts'

export type ComposerDraft = { text: string; skills?: SkillSelection[]; comments?: ReviewComment[] }
type Drafts = Record<string, ComposerDraft>
const sources: SkillSelection['source'][] = ['builtIn', 'project', 'user', 'plugin', 'system', 'provider']

/** A saved pill the engine can read back; anything else from storage is dropped. */
function storedSkill(value: unknown): value is SkillSelection {
  if (!value || typeof value !== 'object') return false
  const skill = value as Record<string, unknown>
  const text = (field: unknown) => typeof field === 'string' && field.length > 0
  return (
    text(skill.providerInstance) &&
    text(skill.workspace) &&
    text(skill.name) &&
    (skill.path === null || skill.path === undefined || text(skill.path)) &&
    sources.includes(skill.source as SkillSelection['source']) &&
    typeof skill.userInvocationOnly === 'boolean'
  )
}

/** Each edit persists just its target. Existing drafts move out of the old shared value on first edit. */
export class ComposerDraftStorage {
  private storage?: Storage
  private legacy: Record<string, string> = {}

  private readonly legacyKey: string
  private readonly prefix: string
  private readonly skillsPrefix: string
  private readonly commentsPrefix: string
  private readonly pendingPrefix: string

  constructor(scope?: string) {
    // Leave all local keys in place. Remote keys have a separate root so a
    // local restore cannot mistake a remote grant for one of its own targets.
    const root = scope ? 'bytebite.remote.' + JSON.stringify(scope) + ':' : 'sphyrna.'
    this.legacyKey = root + 'composerDrafts.v1'
    this.prefix = root + 'composerDraft.v2:'
    this.pendingPrefix = root + 'composerPending.v1:'
    this.commentsPrefix = root + 'composerReviewComments.v1:'
    this.skillsPrefix = root + 'composerSkills.v1:'
  }

  read(): Drafts {
    const drafts: Drafts = {}
    try {
      this.storage = typeof window === 'undefined' ? undefined : window.localStorage
      const storage = this.storage
      if (!storage) return drafts
      const raw = storage.getItem(this.legacyKey)
      if (raw) {
        let parsed: unknown
        try {
          parsed = JSON.parse(raw)
        } catch {
          // An unreadable older value must not hide separately saved drafts.
        }
        if (parsed && typeof parsed === 'object' && !Array.isArray(parsed)) {
          for (const [key, text] of Object.entries(parsed)) {
            if (typeof text === 'string' && text.length) {
              this.legacy[key] = text
              drafts[key] = { text }
            }
          }
        }
      }
      for (let index = 0; index < storage.length; index++) {
        const key = storage.key(index)
        if (!key?.startsWith(this.prefix)) continue
        const text = storage.getItem(key)
        if (text) drafts[key.slice(this.prefix.length)] = { text }
      }
      // A draft's Skill pills, beside its text (GEN-75).
      for (let index = 0; index < storage.length; index++) {
        const key = storage.key(index)
        if (!key?.startsWith(this.skillsPrefix)) continue
        let skills: unknown
        try {
          skills = JSON.parse(storage.getItem(key) ?? 'null')
        } catch {
          continue
        }
        if (!Array.isArray(skills)) continue
        const valid = skills.filter(storedSkill)
        if (!valid.length) continue
        const target = key.slice(this.skillsPrefix.length)
        drafts[target] = { text: drafts[target]?.text ?? '', skills: valid }
      }
      for (let index = 0; index < storage.length; index++) {
        const key = storage.key(index)
        if (!key?.startsWith(this.commentsPrefix)) continue
        const target = key.slice(this.commentsPrefix.length)
        try {
          const scope: unknown = JSON.parse(target)
          if (!Array.isArray(scope) || scope[0] !== 'session' || typeof scope[1] !== 'string' || !scope[1]) continue
          const values: unknown = JSON.parse(storage.getItem(key) ?? 'null')
          if (!Array.isArray(values)) continue
          const comments = values.map(reviewComment).filter((value) => value !== undefined)
          if (comments.length) drafts[target] = { ...(drafts[target] ?? { text: '' }), comments }
        } catch {
          // A damaged snapshot must not hide the draft or another Session's comments.
        }
      }
    } catch {
      // Keep the drafts already read if the webview denies further access.
    }
    return drafts
  }

  write(key: string, text: string) {
    const storage = this.storage
    if (!storage) return
    const item = this.prefix + key
    try {
      if (text) {
        try {
          storage.setItem(item, text)
        } catch (error) {
          if (!Object.hasOwn(this.legacy, key)) throw error
          // Near quota, the store may fit the edit in place but not both copies.
          this.saveLegacy(key, text)
          storage.removeItem(item)
          return
        }
      }
      if (Object.hasOwn(this.legacy, key)) this.saveLegacy(key, '')
      if (!text) storage.removeItem(item)
    } catch {
      // A quota failure must leave the in-memory draft usable.
    }
  }

  writeSkills(key: string, skills: SkillSelection[] | undefined) {
    try {
      if (!skills?.length) this.storage?.removeItem(this.skillsPrefix + key)
      else this.storage?.setItem(this.skillsPrefix + key, JSON.stringify(skills))
    } catch {
      // A quota failure keeps the in-memory pills.
    }
  }

  writeComments(key: string, comments: ReviewComment[] | undefined) {
    // Headless clients have no webview draft to restore.
    if (!this.storage) return typeof window === 'undefined'
    try {
      if (!comments?.length) this.storage.removeItem(this.commentsPrefix + key)
      else this.storage.setItem(this.commentsPrefix + key, JSON.stringify(comments))
      return true
    } catch {
      return false
    }
  }

  /** Unconfirmed sends by draft key, saved as written: their shape belongs to the composer flow. */
  readPending(): Record<string, unknown> {
    const pending: Record<string, unknown> = {}
    const storage = this.storage
    if (!storage) return pending
    try {
      for (let index = 0; index < storage.length; index++) {
        const key = storage.key(index)
        if (!key?.startsWith(this.pendingPrefix)) continue
        try {
          pending[key.slice(this.pendingPrefix.length)] = JSON.parse(storage.getItem(key) ?? 'null')
        } catch {
          // An unreadable entry only loses that retry identity.
        }
      }
    } catch {
      // Sending still works when the webview restricts storage.
    }
    return pending
  }

  writePending(key: string, value: unknown) {
    // Headless clients have no webview draft to restore.
    if (!this.storage) return typeof window === 'undefined'
    try {
      if (value === undefined) this.storage.removeItem(this.pendingPrefix + key)
      else this.storage.setItem(this.pendingPrefix + key, JSON.stringify(value))
      return true
    } catch {
      return false
    }
  }

  private saveLegacy(key: string, text: string) {
    const remaining = { ...this.legacy }
    if (text) remaining[key] = text
    else delete remaining[key]
    if (Object.keys(remaining).length) this.storage!.setItem(this.legacyKey, JSON.stringify(remaining))
    else this.storage!.removeItem(this.legacyKey)
    this.legacy = remaining
  }
}
