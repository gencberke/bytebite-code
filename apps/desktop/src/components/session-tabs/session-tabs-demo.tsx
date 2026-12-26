// Fixture support: the tab strip on fixed Session data, following a local selection.
import { useState } from 'react'
import type { SessionComputer } from '@/components/remote/session-computer'
import { sessions } from '@/components/session-list/session-list-samples'
import { settingsTabTitle } from './session-tab-wording'
import { draftTab, settingsTab } from './session-tabs'
import { SessionTabStrip, type SessionTabView } from './session-tab-strip'
import { useSessionTabs } from './use-session-tabs'

type SampleId = keyof typeof sessions

const view = (id: string, computer?: SessionComputer): SessionTabView => {
  if (id === draftTab) return { id, title: 'New session', draft: true }
  const session = sessions[id as SampleId]
  const { title, provider, state, unread, timeLabel } = session
  return { id, title, provider, computer, activity: { state, unread, timeLabel } }
}

const noop = () => {}

export function SessionTabsDemo({
  open = ['idempotency', 'engineIpc', 'backpressure'],
  selected: initialSelected = 'idempotency',
  draft = false,
  settings,
  openMenuId,
  computer
}: {
  open?: (SampleId | typeof draftTab)[]
  selected?: SampleId
  /** Open on the New session draft instead. */
  draft?: boolean
  /** Settings, current in its own tab after the Sessions. */
  settings?: boolean
  /** The tab whose "···" menu renders open. */
  openMenuId?: SampleId
  /** The other computer the Sessions run on. */
  computer?: SessionComputer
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
      tabs={[
        ...tabs.ids.map((id) => view(id, computer)),
        ...(settings ? [{ id: settingsTab, title: settingsTabTitle, settings }] : [])
      ]}
      currentId={settings ? settingsTab : tabs.current}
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
    />
  )
}
