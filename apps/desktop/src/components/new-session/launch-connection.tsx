import { useState } from 'react'
import { DisclosureRow } from '@/components/session-timeline/disclosure-row'
import { PlainNotice, TonedNotice } from '@/components/session-timeline/notice-row'
import { Button } from '@/components/ui/button'
import { Input } from '@/components/ui/input'
import type { ProviderSetupView } from './provider-setup-view'

/** Secondary diagnostics retain the existing manual workspace/check path without dominating launch. */
export function LaunchConnection({
  view,
  workspace,
  onWorkspaceChange,
  onRefresh,
  defaultExpanded = false,
  managed = false,
  workspaceReadOnly = false
}: {
  view: ProviderSetupView
  workspace: string
  onWorkspaceChange: (value: string) => void
  onRefresh: () => void
  defaultExpanded?: boolean
  managed?: boolean
  workspaceReadOnly?: boolean
}) {
  const [expanded, setExpanded] = useState(defaultExpanded)
  return (
    <div data-slot="provider-setup" className="flex flex-col gap-2">
      {view.checking ? <PlainNotice>Checking {view.provider}…</PlainNotice> : null}
      {view.error ? (
        <TonedNotice
          notice={{ tone: 'error', title: `${view.provider} is unavailable`, body: view.error }}
          actions={
            <Button variant="outline" size="sm" onClick={onRefresh}>
              Check {view.provider}
            </Button>
          }
        />
      ) : null}
      <DisclosureRow expanded={expanded} onToggle={() => setExpanded(!expanded)} className="text-xs">
        Connection details
      </DisclosureRow>
      {expanded ? (
        <div className="surface-inset flex flex-col gap-2 p-3 text-xs">
          {managed ? (
            <div className="flex flex-col gap-1">
              <p data-slot="managed-workspace" className="text-foreground">
                Without a project
              </p>
              <p className="text-muted-foreground">A separate workspace is created for each new session.</p>
            </div>
          ) : (
            <label className="flex flex-col gap-1">
              Workspace
              <Input
                aria-label="Workspace path"
                readOnly={workspaceReadOnly}
                value={workspace}
                onChange={(event) => onWorkspaceChange(event.target.value)}
                placeholder="Choose a folder"
              />
            </label>
          )}
          <Button variant="outline" size="sm" onClick={onRefresh} disabled={view.checking}>
            Check {view.provider}
          </Button>
          {view.version || view.executable ? (
            <p className="break-all font-mono">{[view.version, view.executable].filter(Boolean).join(' · ')}</p>
          ) : null}
          {view.workspace ? (
            <p data-slot="resolved-workspace" className="break-all font-mono">
              Resolved workspace: {view.workspace}
            </p>
          ) : null}
          <p className="text-muted-foreground">{view.mode}. Files changed on disk remain after Stop or Quit.</p>
        </div>
      ) : null}
    </div>
  )
}
