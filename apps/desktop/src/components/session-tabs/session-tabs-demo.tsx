// Fixture support: the tab strip on fixed Session data, following a local selection.
import { useState } from 'react'
import { sessions } from '@/components/session-list/session-list-samples'
import { draftTab } from './session-tabs'
import { SessionTabStrip, type SessionTabView } from './session-tab-strip'
import { useSessionTabs } from './use-session-tabs'

type SampleId = keyof typeof sessions

const view = (id: string): SessionTabView => {
  if (id === draftTab) return { id, title: 'New session', draft: true }
  const session = sessions[id as SampleId]
  return { id, title: session.title, provider: session.provider }
}

const noop = () => {}

export function SessionTabsDemo({
  open = ['idempotency', 'engineIpc', 'backpressure'],
  selected: initialSelected = 'idempotency',
  draft = false,
  openMenuId,
  fit,
  pill,
  crowd
}: {
  open?: (SampleId | typeof draftTab)[]
  selected?: SampleId
  /** Open on the New session draft instead. */
  draft?: boolean
  /** The tab whose "···" menu renders open. */
  openMenuId?: SampleId
  /** The floating layout's tab brainstorm (GEN-289, pending): how the strip fits its room. */
  fit?: 'fill' | 'hug'
  /** Pill tabs inside a floating capsule (GEN-289, pending). */
  pill?: boolean
  /** What gives when the tabs outgrow the room (GEN-289, pending). */
  crowd?: 'scroll' | 'shrink'
}) {
  const [selected, setSelected] = useState<string | undefined>(draft ? undefined : initialSelected)
  const tabs = useSessionTabs({
    selected,
    initialTabs: open,
    exists: (id) => id in sessions,
    onSelect: setSelected,
    onOpenDraft: () => setSelected(undefined)
  })
  return (
    <SessionTabStrip
      tabs={tabs.ids.map(view)}
      currentId={tabs.current}
      onSelect={tabs.select}
      onClose={tabs.close}
      onNewTab={tabs.openDraftTab}
      menu={(id) => {
        const session = sessions[id as SampleId]
        if (!session) return undefined
        return {
          view: { pinned: false, unread: session.unread },
          actions: { onRename: noop, onTogglePin: noop, onToggleUnread: noop, onFork: noop, onDelete: noop }
        }
      }}
      openMenuId={openMenuId}
      fit={fit}
      pill={pill}
      crowd={crowd}
    />
  )
}
