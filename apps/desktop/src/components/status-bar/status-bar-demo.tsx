// Fixture support: the status bar with its segments wired to local state.
import { useState } from 'react'
import { KeepAwakeMenu } from './keep-awake-menu'
import { ResourceUsageIndicator } from './resource-usage-indicator'
import { StatusBar } from './status-bar'
import { resourceUsage } from './status-bar-samples'
import type { KeepAwakeMode, ResourceUsageView } from './status-bar-view'
import { WorkingSessionsCount } from './working-sessions-count'

export type StatusBarDemoProps = {
  usage?: ResourceUsageView
  workingCount?: number
  initialMode?: KeepAwakeMode
  usageOpen?: boolean
  keepAwakeOpen?: boolean
  onOpenSettings?: () => void
}

export function StatusBarDemo({ usage = resourceUsage, workingCount = 2, initialMode = 'agent', usageOpen, keepAwakeOpen, onOpenSettings }: StatusBarDemoProps) {
  const [mode, setMode] = useState<KeepAwakeMode>(initialMode)
  // In Agent mode the computer stays awake only while a turn runs.
  const active = mode === 'on' || (mode === 'agent' && workingCount > 0)
  return (
    <StatusBar
      onOpenSettings={onOpenSettings ?? (() => undefined)}
      trailing={
        <>
          <WorkingSessionsCount count={workingCount} />
          <KeepAwakeMenu keepAwake={{ mode, active }} onModeChange={setMode} defaultOpen={keepAwakeOpen} />
        </>
      }
    >
      <ResourceUsageIndicator usage={usage} onOpenSession={() => undefined} defaultOpen={usageOpen} />
    </StatusBar>
  )
}
