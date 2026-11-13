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
  onRefresh
}: {
  view: ProviderSetupView
  workspace: string
  onWorkspaceChange: (value: string) => void
  onRefresh: () => void
}) {
  const [expanded, setExpanded] = useState(false)
  return (
    <div data-slot="provider-setup" className="flex flex-col gap-2">
      {view.checking ? <PlainNotice>Checking Codex…</PlainNotice> : null}
      {view.error ? (
        <TonedNotice
          notice={{ tone: 'error', title: 'Codex is unavailable', body: view.error }}
          actions={
            <Button variant="outline" size="sm" onClick={onRefresh}>
              Check Codex
            </Button>
          }
        />
      ) : null}
      <DisclosureRow expanded={expanded} onToggle={() => setExpanded(!expanded)} className="text-xs">
        Connection details
      </DisclosureRow>
      {expanded ? (
        <div className="flex flex-col gap-2 rounded-md border bg-card p-3 text-xs text-card-foreground">
          <label className="flex flex-col gap-1">
            Workspace
            <Input
              aria-label="Workspace path"
              value={workspace}
              onChange={(event) => onWorkspaceChange(event.target.value)}
              placeholder="Choose a folder"
            />
          </label>
          <Button variant="outline" size="sm" onClick={onRefresh} disabled={view.checking}>
            Check Codex
          </Button>
          <p className="break-all font-mono">
            {view.version} · {view.executable}
          </p>
          <p data-slot="resolved-workspace" className="break-all font-mono">
            Resolved workspace: {view.workspace}
          </p>
          <p className="text-muted-foreground">{view.mode}. Files changed on disk remain after Stop or Quit.</p>
        </div>
      ) : null}
    </div>
  )
}
