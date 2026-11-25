import { useState } from 'react'
import { ComposerDemo } from './composer-demo'
import { ChatFrame } from '@/fixtures/chat-frame'
import { defineFixture } from '@/fixtures/define-fixture'
import { BranchPicker } from './branch-picker'
import { branches, mainCheckout, refusedMessage, workingSessions } from './branch-picker-samples'
import { branchSwitchBlockedReason, type BranchListView } from './branch-picker-view'
import { ComposerLocation } from './composer-location'

// Pending owner review (GEN-263): the checkout label opens the branch picker.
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
    <ChatFrame>
      {open ? <div className="h-80" /> : null}
      <ComposerDemo
        locationControls={
          <ComposerLocation
            workspace="/Users/me/code/sphyrna"
            projectName="sphyrna"
            checkoutControl={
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
            }
          />
        }
      />
    </ChatFrame>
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
    <ChatFrame>
      <div className="h-80" />
      <ComposerDemo
        locationControls={
          <ComposerLocation
            workspace="/Users/me/code/sphyrna"
            projectName="sphyrna"
            checkoutControl={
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
            }
          />
        }
      />
    </ChatFrame>
  )
}

export const interactive = defineFixture({ render: () => <InteractiveFrame /> })
