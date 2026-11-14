import type { EngineEvent, Item, SessionDetail } from '@/generated/contracts'

/** The selected detail owns indexed Items. Content changes notify only their row. */
export class SessionDetailState {
  private detail?: SessionDetail
  private itemPositions = new Map<string, number>()
  private turnPositions = new Map<string, number>()
  private requestPositions = new Map<string, number>()
  private listeners = new Map<string, Set<() => void>>()

  reset(detail?: SessionDetail) {
    this.detail = detail
    this.itemPositions = new Map(detail?.session.items.map((item, index) => [item.id, index]))
    this.turnPositions = new Map(detail?.session.turns.map((turn, index) => [turn.id, index]))
    this.requestPositions = new Map(detail?.session.requests.map((request, index) => [request.id, index]))
    for (const listeners of this.listeners.values()) for (const listener of listeners) listener()
  }
  read() {
    return this.detail
  }
  item(id: string) {
    const position = this.itemPositions.get(id)
    return position === undefined ? undefined : this.detail?.session.items[position]
  }
  subscribe(id: string, listener: () => void) {
    let listeners = this.listeners.get(id)
    if (!listeners) {
      listeners = new Set()
      this.listeners.set(id, listeners)
    }
    listeners.add(listener)
    return () => {
      listeners.delete(listener)
      if (!listeners.size) this.listeners.delete(id)
    }
  }
  private replace<T extends { id: string }>(rows: T[], positions: Map<string, number>, value: T) {
    const index = positions.get(value.id)
    if (index !== undefined) {
      rows[index] = value
      return false
    }
    positions.set(value.id, rows.length)
    rows.push(value)
    return true
  }
  private changeItem(item: Item) {
    const added = this.replace(this.detail!.session.items, this.itemPositions, item)
    for (const listener of this.listeners.get(item.id) ?? []) listener()
    return added
  }
  /** True only when the surrounding timeline structure/state needs a render. */
  apply(event: EngineEvent) {
    if (!this.detail || event.sequence <= this.detail.sequence) return false
    const update = event.update
    if (update.kind === 'sessionChanged' && update.session.id === this.detail.session.id) {
      this.detail = {
        ...this.detail,
        sequence: event.sequence,
        session: {
          ...this.detail.session,
          title: update.session.title,
          workspace: update.session.workspace,
          projectId: update.session.projectId,
          pinned: update.session.pinned,
          unread: update.session.unread,
          providerConversationReference: update.session.providerConversationReference,
          lastActivityAtMs: update.session.lastActivityAtMs
        }
      }
      return true
    }
    if (!('sessionId' in update) || update.sessionId !== this.detail.session.id) return false
    this.detail = { ...this.detail, sequence: event.sequence, session: { ...this.detail.session } }
    const session = this.detail.session
    switch (update.kind) {
      case 'turnChanged':
        this.replace(session.turns, this.turnPositions, update.turn)
        return true
      case 'requestChanged':
        this.replace(session.requests, this.requestPositions, update.request)
        return true
      case 'itemChanged':
        return this.changeItem(update.item)
      case 'contentAppended': {
        const item = this.item(update.itemId)
        if (!item) throw new Error('Content arrived before its Item')
        const output = item.work ? item.work.output + update.fragment : ''
        const trimmedOutput = update.trimStartBytes
          ? new TextDecoder().decode(new TextEncoder().encode(output).subarray(update.trimStartBytes))
          : output
        this.changeItem(
          update.field === 'text'
            ? { ...item, text: item.text + update.fragment }
            : {
                ...item,
                work: item.work
                  ? {
                      ...item.work,
                      output: trimmedOutput,
                      outputDroppedBytes: Math.min(
                        4294967295,
                        (item.work.outputDroppedBytes ?? 0) + (update.trimStartBytes ?? 0)
                      )
                    }
                  : null
              }
        )
        return false
      }
    }
    return false
  }
}
