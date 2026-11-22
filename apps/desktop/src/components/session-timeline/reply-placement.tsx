import {
  Component,
  createContext,
  useCallback,
  useContext,
  useLayoutEffect,
  useMemo,
  useRef,
  useSyncExternalStore
} from 'react'
import type { ReactNode } from 'react'
import { createPortal } from 'react-dom'
import { useHistoryLayout } from '@/components/session-view/history-layout'
import { HistoryEntry } from './history-content'
import { captureReplyParagraphLayout } from './reply-paragraph-layout'

type ReplyHost = {
  node: HTMLSpanElement
  slot?: HTMLSpanElement
  focused?: Element
  stopObservingLayout?: () => void
}
type PlacedReply = { host: ReplyHost; body: ReactNode }

/** A Turn owns the portal targets for its mounted Work replies. */
class ReplySlots {
  private replies = new Map<string, PlacedReply>()
  private listeners = new Set<() => void>()
  private prepared?: { host: ReplyHost; contain: NonNullable<ReturnType<typeof captureReplyParagraphLayout>> }

  read = () => this.replies
  subscribe = (listener: () => void) => {
    this.listeners.add(listener)
    return () => this.listeners.delete(listener)
  }

  show(id: string, host: ReplyHost, body: ReactNode) {
    const previous = this.replies.get(id)
    if (previous?.host === host && previous.body === body) return
    this.replies = new Map(this.replies).set(id, { host, body })
    for (const listener of this.listeners) listener()
  }

  captureAnswerLayout(id: string) {
    const host = this.replies.get(id)?.host
    const contain = host?.node.isConnected ? captureReplyParagraphLayout(host.node) : undefined
    if (host && contain) this.prepared = { host, contain }
  }

  clearAnswerLayout() {
    this.prepared = undefined
  }

  attach(id: string, host: ReplyHost, slot: HTMLSpanElement, answer = false) {
    host.slot = slot
    if (answer && this.prepared?.host === host) {
      host.stopObservingLayout = this.prepared.contain()
      this.clearAnswerLayout()
    }
    if (host.node.parentNode !== slot) slot.appendChild(host.node)
    const document = slot.ownerDocument
    const focused = host.focused
    host.focused = undefined
    if (document.activeElement === document.body && focused && host.node.contains(focused) && 'focus' in focused)
      (focused as HTMLElement).focus({ preventScroll: true })
    return () => {
      if (host.slot !== slot) return
      const focused = document.activeElement
      if (focused && host.node.contains(focused)) host.focused = focused
      host.slot = undefined
      // The Work ref detaches before the answer ref attaches in the same commit.
      queueMicrotask(() => {
        if (host.slot) return
        host.stopObservingLayout?.()
        host.node.remove()
        if (this.replies.get(id)?.host !== host) return
        this.replies = new Map(this.replies)
        this.replies.delete(id)
        for (const listener of this.listeners) listener()
      })
    }
  }
}

/** React's before-mutation phase still has the live reply attached and measured. */
class ReplyLayoutCommit extends Component<{ slots: ReplySlots; answerId?: string; children: ReactNode }> {
  getSnapshotBeforeUpdate(previous: Readonly<{ slots: ReplySlots; answerId?: string }>) {
    const { slots, answerId } = this.props
    if (answerId && (!previous.answerId || previous.answerId !== answerId || previous.slots !== slots))
      slots.captureAnswerLayout(answerId)
    return null
  }

  componentDidUpdate() {
    this.props.slots.clearAnswerLayout()
  }

  render() {
    return this.props.children
  }
}

const Placement = createContext<ReplySlots | undefined>(undefined)

export function ReplyPlacement({
  scope,
  turnId,
  live,
  answerId,
  answer,
  children
}: {
  scope: { epoch: string; sessionId: string }
  turnId: string
  live: boolean
  answerId?: string
  answer?: ReactNode
  children: ReactNode
}) {
  const { epoch, sessionId } = scope
  const slots = useMemo(() => new ReplySlots(), [epoch, sessionId, turnId])
  return (
    <Placement.Provider value={slots}>
      <ReplyLayoutCommit slots={slots} answerId={answerId}>
        {children}
        <PlacedReplies slots={slots} live={live} answerId={answerId} answer={answer} />
      </ReplyLayoutCommit>
    </Placement.Provider>
  )
}

function PlacedReplies({
  slots,
  live,
  answerId,
  answer
}: {
  slots: ReplySlots
  live: boolean
  answerId?: string
  answer?: ReactNode
}) {
  const replies = useSyncExternalStore(slots.subscribe, slots.read)
  return Array.from(replies, ([id, { host, body }]) =>
    id === answerId ? createPortal(answer, host.node, id) : live ? createPortal(body, host.node, id) : null
  )
}

export function WorkReplySlot({ id, children }: { id: string; children: ReactNode }) {
  const slots = useContext(Placement)
  const placement = useRef<{ slots: ReplySlots; host: ReplyHost }>(undefined)
  const attach = useCallback(
    (slot: HTMLSpanElement | null) => {
      if (!slot || !slots) return
      if (placement.current?.slots !== slots) {
        const node = slot.ownerDocument.createElement('span')
        node.className = 'contents'
        placement.current = { slots, host: { node } }
      }
      return slots.attach(id, placement.current.host, slot)
    },
    [id, slots]
  )
  useLayoutEffect(() => {
    if (slots && placement.current?.slots === slots) slots.show(id, placement.current.host, children)
  }, [slots, id, children])
  if (!slots) return <HistoryEntry id={id}>{children}</HistoryEntry>
  return <span ref={attach} data-history-entry={id} className="contents" />
}

export function AnswerReplySlot({ id, children }: { id: string; children: ReactNode }) {
  const slots = useContext(Placement)!
  const reply = useSyncExternalStore(slots.subscribe, slots.read).get(id)
  if (!reply) return children
  return <AttachedAnswer slots={slots} id={id} host={reply.host} />
}

function AttachedAnswer({ slots, id, host }: { slots: ReplySlots; id: string; host: ReplyHost }) {
  const attach = useCallback(
    (slot: HTMLSpanElement | null) => {
      if (slot) return slots.attach(id, host, slot, true)
    },
    [slots, id, host]
  )
  useHistoryLayout(host)
  return <span ref={attach} className="contents" />
}
