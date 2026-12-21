import { useId, useRef, useState } from 'react'
import { Button } from '@/components/ui/button'
import { Checkbox } from '@/components/ui/checkbox'
import { DropdownMenu, DropdownMenuContent, DropdownMenuItem, DropdownMenuTrigger } from '@/components/ui/dropdown-menu'
import { IconButton } from '@/components/ui/icon-button'
import {
  ArrowRightIcon,
  CheckLgIcon,
  ChevronDownMdIcon,
  FolderIcon,
  LockIcon,
  SearchIcon,
  XIcon
} from '@/components/ui/icons'
import { Input } from '@/components/ui/input'
import { cn } from '@/lib/class-names'
import { samplePartialSessions, sampleRecentSessions } from './external-sessions-samples'
import { ProviderMark } from './provider-mark'
import type { ExternalConversation } from './external-sessions-view'

const profiles = [sampleRecentSessions, samplePartialSessions]
const headings: Record<string, string> = {
  'sample-sorting': 'Recent',
  'sample-keyboard': 'Earlier',
  paths: 'Last week'
}
const remaining: ExternalConversation[] = [
  {
    id: 'editor',
    title: 'Keep the editor open on reload',
    age: '5 days ago',
    messageCount: 12,
    availability: 'available'
  },
  { id: 'paths', title: 'Handle spaces in file names', age: 'Last week', messageCount: 37, availability: 'available' }
]

/** Proposal only. A profile change clears the selection, a filter never does. */
export function ImportPreview({
  layout,
  project,
  onClose
}: {
  layout: 'dialog' | 'local' | 'panel'
  project: string
  onClose(summary?: string): void
}) {
  const [profile, setProfile] = useState(sampleRecentSessions)
  const [query, setQuery] = useState('')
  const [selection, setSelection] = useState<string[]>([])
  const [reviewing, setReviewing] = useState(false)
  const heading = useRef<HTMLHeadingElement>(null)

  const title = useId()
  const local = layout === 'local'
  const panel = layout === 'panel'
  const history = profile.history
  const rows =
    history.kind === 'recent' ? [...history.conversations, ...(profile === sampleRecentSessions ? remaining : [])] : []
  const selected = rows.filter((row) => selection.includes(row.id))
  const shown = reviewing
    ? selected
    : rows.filter((row) => row.title.toLowerCase().includes(query.trim().toLowerCase()))
  const count = selected.reduce((total, row) => total + row.messageCount - (row.omittedCount ?? 0), 0)
  function changeStep(next: boolean) {
    setReviewing(next)
    heading.current?.focus({ preventScroll: true })
  }

  return (
    <div className={cn('flex min-h-0 flex-col', panel ? 'h-full' : local ? 'h-88' : 'h-108')}>
      <header className={cn('shrink-0', local ? 'px-3 pt-3' : 'px-4 pt-4')}>
        <div className="flex items-center justify-between gap-2">
          <h2 id={title} tabIndex={-1} ref={heading} className="text-sm font-medium focus-ring">
            {reviewing ? 'Review import' : 'Import sessions'}
          </h2>
          <IconButton size="xs" label="Close import" onClick={() => onClose()}>
            <XIcon />
          </IconButton>
        </div>
        <div className="-ml-1.5 flex h-bar min-w-0 items-center gap-2 text-xs text-muted-foreground">
          <DropdownMenu>
            <DropdownMenuTrigger asChild>
              <Button size="xs" variant="ghost" disabled={reviewing} className="min-w-0 shrink text-foreground">
                <ProviderMark provider={profile.provider} />
                <span className="truncate" aria-hidden>
                  {profile.provider.name} · {profile.profile}
                </span>
                <span className="sr-only">{profile.profile}</span>
                <ChevronDownMdIcon />
              </Button>
            </DropdownMenuTrigger>
            <DropdownMenuContent align="start">
              {profiles.map((source) => (
                <DropdownMenuItem
                  key={source.profile}
                  onSelect={() => {
                    if (profile !== source) {
                      setProfile(source)
                      setSelection([])
                      setQuery('')
                    }
                  }}
                >
                  <ProviderMark provider={source.provider} />
                  <span aria-hidden>{source.provider.name}</span> · {source.profile}
                  {profile === source ? <CheckLgIcon className="ml-auto" /> : null}
                </DropdownMenuItem>
              ))}
            </DropdownMenuContent>
          </DropdownMenu>
          <ArrowRightIcon className="size-3 shrink-0" aria-hidden />
          <FolderIcon className="size-3.5 shrink-0" aria-hidden />
          <span className="truncate" title={project}>
            {project}
          </span>
        </div>
      </header>
      <div className={cn('flex min-h-0 flex-1 flex-col', local ? 'px-2' : 'px-3')}>
        {reviewing ? (
          <p className="mx-2 flex h-control-md shrink-0 items-center text-row font-medium">
            {selected.length} selected · {count} messages
          </p>
        ) : (
          <label
            className={cn(
              'flex h-control-md shrink-0 items-center gap-2 rounded-md px-2 text-muted-foreground focus-field-within',
              panel ? 'mx-1 bg-panel' : 'bg-muted'
            )}
          >
            <SearchIcon aria-hidden className="size-4 shrink-0" />
            <Input
              variant="plain"
              className="text-foreground"
              aria-label="Filter sessions"
              value={query}
              onChange={(event) => setQuery(event.currentTarget.value)}
              placeholder="Filter sessions"
            />
          </label>
        )}
        <div
          key={String(reviewing)}
          role="group"
          aria-labelledby={title}
          className="mt-2 min-h-0 flex-1 overflow-y-auto"
        >
          {shown.map((row) => {
            const checked = selection.includes(row.id)
            const disabled = row.availability !== 'available'
            const retained = row.messageCount - (row.omittedCount ?? 0)
            const detail =
              row.availability === 'duplicate'
                ? 'Already imported'
                : row.availability === 'changed'
                  ? 'History changed'
                  : row.omittedCount
                    ? retained + ' of ' + row.messageCount + ' messages'
                    : retained + ' messages'
            return (
              <div key={row.id}>
                {panel && !reviewing && !query && headings[row.id] && (
                  <p className="px-2 pt-3 pb-1 text-xs font-medium text-muted-foreground">{headings[row.id]}</p>
                )}
                <label
                  className={cn(
                    'flex items-center gap-3 rounded-md px-2 text-row',
                    local ? 'h-control-lg' : 'h-13',
                    !reviewing && !disabled && 'cursor-pointer hover:bg-accent',
                    checked && !reviewing && 'bg-accent',
                    disabled && 'text-muted-foreground'
                  )}
                >
                  {reviewing ? (
                    <CheckLgIcon aria-hidden className="size-4 shrink-0 text-muted-foreground" />
                  ) : (
                    <Checkbox
                      aria-label={row.title}
                      disabled={disabled}
                      checked={checked}
                      onCheckedChange={(next) =>
                        setSelection((ids) => (next === true ? [...ids, row.id] : ids.filter((id) => id !== row.id)))
                      }
                    />
                  )}
                  <span className="min-w-0 flex-1">
                    <span className="block truncate" title={row.title}>
                      {row.title}
                    </span>
                    {!local && <span className="block text-xs text-muted-foreground">{detail}</span>}
                  </span>
                  <span className="shrink-0 text-xs text-muted-foreground tabular-nums">
                    {local && (reviewing || disabled || row.omittedCount) ? detail : row.age}
                  </span>
                </label>
              </div>
            )
          })}
          {!shown.length && (
            <div className="flex h-full items-center justify-center text-row text-muted-foreground">
              No matching sessions
            </div>
          )}
          {!reviewing && history.kind === 'recent' && !!history.skippedCount && (
            <p className="px-2 py-1 text-xs text-muted-foreground">{history.skippedCount} other histories skipped</p>
          )}
        </div>
        {reviewing && (
          <div className="flex shrink-0 items-start gap-2 px-2 py-2 text-xs text-muted-foreground">
            <LockIcon className="mt-0.5 size-3.5 shrink-0" aria-hidden />
            <span>Sessions stay read-only if another client is using them or the original has changed.</span>
          </div>
        )}
      </div>
      <footer
        className={cn('flex shrink-0 items-center justify-between gap-2 border-t', local ? 'px-3 py-2' : 'px-4 py-3')}
      >
        {reviewing ? (
          <Button variant="ghost" size="sm" onClick={() => changeStep(false)}>
            Back
          </Button>
        ) : (
          <span role="status" className="text-xs text-muted-foreground tabular-nums">
            {selected.length} selected
          </span>
        )}
        {reviewing ? (
          <Button
            size="sm"
            className="w-32"
            onClick={() => onClose('Sample only · ' + selected.length + ' selected for import')}
          >
            Import {selected.length === 1 ? 'session' : 'sessions'}
          </Button>
        ) : (
          <Button size="sm" className="w-32" disabled={!selected.length} onClick={() => changeStep(true)}>
            Review selection
          </Button>
        )}
      </footer>
    </div>
  )
}
