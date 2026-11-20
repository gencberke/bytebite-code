import type { ReactNode } from 'react'
import { defineFixture } from '@/fixtures/define-fixture'
import { ChangesDemo } from './changes-demo'

/** The right panel at its default width. */
function PanelFrame({ children }: { children: ReactNode }) {
  return <div className="flex h-160 w-120 flex-col rounded-xl border bg-panel text-foreground">{children}</div>
}

export const allChanges = defineFixture({
  render: () => (
    <PanelFrame>
      <ChangesDemo />
    </PanelFrame>
  )
})

export const oneTurnWithRevert = defineFixture({
  render: () => (
    <PanelFrame>
      <ChangesDemo scopeId="turn-2" />
    </PanelFrame>
  )
})

export const noChanges = defineFixture({
  render: () => (
    <PanelFrame>
      <ChangesDemo state={{ kind: 'ready', files: [] }} scopeId="turn-1" />
    </PanelFrame>
  )
})

export const loading = defineFixture({
  render: () => (
    <PanelFrame>
      <ChangesDemo state={{ kind: 'loading' }} />
    </PanelFrame>
  )
})

export const loadError = defineFixture({
  render: () => (
    <PanelFrame>
      <ChangesDemo state={{ kind: 'error', message: "The checkpoint for turn 2 couldn't be read." }} />
    </PanelFrame>
  )
})

export const withoutGit = defineFixture({
  render: () => (
    <PanelFrame>
      <ChangesDemo state={{ kind: 'no-git' }} />
    </PanelFrame>
  )
})
