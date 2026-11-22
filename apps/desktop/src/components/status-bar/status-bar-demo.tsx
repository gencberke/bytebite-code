// Fixture support: the status bar with its readouts wired to local state.
import { useState } from 'react'
import { KeepAwakeMenu } from './keep-awake-menu'
import { ProviderUsageIndicator } from './provider-usage-indicator'
import { ResourceUsageIndicator } from './resource-usage-indicator'
import { StatusBar } from './status-bar'
import { providerUsage, resourceUsage } from './status-bar-samples'
import type { KeepAwakeMode, ResourceUsageView, UsageView } from './status-bar-view'

export type StatusBarDemoProps = {
  usage?: UsageView
  resources?: ResourceUsageView
  /** Sessions with a running Turn: Agent mode keeps the computer awake while there is one. */
  workingCount?: number
  initialMode?: KeepAwakeMode
  usageOpen?: boolean
  resourcesOpen?: boolean
  keepAwakeOpen?: boolean
}

export function StatusBarDemo({
  usage = providerUsage,
  resources = resourceUsage,
  workingCount = 2,
  initialMode = 'agent',
  usageOpen,
  resourcesOpen,
  keepAwakeOpen
}: StatusBarDemoProps) {
  const [mode, setMode] = useState<KeepAwakeMode>(initialMode)
  const active = mode === 'on' || (mode === 'agent' && workingCount > 0)
  return (
    <StatusBar onOpenSettings={() => undefined}>
      <ProviderUsageIndicator usage={usage} onRefresh={() => undefined} defaultOpen={usageOpen} />
      <ResourceUsageIndicator usage={resources} onOpenSession={() => undefined} defaultOpen={resourcesOpen} />
      <KeepAwakeMenu keepAwake={{ mode, active }} onModeChange={setMode} defaultOpen={keepAwakeOpen} />
    </StatusBar>
  )
}
