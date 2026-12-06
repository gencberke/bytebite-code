import { useState, type ReactNode } from 'react'
import { SessionInspector } from '@/components/session-inspector/session-inspector'
import { inspector } from '@/components/session-inspector/session-inspector-samples'
import { SessionActions } from '@/components/session-view/session-actions'
import { defineFixture } from '@/fixtures/define-fixture'
import { WindowBarEnd } from '@/fixtures/window-bar-frame'
import { BranchPicker } from './branch-picker'
import { branches, mainCheckout, refusedMessage, workingSessions } from './branch-picker-samples'
import { branchSwitchBlockedReason, type BranchListView } from './branch-picker-view'

// The checkout label opens the branch picker (GEN-263). As in the app, an open Session's label sits
// in the Session details, on its folder's row (GEN-290).
const ignore = () => undefined

/** The Session details open from the window bar, with the picker as the folder row's branch. */
function Details({ children }: { children: ReactNode }) {
  return (
    <WindowBarEnd>
      <SessionInspector
        view={{ ...inspector, workspace: { ...inspector.workspace, git: { branch: mainCheckout.label } } }}
        onOpenChanges={ignore}
        onShowTask={ignore}
        onStopTask={ignore}
        branchControl={children}
        defaultOpen
      />
      <SessionActions sidePanelOpen={false} onSidePanelOpenChange={ignore} onFork={ignore} />
    </WindowBarEnd>
  )
}
const ready: BranchListView = { status: 'ready', branches }

function Frame({
  open = false,
  list = ready,
  defaultQuery,
  disabledReason,
  error,
  confirmation
}: {
  open?: boolean
  list?: BranchListView
  defaultQuery?: string
  disabledReason?: string
  error?: string
  confirmation?: typeof workingSessions
}) {
  return (
    <Details>
      <BranchPicker
        checkout={mainCheckout}
        list={open ? list : undefined}
        open={open}
        onOpenChange={() => {}}
        onPick={() => {}}
        disabledReason={disabledReason}
        error={error}
        confirmation={confirmation}
        onConfirm={() => {}}
        defaultQuery={defaultQuery}
        pinned
      />
    </Details>
  )
}

export const closed = defineFixture({ render: () => <Frame /> })
export const openList = defineFixture({ render: () => <Frame open /> })
export const filteringWithCreate = defineFixture({ render: () => <Frame open defaultQuery="feature/branch-p" /> })
export const worktreeLocked = defineFixture({ render: () => <Frame open defaultQuery="release" /> })
export const loading = defineFixture({ render: () => <Frame open list={{ status: 'loading' }} /> })
export const empty = defineFixture({ render: () => <Frame open list={{ status: 'ready', branches: [] }} /> })
export const unavailable = defineFixture({
  render: () => <Frame open list={{ status: 'unavailable', reason: 'Git could not read this folder.' }} />
})
export const disabledWorking = defineFixture({ render: () => <Frame disabledReason={branchSwitchBlockedReason} /> })
export const refused = defineFixture({ render: () => <Frame open error={refusedMessage} /> })
export const confirmation = defineFixture({ render: () => <Frame confirmation={workingSessions} /> })

/** A working picker: opens, filters, picks and closes like the app, with no host behind it. */
function InteractiveFrame() {
  const [open, setOpen] = useState(false)
  const [checkout, setCheckout] = useState(mainCheckout)
  return (
    <Details>
      <BranchPicker
        checkout={checkout}
        list={open ? ready : undefined}
        open={open}
        onOpenChange={setOpen}
        onPick={(branch) => {
          setCheckout({ ...checkout, label: branch })
          setOpen(false)
        }}
        onConfirm={() => {}}
      />
    </Details>
  )
}

export const interactive = defineFixture({ render: () => <InteractiveFrame /> })
