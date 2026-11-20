import type { ReactNode } from 'react'
import { defineFixture } from '@/fixtures/define-fixture'
import { StatusBarDemo } from './status-bar-demo'
import { idleUsage, nearLimitUsage } from './status-bar-samples'

// The sidebar's foot at the sidebar's width, with room above it so an open popover or menu fits.
function Frame({ children }: { children: ReactNode }) {
  return (
    <div className="flex h-96 overflow-hidden rounded-md border bg-sidebar text-sidebar-foreground">
      <div className="flex w-80 flex-col justify-end">{children}</div>
    </div>
  )
}

/** An agent is working, so Agent mode keeps the computer awake: the cup carries its dot. */
export const working = defineFixture({
  width: 800,
  render: () => (
    <Frame>
      <StatusBarDemo />
    </Frame>
  )
})

export const idle = defineFixture({
  width: 800,
  render: () => (
    <Frame>
      <StatusBarDemo resources={idleUsage} workingCount={0} />
    </Frame>
  )
})

/** Pending design: no engine reads provider limits yet, so the real app leaves the icon out. */
export const usageOpen = defineFixture({
  width: 800,
  render: () => (
    <Frame>
      <StatusBarDemo usageOpen />
    </Frame>
  )
})

export const nearLimit = defineFixture({
  width: 800,
  render: () => (
    <Frame>
      <StatusBarDemo usage={nearLimitUsage} usageOpen />
    </Frame>
  )
})

export const resourcesOpen = defineFixture({
  width: 800,
  render: () => (
    <Frame>
      <StatusBarDemo resourcesOpen />
    </Frame>
  )
})

export const keepAwakeOpen = defineFixture({
  width: 800,
  render: () => (
    <Frame>
      <StatusBarDemo initialMode="on" keepAwakeOpen />
    </Frame>
  )
})
