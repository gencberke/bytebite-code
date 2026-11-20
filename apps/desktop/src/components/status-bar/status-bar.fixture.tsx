import type { ReactNode } from 'react'
import { defineFixture } from '@/fixtures/define-fixture'
import { StatusBarDemo } from './status-bar-demo'
import { idleUsage } from './status-bar-samples'

// The sidebar's foot at the sidebar's width, with room above it so an open popover or menu fits.
function Frame({ children }: { children: ReactNode }) {
  return (
    <div className="flex h-72 overflow-hidden rounded-md border bg-sidebar text-sidebar-foreground">
      <div className="flex w-80 flex-col justify-end">{children}</div>
    </div>
  )
}

export const working = defineFixture({ width: 800, render: () => <Frame><StatusBarDemo /></Frame> })

export const idle = defineFixture({ width: 800, render: () => <Frame><StatusBarDemo usage={idleUsage} workingCount={0} /></Frame> })

export const resourcesOpen = defineFixture({ width: 800, render: () => <Frame><StatusBarDemo usageOpen /></Frame> })

export const keepAwakeOpen = defineFixture({ width: 800, render: () => <Frame><StatusBarDemo initialMode="on" keepAwakeOpen /></Frame> })
