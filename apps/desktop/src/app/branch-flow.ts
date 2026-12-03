import type { BranchSource } from '../app-source/branch-source'
import type { BranchList, BranchSwitchOutcome, BranchTarget, WorkspaceCheckout } from '../generated/contracts'

/** New session's pending branch: switched to (or created) only when the first message is sent. */
export type BranchChoice = { branch: string; create: boolean }

export type BranchListState = { status: 'loading' } | { status: 'ready'; list: BranchList }

export type BranchFlowState = {
  /** The target whose picker is open (`branchTargetKey`). */
  open?: string
  list?: BranchListState
  /** A switch from the open picker is in flight. */
  switching: boolean
  /** Why the last switch from the open picker was refused or did not finish. */
  error?: string
  /** Other Sessions work in the folder; the user decides whether to switch under them. */
  confirmation?: { branch: string; workingSessions: string[] }
  draftChoice?: BranchChoice
}

/** What a first message waits for: `proceed` once the pending branch is checked out. */
export type LaunchPreparation = { proceed: true } | { proceed: false; error?: string }

export function branchTargetKey(target: BranchTarget) {
  return target.kind === 'session' ? `session:${target.sessionId}` : 'draft'
}

function errorText(error: unknown) {
  if (error instanceof Error) return error.message
  if (typeof error === 'string') return error
  if (typeof error === 'object' && error !== null && 'message' in error) return String(error.message)
  return String(error)
}

/**
 * The branch picker's list, switch and confirmation for the composer in view, and the New
 * session's pending choice. Picking in an open Session switches at once; in New session the
 * choice waits for `prepareLaunch` on the first send.
 */
export class BranchFlow {
  private state: BranchFlowState = { switching: false }
  private readonly listeners = new Set<() => void>()
  private readonly source: BranchSource | undefined
  private readonly switched: (target: BranchTarget, checkout: WorkspaceCheckout) => void
  private readGeneration = 0
  private answer?: (accepted: boolean) => void
  /** The target the pending confirmation asks about (`branchTargetKey`). */
  private answerTarget?: string
  /** Advances whenever the New session draft targets something else. */
  private draftGeneration = 0
  private closed = false

  constructor(source: BranchSource | undefined, switched: (target: BranchTarget, checkout: WorkspaceCheckout) => void) {
    this.source = source
    this.switched = switched
  }

  get available() {
    return this.source !== undefined
  }

  read = () => this.state
  subscribe = (listener: () => void) => {
    if (!this.closed) this.listeners.add(listener)
    return () => {
      this.listeners.delete(listener)
    }
  }

  private update(patch: Partial<BranchFlowState>) {
    if (this.closed) return
    this.state = { ...this.state, ...patch }
    for (const listener of this.listeners) listener()
  }

  /** Opening reads the list again; closing forgets it, any refusal and a read still in flight. */
  setOpen = (target: BranchTarget, open: boolean) => {
    const source = this.source
    if (!source || this.closed) return
    const key = branchTargetKey(target)
    if (!open) {
      if (this.state.open === key && !this.state.switching) {
        this.readGeneration++
        this.update({ open: undefined, list: undefined, error: undefined })
      }
      return
    }
    const generation = ++this.readGeneration
    this.update({ open: key, list: { status: 'loading' }, error: undefined })
    source.read(target).then(
      (list) => {
        if (generation === this.readGeneration) this.update({ list: { status: 'ready', list } })
      },
      (error: unknown) => {
        if (generation !== this.readGeneration) return
        const unavailable = errorText(error) || 'Branches could not be read.'
        this.update({ list: { status: 'ready', list: { workspace: '', current: null, branches: [], unavailable } } })
      }
    )
  }

  /**
   * The place that shows the picker closed (an open Session's details): the picker closes, and a
   * confirmation asked from it is dismissed unanswered, as Cancel does.
   */
  dismiss = (target: BranchTarget) => {
    this.setOpen(target, false)
    if (this.answerTarget === branchTargetKey(target)) this.confirm(false)
  }

  /** An open Session switches now; New session records the choice for its first message. */
  pick = async (target: BranchTarget, branch: string, create: boolean) => {
    if (!this.source || this.closed || this.state.switching) return
    const key = branchTargetKey(target)
    if (target.kind === 'draft') {
      const list = this.state.list?.status === 'ready' ? this.state.list.list : undefined
      const current = !create && list?.current === branch
      this.readGeneration++
      this.update({ draftChoice: current ? undefined : { branch, create }, open: undefined, list: undefined })
      return
    }
    this.update({ switching: true, error: undefined })
    let outcome: Awaited<ReturnType<BranchFlow['switchBranch']>>
    try {
      outcome = await this.switchBranch(target, branch, create, null)
    } catch (error) {
      outcome = { kind: 'refused', message: errorText(error) }
    }
    if (this.closed) return
    if (outcome?.kind === 'switched') {
      this.readGeneration++
      this.switched(target, outcome.checkout)
      this.update({ switching: false, open: undefined, list: undefined })
    } else if (outcome?.kind === 'refused' || outcome?.kind === 'interrupted') {
      // A confirmation closed the picker; the refusal reopens it to say why.
      this.update({ switching: false, open: key, error: outcome.message })
    } else this.update({ switching: false })
  }

  /**
   * Switches to the pending New session branch, if any, before the first message is sent.
   * `draftRevision` is the draft the message was sent from; the engine refuses another.
   */
  prepareLaunch = async (draftRevision: string | null): Promise<LaunchPreparation> => {
    const choice = this.state.draftChoice
    if (!choice || !this.source) return { proceed: true }
    const target: BranchTarget = { kind: 'draft' }
    const outcome = await this.switchBranch(target, choice.branch, choice.create, draftRevision)
    if (this.closed || !outcome) return { proceed: false }
    if (outcome.kind !== 'switched') return { proceed: false, error: outcome.message }
    this.switched(target, outcome.checkout)
    if (this.state.draftChoice === choice) this.update({ draftChoice: undefined })
    return { proceed: true }
  }

  /** Changing the New session's Project or folder forgets its pending branch. */
  clearDraftChoice = () => {
    if (this.state.draftChoice) this.update({ draftChoice: undefined })
  }

  /**
   * The New session draft now targets something else: a confirmation asked about the old
   * target is dismissed unanswered, so its warning can never authorize the new one.
   */
  draftTargetChanged = () => {
    this.draftGeneration++
    if (this.answerTarget === branchTargetKey({ kind: 'draft' })) this.confirm(false)
  }

  /** The user's answer to switching while other Sessions work in the folder. */
  confirm = (accepted: boolean) => {
    const answer = this.answer
    this.answer = undefined
    this.answerTarget = undefined
    if (this.state.confirmation) this.update({ confirmation: undefined })
    answer?.(accepted)
  }

  /**
   * Switches, asking first when other Sessions work there. Undefined: the user cancelled, or a
   * draft reply arrived after the draft moved on; such a reply, whatever it says, never advances
   * the old send.
   */
  private async switchBranch(
    target: BranchTarget,
    branch: string,
    create: boolean,
    expectedDraftRevision: string | null
  ): Promise<Exclude<BranchSwitchOutcome, { kind: 'needsConfirmation' }> | undefined> {
    const source = this.source!
    // A draft request belongs to the draft generation it was sent from.
    const generation = this.draftGeneration
    let confirmed = false
    for (;;) {
      const outcome = await source.switch({ target, branch, create, confirmed, expectedDraftRevision })
      if (this.closed) return undefined
      // A late answer about a draft that has moved on would send, refuse or ask over the new target.
      if (target.kind === 'draft' && generation !== this.draftGeneration) return undefined
      if (outcome.kind !== 'needsConfirmation') return outcome
      this.answer?.(false)
      const accepted = new Promise<boolean>((resolve) => {
        this.answer = resolve
      })
      this.answerTarget = branchTargetKey(target)
      this.update({
        confirmation: { branch, workingSessions: outcome.workingSessions },
        // The dialog takes focus from the picker.
        open: undefined
      })
      if (!(await accepted)) return undefined
      confirmed = true
    }
  }

  close() {
    this.answer?.(false)
    this.answer = undefined
    this.answerTarget = undefined
    this.closed = true
    this.listeners.clear()
  }
}
