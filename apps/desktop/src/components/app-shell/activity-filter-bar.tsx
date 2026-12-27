import { useState } from 'react'
import {
  filterKeys,
  withFilter,
  type FilterKey,
  type FilterOption,
  type FilterOptions,
  type FilterPreferences
} from '@/lib/activity-filters'
import { Button } from '@/components/ui/button'
import { RowButton } from '@/components/ui/row-button'
import { Input } from '@/components/ui/input'
import { Popover, PopoverContent, PopoverTrigger } from '@/components/ui/popover'
import {
  DesktopIcon,
  LaptopIcon,
  ChevronDownMdIcon,
  ChevronLeftMdIcon,
  ChevronRightMdIcon,
  CheckLgIcon,
  PlusIcon,
  XIcon,
  FolderIcon,
  BranchIcon,
  MailIcon,
  ClockIcon,
  CodeSquareSlashIcon,
  CircleDashedIcon
} from '@/components/ui/icons'
import { sessionStateLabel } from '@/components/session-list/session-list-view'
import { cn } from '@/lib/class-names'

export const filterLabels = {
  environment: 'Environment',
  status: 'Status',
  project: 'Project',
  provider: 'Provider',
  read: 'Read status',
  worktree: 'Worktree',
  date: 'Last activity'
}
const icons = {
  environment: DesktopIcon,
  status: CircleDashedIcon,
  project: FolderIcon,
  provider: CodeSquareSlashIcon,
  read: MailIcon,
  worktree: BranchIcon,
  date: ClockIcon
}
const fixed: FilterOptions = {
  status: [
    { id: 'attention', label: 'Needs you' },
    // Needs you covers approvals, questions, errors, limits and held queues.
    ...(['working', 'done', 'failed', 'idle'] as const).map((id) => ({ id, label: sessionStateLabel[id] }))
  ],
  read: [
    { id: 'unread', label: 'Unread' },
    { id: 'read', label: 'Read' }
  ],
  worktree: [
    { id: 'linked', label: 'Worktree' },
    { id: 'plain', label: 'No worktree' }
  ],
  date: [
    { id: 'today', label: 'Today' },
    { id: 'week', label: 'Last 7 days' },
    { id: 'month', label: 'Last 30 days' }
  ]
}
type Props = {
  preferences: FilterPreferences
  options: FilterOptions
  onChange: (value: FilterPreferences) => void
}

function summary(key: FilterKey, values: string[], options: FilterOption[]) {
  if (!values.length) return key === 'environment' ? 'All devices' : filterLabels[key]
  if (values.length > 1) return filterLabels[key] + ' (' + values.length + ')'
  return (
    options.find((item) => item.id === values[0])?.label ??
    (key === 'date' ? values[0]!.replace('/', ' – ') : 'Unavailable ' + filterLabels[key].toLowerCase())
  )
}

function DateRange({ value, choose }: { value?: string; choose: (range: string) => void }) {
  const [start, end] = value?.includes('/') ? value.split('/') : []
  const [from, setFrom] = useState(start ?? '')
  const [to, setTo] = useState(end ?? '')
  return (
    <div className="flex flex-col gap-1 border-t p-2 text-xs">
      <label>
        From
        <Input type="date" value={from} max={to} onChange={(e) => setFrom(e.target.value)} />
      </label>
      <label>
        Through
        <Input type="date" min={from} value={to} onChange={(e) => setTo(e.target.value)} />
      </label>
      <Button size="sm" disabled={!from || !to || from > to} onClick={() => choose(from + '/' + to)}>
        Apply dates
      </Button>
    </div>
  )
}

function focusBack(node: HTMLButtonElement | null) {
  node?.focus()
}

/** One computer leaves nothing to choose, unless a saved filter still names another. */
function offered(key: FilterKey, { preferences, options }: Props) {
  return key !== 'environment' || !!preferences.filters.environment || (options.environment?.length ?? 0) > 1
}

function FilterPicker({ field, ...props }: Props & { field?: FilterKey }) {
  const { preferences, options, onChange } = props
  const [page, setPage] = useState<FilterKey>()
  const [open, setOpen] = useState(false)
  const key = field ?? page
  const { filters, pinned } = preferences
  const values = key ? (filters[key] ?? []) : []
  const items = key ? (fixed[key] ?? options[key] ?? []) : []
  const Device = items.find((item) => item.id === values[0])?.laptop ? LaptopIcon : DesktopIcon
  const choose = (next: string[]) => {
    if (!key) return
    onChange({ ...preferences, filters: withFilter(filters, key, next) })
    if (key === 'date') {
      setPage(undefined)
      setOpen(false)
    }
  }
  const label = key ? summary(key, values, items) : ''
  return (
    <Popover
      open={open}
      onOpenChange={(value) => {
        setOpen(value)
        setPage(undefined)
      }}
    >
      <PopoverTrigger asChild>
        {field ? (
          <Button
            size="xs"
            variant={values.length ? 'secondary' : 'ghost'}
            className="min-w-0 shrink font-normal has-[>svg]:px-2"
            aria-label={filterLabels[field] === label ? label : filterLabels[field] + ', ' + label}
          >
            {field === 'environment' && <Device className="hidden @min-[14rem]:block" />}
            <span className="truncate">{label}</span>
            <ChevronDownMdIcon />
          </Button>
        ) : (
          <Button size="icon-xs" variant="ghost" aria-label="Add filter" className="mr-1.5 ml-auto shrink-0">
            <PlusIcon />
          </Button>
        )}
      </PopoverTrigger>
      <PopoverContent
        align={field ? 'start' : 'end'}
        className="max-h-(--radix-popover-content-available-height) w-56 overflow-y-auto p-1"
        aria-label={key ? filterLabels[key] : 'Add filter'}
      >
        {key ? (
          <>
            {field ? (
              <div className="menu-label">{filterLabels[key]}</div>
            ) : (
              <RowButton ref={focusBack} variant="menu" aria-label="Back to filters" onClick={() => setPage(undefined)}>
                <ChevronLeftMdIcon />
                {filterLabels[key]}
              </RowButton>
            )}
            <RowButton variant="menu" aria-pressed={!values.length} onClick={() => choose([])}>
              <CheckLgIcon className={cn(values.length && 'invisible')} />
              {key === 'environment' ? 'All devices' : 'All'}
            </RowButton>
            <div className="my-1 border-t" />
            {items.map((item) => {
              const selected = values.includes(item.id)
              const Icon = item.laptop ? LaptopIcon : DesktopIcon
              return (
                <RowButton
                  key={item.id}
                  variant="menu"
                  aria-pressed={selected}
                  title={item.label}
                  onClick={() =>
                    choose(
                      selected
                        ? values.filter((id) => id !== item.id)
                        : key === 'date'
                          ? [item.id]
                          : [...values, item.id]
                    )
                  }
                >
                  <CheckLgIcon className={cn(!selected && 'invisible')} />
                  {key === 'environment' && <Icon />}
                  <span className="truncate">{item.label}</span>
                </RowButton>
              )
            })}
            {key === 'date' && <DateRange value={values[0]} choose={(range) => choose([range])} />}
          </>
        ) : (
          <>
            <div className="menu-label">Add filter</div>
            {filterKeys
              .filter((k) => !pinned.includes(k) && offered(k, props))
              .map((k) => {
                const Icon = icons[k]
                return (
                  <RowButton key={k} variant="menu" onClick={() => setPage(k)}>
                    <Icon />
                    {filterLabels[k]}
                    <ChevronRightMdIcon className="ml-auto" />
                  </RowButton>
                )
              })}
          </>
        )}
      </PopoverContent>
    </Popover>
  )
}

export function ActivityFilterBar(props: Props) {
  const { preferences, options, onChange } = props
  const { pinned, filters } = preferences
  const extras = filterKeys.filter((key) => !pinned.includes(key) && filters[key])
  return (
    <>
      <div className="@container flex items-center gap-1 text-sidebar-secondary-foreground">
        {pinned
          .filter((key) => offered(key, props))
          .map((key) => (
            <FilterPicker key={key} field={key} {...props} />
          ))}
        <FilterPicker {...props} />
      </div>
      {Object.keys(filters).length > 0 && (
        <div className="flex flex-wrap items-center gap-1.5 px-1">
          {extras.map((key) => {
            const label = summary(key, filters[key]!, fixed[key] ?? options[key] ?? [])
            return (
              <Button
                key={key}
                size="xs"
                variant="secondary"
                className="max-w-full font-normal"
                aria-label={'Remove ' + filterLabels[key] + ': ' + label}
                onClick={() => onChange({ ...preferences, filters: withFilter(filters, key, []) })}
              >
                <span className="truncate">{label}</span>
                <XIcon />
              </Button>
            )
          })}
          <Button
            size="xs"
            variant="ghost"
            className="ml-auto text-sidebar-secondary-foreground"
            onClick={() => onChange({ ...preferences, filters: {} })}
          >
            Clear
          </Button>
        </div>
      )}
    </>
  )
}

export function ActivityNotice({ hidden, empty, onClear }: { hidden: number; empty: boolean; onClear: () => void }) {
  if (!hidden && !empty) return null
  return (
    <div
      className="sticky bottom-0 flex items-center justify-between gap-1 bg-sidebar px-2 pt-3 text-xs text-sidebar-secondary-foreground"
      role="status"
    >
      <span>
        {empty && 'No matching sessions. '}
        {hidden > 0 && (hidden === 1 ? '1 hidden session needs you' : hidden + ' hidden sessions need you')}
      </span>
      <Button size="xs" variant="ghost" onClick={onClear}>
        {hidden ? 'Show' : 'Clear filters'}
      </Button>
    </div>
  )
}
