import { useState } from 'react'
import { ArrowRight, Check, FolderInput, LoaderCircle } from 'lucide-react'
import { Button } from '@/components/ui/button'
import { Input } from '@/components/ui/input'
import {
  Dialog,
  DialogContent,
  DialogDescription,
  DialogFooter,
  DialogHeader,
  DialogTitle
} from '@/components/ui/dialog'
import type { ProjectAdoptionView } from './project-adoption-view'

/** Pending design: explicit root merge and conflict choices before the move. */
export function ProjectAdoptionDialog({
  view,
  onClose,
  onPreview,
  onResolve,
  onConfirm
}: {
  view: ProjectAdoptionView
  onClose(): void
  onPreview(target: { projectId: string } | { name: string }): void
  onResolve(path: string, choice: 'keep-destination' | 'use-session'): void
  onConfirm(): void
}) {
  const [destination, setDestination] = useState(view.projects[0]?.id ?? 'new')
  const [name, setName] = useState('')
  const preview = view.preview
  const moving = preview?.phase === 'moving'
  const moved = preview?.phase === 'moved'
  const unresolved = preview?.files.some((file) => file.conflict && !file.choice)
  return (
    <Dialog
      open
      onOpenChange={(open) => {
        if (!open && !moving) onClose()
      }}
    >
      <DialogContent
        showCloseButton={false}
        className="max-h-[85dvh] overflow-y-auto sm:max-w-lg"
        onEscapeKeyDown={(event) => {
          if (moving) event.preventDefault()
        }}
        onInteractOutside={(event) => {
          if (moving) event.preventDefault()
        }}
      >
        <DialogHeader>
          <DialogTitle className="flex items-center gap-2 text-base">
            <FolderInput className="size-4" />
            {moved ? 'Session moved' : 'Move session to a project'}
          </DialogTitle>
          <DialogDescription>
            {moved
              ? 'Continue with the same conversation in its new workspace.'
              : 'Merge the session’s files into the project root. Review every conflict before moving.'}
          </DialogDescription>
        </DialogHeader>
        <div className="space-y-3 text-sm" data-slot="project-adoption" data-phase={preview?.phase ?? 'choose'}>
          <p className="truncate font-medium">{view.title}</p>
          <div className="space-y-1 rounded-md border bg-muted/30 p-3 text-xs">
            <p className="break-all font-mono">{view.source}</p>
            {preview ? (
              <>
                <ArrowRight className="size-3.5 text-muted-foreground" />
                <p className="break-all font-mono">{preview.destination}</p>
              </>
            ) : null}
          </div>
          {!preview ? (
            <>
              <label className="flex flex-col gap-1.5 text-xs">
                Destination project
                <select
                  aria-label="Destination project"
                  className="h-9 rounded-md border bg-background px-3 text-sm"
                  value={destination}
                  onChange={(event) => setDestination(event.target.value)}
                >
                  {view.projects.map((project) => (
                    <option key={project.id} value={project.id}>
                      {project.name}
                    </option>
                  ))}
                  <option value="new">New project…</option>
                </select>
              </label>
              {destination === 'new' ? (
                <label className="flex flex-col gap-1.5 text-xs">
                  Project name
                  <Input
                    aria-label="New project name"
                    value={name}
                    onChange={(event) => setName(event.target.value)}
                    placeholder="Project name"
                  />
                </label>
              ) : null}
              <p className="text-xs text-muted-foreground">
                The session keeps its history and provider. A move is available only when that conversation can continue
                at the destination.
              </p>
            </>
          ) : (
            <>
              {preview.files.length ? (
                <div className="divide-y rounded-md border">
                  {preview.files.map((file) => (
                    <div key={file.path} className="space-y-2 p-3">
                      <div className="flex justify-between gap-2 text-xs">
                        <span className="break-all font-mono">{file.path}</span>
                        <span className={file.conflict ? 'text-chat-warning' : 'text-muted-foreground'}>
                          {file.conflict ? 'Conflict' : 'Add file'}
                        </span>
                      </div>
                      {file.conflict ? (
                        <div className="flex flex-wrap gap-2" role="group" aria-label={`Resolve ${file.path}`}>
                          <Button
                            size="xs"
                            variant={file.choice === 'keep-destination' ? 'secondary' : 'outline'}
                            aria-pressed={file.choice === 'keep-destination'}
                            disabled={moving || moved}
                            onClick={() => onResolve(file.path, 'keep-destination')}
                          >
                            Keep project file
                          </Button>
                          <Button
                            size="xs"
                            variant={file.choice === 'use-session' ? 'secondary' : 'outline'}
                            aria-pressed={file.choice === 'use-session'}
                            disabled={moving || moved}
                            onClick={() => onResolve(file.path, 'use-session')}
                          >
                            Use session file
                          </Button>
                        </div>
                      ) : null}
                    </div>
                  ))}
                </div>
              ) : null}
              {unresolved && !preview.blockedReason ? (
                <p className="text-xs text-muted-foreground">Choose what to keep for each conflict.</p>
              ) : null}
              {preview.blockedReason || preview.error ? (
                <p role="alert" className="text-xs text-destructive">
                  {preview.blockedReason ?? preview.error}
                </p>
              ) : null}
              {moving ? (
                <p role="status" className="flex items-center gap-2 text-xs text-muted-foreground">
                  <LoaderCircle className="size-3.5 motion-safe:animate-spin" />
                  Moving files and updating the session…
                </p>
              ) : null}
              {moved ? (
                <p role="status" className="flex items-center gap-2 text-xs text-chat-diff-added">
                  <Check className="size-3.5" />
                  Files merged. History and conversation retained.
                </p>
              ) : null}
            </>
          )}
        </div>
        <DialogFooter>
          <Button variant="ghost" disabled={moving} onClick={onClose}>
            {moved ? 'Done' : 'Cancel'}
          </Button>
          {!preview ? (
            <Button
              disabled={destination === 'new' && !name.trim()}
              onClick={() => onPreview(destination === 'new' ? { name } : { projectId: destination })}
            >
              Preview move
            </Button>
          ) : !moved ? (
            <Button disabled={moving || !!unresolved || !!preview.blockedReason} onClick={onConfirm}>
              {moving ? 'Moving…' : preview.phase === 'failed' ? 'Retry move' : 'Move session'}
            </Button>
          ) : null}
        </DialogFooter>
      </DialogContent>
    </Dialog>
  )
}
