import { FolderOpen } from 'lucide-react'
import { Button } from '@/components/ui/button'
import { Input } from '@/components/ui/input'
import { DropdownMenu, DropdownMenuContent, DropdownMenuItem, DropdownMenuTrigger } from '@/components/ui/dropdown-menu'
import type { ProviderSetupView } from './provider-setup-view'

export function ProviderSetup({
  view,
  workspace,
  onWorkspaceChange,
  onBrowse,
  onRefresh,
  onModelChange,
  onEffortChange
}: {
  view: ProviderSetupView
  workspace: string
  onWorkspaceChange: (value: string) => void
  onBrowse: () => void
  onRefresh: () => void
  onModelChange: (value: string) => void
  onEffortChange: (value: string) => void
}) {
  return (
    <section
      data-slot="provider-setup"
      className="flex flex-col gap-3 rounded-xl border bg-card p-4 text-sm text-card-foreground"
    >
      <div className="flex flex-col gap-1">
        <h1 className="font-medium">New {view.provider} session</h1>
        <p className="text-xs text-muted-foreground">{view.mode}. Files changed on disk remain after Stop or Quit.</p>
      </div>
      <label className="flex flex-col gap-1 text-xs">
        Workspace
        <Input
          aria-label="Workspace path"
          value={workspace}
          onChange={(event) => onWorkspaceChange(event.target.value)}
          placeholder="Choose a folder"
        />
      </label>
      <div className="flex flex-wrap items-center gap-2">
        <Button variant="outline" size="sm" onClick={onBrowse}>
          <FolderOpen />
          Choose folder
        </Button>
        <Button variant="secondary" size="sm" onClick={onRefresh} disabled={view.checking}>
          {view.checking ? 'Checking Codex…' : 'Check Codex'}
        </Button>
        {view.models.length > 0 ? (
          <>
            <DropdownMenu>
              <DropdownMenuTrigger asChild>
                <Button variant="outline" size="sm" aria-label="Model">
                  {view.models.find((model) => model.id === view.model)?.label ?? 'Select model'}
                </Button>
              </DropdownMenuTrigger>
              <DropdownMenuContent>
                {view.models.map((model) => (
                  <DropdownMenuItem key={model.id} onSelect={() => onModelChange(model.id)}>
                    {model.label}
                  </DropdownMenuItem>
                ))}
              </DropdownMenuContent>
            </DropdownMenu>
            <DropdownMenu>
              <DropdownMenuTrigger asChild>
                <Button variant="outline" size="sm" aria-label="Reasoning effort">
                  Effort: {view.effort}
                </Button>
              </DropdownMenuTrigger>
              <DropdownMenuContent>
                {view.efforts.map((effort) => (
                  <DropdownMenuItem key={effort} onSelect={() => onEffortChange(effort)}>
                    {effort}
                  </DropdownMenuItem>
                ))}
              </DropdownMenuContent>
            </DropdownMenu>
          </>
        ) : null}
      </div>
      {view.version ? (
        <p className="break-all text-xs text-muted-foreground">
          {view.version} · {view.executable}
        </p>
      ) : null}
      {view.models.length > 0 ? (
        <p data-slot="resolved-workspace" className="break-all text-xs text-muted-foreground">
          Resolved workspace: {view.workspace}
        </p>
      ) : null}
      {view.error ? (
        <p role="alert" className="text-sm text-destructive">
          {view.error}
        </p>
      ) : null}
    </section>
  )
}
