// Pending (GEN-44): the resource popover's states beyond the approved measured and idle ones, and
// Keep awake when the system refuses its assertion (docs/specs/resource-usage-and-keep-awake.md,
// "What is visible"). The owner chose variant A of both on 2026-12-08; the components draw it and
// the app's bar wires it, which waits for the owner's look. The resource popover's B and C still
// show here until its readout is wired; B is drawn by fixture support.
import type { ReactNode } from 'react'
import { defineFixture } from '@/fixtures/define-fixture'
import { StatusBarDemo } from './status-bar-demo'
import {
  firstSampleUsage,
  keepAwakeRefusal,
  partialUsage,
  readFailedUsage,
  sharedRuntimeUsage,
  windowExcludedUsage
} from './status-bar-samples'
import { ResourceVariantBDemo } from './status-bar-variants-demo'

// The sidebar's foot at the sidebar's width, with room above it for the open popover or menu.
function Frame({ children }: { children: ReactNode }) {
  return (
    <div className="flex h-96 overflow-hidden rounded-md border bg-sidebar text-sidebar-foreground">
      <div className="flex w-80 flex-col justify-end">{children}</div>
    </div>
  )
}

const resourceA = (resources: Parameters<typeof StatusBarDemo>[0]['resources']) =>
  defineFixture({
    width: 800,
    render: () => (
      <Frame>
        <StatusBarDemo planned resources={resources} resourcesOpen />
      </Frame>
    )
  })

const resourceB = (usage: Parameters<typeof ResourceVariantBDemo>[0]['usage']) =>
  defineFixture({
    width: 800,
    render: () => (
      <Frame>
        <ResourceVariantBDemo usage={usage} />
      </Frame>
    )
  })

// 9. Resource popover. Variant A: CPU waits as a dash, a shared runtime is one row naming its
// Sessions that opens nothing, partial and uncounted-window are quiet notes under the rows, a
// failed read replaces the rows. Variant B: states as lines under the header, no CPU column until
// measured, a shared runtime as a group whose Sessions each open. Variant C: A with B's shared
// runtime group; it differs from A only in that state. The agent that drew them recommends A,
// the design review C; the owner chooses.

export const resourcesFirstSampleA = resourceA(firstSampleUsage)
export const resourcesSharedRuntimeA = resourceA(sharedRuntimeUsage)
export const resourcesPartialA = resourceA(partialUsage)
export const resourcesReadFailedA = resourceA(readFailedUsage)
export const resourcesWindowExcludedA = resourceA(windowExcludedUsage)

/** Variant C: A with B's shared-runtime group, every Session named and openable, figures not split. */
export const resourcesSharedRuntimeC = defineFixture({
  width: 800,
  render: () => (
    <Frame>
      <StatusBarDemo planned resources={sharedRuntimeUsage} resourcesOpen sharedRuntime="group" />
    </Frame>
  )
})

export const resourcesFirstSampleB = resourceB(firstSampleUsage)
export const resourcesSharedRuntimeB = resourceB(sharedRuntimeUsage)
export const resourcesPartialB = resourceB(partialUsage)
export const resourcesReadFailedB = resourceB(readFailedUsage)
export const resourcesWindowExcludedB = resourceB(windowExcludedUsage)

// 10. Keep awake refused, variant A (the owner's choice, 2026-12-08): a small warning mark takes
// the dot's place, the tooltip and the menu header read "Agent · Failed", and the reason sits
// under the header.

/** The cup at rest (its tooltip and name read "Keep computer awake, Agent · Failed"). */
export const keepAwakeFailedA = defineFixture({
  width: 800,
  render: () => (
    <Frame>
      <StatusBarDemo planned keepAwakeFailure={keepAwakeRefusal} />
    </Frame>
  )
})

/** The menu open. */
export const keepAwakeFailedAOpen = defineFixture({
  width: 800,
  render: () => (
    <Frame>
      <StatusBarDemo planned keepAwakeFailure={keepAwakeRefusal} keepAwakeOpen />
    </Frame>
  )
})
