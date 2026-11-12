import type { ReactNode } from 'react'
import { defineFixture } from '@/fixtures/define-fixture'
import { StatusBarDemo } from './status-bar-demo'
import { idleUsage } from './status-bar-samples'

// Room above the bar so an open popover or menu fits inside the fixture.
function Frame({ children }: { children: ReactNode }) {
  return <div className="flex h-72 flex-col justify-end overflow-hidden rounded-md border">{children}</div>
}

export const working = defineFixture({ width: 800, render: () => <Frame><StatusBarDemo /></Frame> })

export const idle = defineFixture({ width: 800, render: () => <Frame><StatusBarDemo usage={idleUsage} workingCount={0} /></Frame> })

export const resourcesOpen = defineFixture({ width: 800, render: () => <Frame><StatusBarDemo usageOpen /></Frame> })

export const keepAwakeOpen = defineFixture({ width: 800, render: () => <Frame><StatusBarDemo initialMode="on" keepAwakeOpen /></Frame> })
