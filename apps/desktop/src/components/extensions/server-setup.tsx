import { useRef, useState } from 'react'
import { ProviderMark } from '@/components/session-list/provider-mark'
import { Button } from '@/components/ui/button'
import { Checkbox } from '@/components/ui/checkbox'
import {
  DropdownMenu,
  DropdownMenuContent,
  DropdownMenuRadioGroup,
  DropdownMenuRadioItem,
  DropdownMenuTrigger
} from '@/components/ui/dropdown-menu'
import { CheckLgIcon } from '@/components/ui/icons'
import { PendingIcon } from '@/components/ui/pending-icon'
import { SelectButton } from '@/components/ui/select-button'
import type { LibraryOption } from './extension-library'
import type { InstalledExtension, NativeTarget } from './extension-view'
import type { NewServer } from './server-add-dialog'
import { addedServer, harnessNames, joined } from './server-products'
import { ServerSignIn, SignInError, type ServerSignIns } from './server-sign-in'

type Result = 'saving' | { added: string } | { failed: string }

/** Where one server goes, and what each harness answered. The add dialog and an agent's card share it. */
export function useServerSetup({
  server,
  targets,
  items,
  projects,
  refresh,
  name: initial,
  preferred,
  proposal
}: {
  server?: NewServer
  targets: NativeTarget[]
  items: InstalledExtension[]
  projects: LibraryOption[]
  refresh: () => void
  name?: string
  /** Harnesses chosen at first. All of them when omitted. */
  preferred?: string[]
  proposal?: string
}) {
  const [name, rename] = useState(initial ?? '')
  const available = projects.filter((p) => targets.some((target) => target.project?.id === p.id))
  const [project, setProject] = useState(server?.projectOnly ? (available[0]?.id ?? '') : '')
  const [skipped, skip] = useState(() =>
    preferred
      ? targets.filter((target) => !target.harnesses.some((p) => preferred.includes(p.id))).map((target) => target.id)
      : []
  )
  const [results, record] = useState<Record<string, Result>>()
  const [reviewing, review] = useState(true)
  const running = useRef(false)
  const scoped = targets.filter((target) => (target.project?.id ?? '') === project)
  const added = (target: NativeTarget) => {
    const result = results?.[target.id]
    return typeof result === 'object' && 'added' in result ? result.added : undefined
  }
  const has = (target: NativeTarget) =>
    !!added(target) ||
    !!server?.installed?.includes(target.id) ||
    (!!server?.listing && items.some((item) => item.target.id === target.id && item.service === server.listing!.name))
  const failures = targets.filter((target) => {
    const result = results?.[target.id]
    return typeof result === 'object' && 'failed' in result
  })
  // Each harness keeps its own file, so one failure leaves the others in place.
  const add = async (destinations: NativeTarget[]) => {
    if (!server || running.current) return
    running.current = true
    review(false)
    record((all) => ({ ...all, ...Object.fromEntries(destinations.map(({ id }) => [id, 'saving' as const])) }))
    for (const target of destinations) {
      let result: Result = { added: name }
      try {
        await target.add!({ ...server.input, name }, proposal)
      } catch (e) {
        result = { failed: e instanceof Error ? e.message : String(e) }
      }
      record((all) => ({ ...all, [target.id]: result }))
    }
    running.current = false
    refresh()
  }
  const entry = (target: NativeTarget) => {
    const savedAs = added(target)
    return savedAs ? addedServer(items, target, savedAs) : undefined
  }
  return {
    server,
    targets,
    available,
    name,
    rename,
    project,
    setProject,
    skipped,
    skip,
    scoped,
    has,
    chosen: scoped.filter((target) => !skipped.includes(target.id) && !has(target)),
    results,
    reviewing,
    review,
    working: !!results && Object.values(results).includes('saving'),
    failures,
    add,
    entry,
    /** One saved entry, to open its details. */
    saved: () => targets.map(entry).find(Boolean)
  }
}
export type ServerSetup = ReturnType<typeof useServerSetup>

export function ServerDestinations({ setup }: { setup: ServerSetup }) {
  const { server, available, project, setProject, scoped, has, skipped, skip } = setup
  return (
    <>
      <div className="flex flex-wrap items-center justify-between gap-2 text-row">
        <span>Use in</span>
        <DropdownMenu>
          <DropdownMenuTrigger asChild>
            <SelectButton aria-label={'Use in: ' + (available.find((p) => p.id === project)?.name ?? 'All projects')}>
              {available.find((p) => p.id === project)?.name ?? 'All projects'}
            </SelectButton>
          </DropdownMenuTrigger>
          <DropdownMenuContent align="end" className="min-w-48">
            <DropdownMenuRadioGroup value={project} onValueChange={setProject}>
              {!server?.projectOnly && <DropdownMenuRadioItem value="">All projects</DropdownMenuRadioItem>}
              {available.map((p) => (
                <DropdownMenuRadioItem key={p.id} value={p.id}>
                  {p.name}
                </DropdownMenuRadioItem>
              ))}
            </DropdownMenuRadioGroup>
          </DropdownMenuContent>
        </DropdownMenu>
      </div>
      <div role="group" aria-label="Harnesses" className="text-row">
        {scoped.map((target) => {
          const installed = has(target)
          const label = harnessNames(target)
          return (
            <label key={target.id} className="flex min-h-11 flex-wrap items-center gap-x-3 border-b last:border-b-0">
              <Checkbox
                checked={installed || !skipped.includes(target.id)}
                disabled={installed}
                aria-label={label}
                onCheckedChange={(value) =>
                  skip(value ? skipped.filter((id) => id !== target.id) : [...skipped, target.id])
                }
              />
              {target.harnesses.map((p) => (
                <ProviderMark key={p.id} provider={p.provider} iconClassName="size-4" />
              ))}
              <span aria-hidden="true">{label}</span>
              <span className="ml-auto break-all text-muted-foreground">
                {installed ? 'Already added' : target.source}
              </span>
            </label>
          )
        })}
      </div>
      {!scoped.length && (
        <p role="status" className="text-row text-muted-foreground">
          No harness configuration can be changed here.
        </p>
      )}
      {project && (
        <p className="text-row text-muted-foreground">
          Saved in the project folder. Git can share these files with other people.
        </p>
      )}
    </>
  )
}

export function ServerResults({
  setup,
  signIns,
  reloading
}: {
  setup: ServerSetup
  signIns: ServerSignIns
  reloading: boolean
}) {
  const { server, targets, results, entry, working, failures, project, add } = setup
  if (!server) return null
  return (
    <>
      <div className="text-row" aria-live="polite">
        {targets
          .filter((target) => results?.[target.id])
          .map((target) => {
            const result = results![target.id]!
            const item = entry(target)
            return (
              <div key={target.id} className="flex min-h-11 flex-wrap items-center gap-3 border-b py-1 last:border-b-0">
                {target.harnesses.map((p) => (
                  <ProviderMark key={p.id} provider={p.provider} iconClassName="size-4" />
                ))}
                <span aria-hidden="true" className="mr-auto">
                  {harnessNames(target)}
                </span>
                {result === 'saving' ? (
                  <span className="inline-flex items-center gap-1.5 text-muted-foreground">
                    <PendingIcon className="size-3.5" />
                    Adding…
                  </span>
                ) : 'failed' in result ? (
                  <>
                    <Button
                      size="sm"
                      variant="outline"
                      disabled={working || reloading}
                      aria-label={'Try again for ' + harnessNames(target)}
                      onClick={() => void add([target])}
                    >
                      Try again
                    </Button>
                    <p role="alert" className="basis-full text-destructive">
                      {result.failed}
                    </p>
                  </>
                ) : target.approval ? (
                  <span className="text-muted-foreground">Claude Code asks before using it</span>
                ) : item && !target.project && server.listing?.signIn !== false ? (
                  <>
                    <ServerSignIn item={item} name={server.name} signIns={signIns} />
                    <SignInError item={item} signIns={signIns} />
                  </>
                ) : (
                  <span className="inline-flex items-center gap-1.5 text-muted-foreground">
                    <CheckLgIcon className="size-3.5" />
                    Added
                  </span>
                )}
              </div>
            )
          })}
      </div>
      {failures.length > 0 && !working && (
        <p className="text-row text-muted-foreground">
          {joined(failures.map(harnessNames))} kept its previous settings. The other harnesses are not affected.
        </p>
      )}
      {!server.listing && !project && !working && (
        <p className="text-row text-muted-foreground">Sign in only if this server uses an account.</p>
      )}
    </>
  )
}
