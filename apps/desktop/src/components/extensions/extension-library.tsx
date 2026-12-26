import type { ReactNode } from 'react'
import { ProviderMark } from '@/components/session-list/provider-mark'
import type { ProviderView } from '@/components/session-list/session-list-view'
import { Button } from '@/components/ui/button'
import {
  DropdownMenu,
  DropdownMenuContent,
  DropdownMenuLabel,
  DropdownMenuRadioGroup,
  DropdownMenuRadioItem,
  DropdownMenuTrigger
} from '@/components/ui/dropdown-menu'
import { IconButton } from '@/components/ui/icon-button'
import {
  ChevronRightMdIcon,
  FolderIcon,
  FoldersIcon,
  GridIcon,
  McpIcon,
  PluginIcon,
  SearchIcon,
  TerminalIcon,
  ToolsSkillsIcon,
  UpgradeIcon
} from '@/components/ui/icons'
import { Input } from '@/components/ui/input'
import { RowButton } from '@/components/ui/row-button'
import { SelectButton } from '@/components/ui/select-button'
import { Switch } from '@/components/ui/switch'
import { Tooltip, TooltipContent, TooltipTrigger } from '@/components/ui/tooltip'
import { cn } from '@/lib/class-names'
import { ResourceIcon } from './extension-artwork'

export const kinds = ['Plugin', 'MCP server', 'Skill'] as const
export type ExtensionKind = (typeof kinds)[number]
export type ExtensionIdentity = { name: string; kind: ExtensionKind; artwork?: string | null }
export type LibraryFilter = { project: string; harness: string; kind: string; query: string }
export const allExtensions: LibraryFilter = { project: '', harness: '', kind: '', query: '' }
export type LibraryOption = { id: string; name: string; provider?: ProviderView }
export type ExtensionRow = ExtensionIdentity & {
  id: string
  description: string
  providers: ProviderView[]
  summary?: string
  scope?: string
  discovered?: boolean
  hint?: string
  open: () => void
  review?: () => void
  access?: { enabled: boolean; label: string; change: (enabled: boolean) => void }
}

export function LibraryHeader({
  query,
  search,
  installed,
  children
}: {
  query: string
  search?: (value: string) => void
  installed: boolean
  children?: ReactNode
}) {
  return (
    <header data-tauri-drag-region className="flex flex-wrap items-center gap-3">
      <h1 className="mr-auto text-title">Extensions</h1>
      {search && (
        <div className="relative w-60 max-w-full @max-xl/panel:order-last @max-xl/panel:w-full">
          <SearchIcon className="pointer-events-none absolute top-1/2 left-2 size-4 -translate-y-1/2 text-muted-foreground" />
          <Input
            className="rounded-full pl-8"
            aria-label="Search extensions"
            type="search"
            placeholder={installed ? 'Search installed' : 'Search extensions'}
            value={query}
            onChange={(e) => search(e.currentTarget.value)}
          />
        </div>
      )}
      {children}
    </header>
  )
}

const typeOptions = kinds.map((kind) => ({ id: kind, name: kind + 's' }))
const kindIcons = { Plugin: PluginIcon, 'MCP server': McpIcon, Skill: ToolsSkillsIcon }
function Choice({
  label,
  options,
  value,
  any,
  choose
}: {
  label: 'Project' | 'Harness' | 'Type'
  options: LibraryOption[]
  value: string
  any: string
  choose: (value: string) => void
}) {
  const selected = options.find((o) => o.id === value)
  const Icon =
    label === 'Project'
      ? selected
        ? FolderIcon
        : FoldersIcon
      : label === 'Harness'
        ? TerminalIcon
        : (kindIcons[value as ExtensionKind] ?? GridIcon)
  const content = (option?: LibraryOption) => (
    <span className="flex min-w-0 items-center gap-2">
      {option?.provider ? (
        <ProviderMark provider={option.provider} iconClassName="size-4" />
      ) : (
        <Icon className="size-4 shrink-0 text-muted-foreground" />
      )}
      <span aria-hidden={option?.provider ? true : undefined} className="truncate">
        {option?.name ?? any}
      </span>
    </span>
  )
  return (
    <DropdownMenu>
      <DropdownMenuTrigger asChild>
        <SelectButton
          aria-label={label + ': ' + (selected?.name ?? any)}
          className={cn('w-auto min-w-0 max-w-60 @max-lg/panel:max-w-full', selected && 'bg-accent')}
        >
          {content(selected)}
        </SelectButton>
      </DropdownMenuTrigger>
      <DropdownMenuContent align="start" className="min-w-48 max-w-80">
        <DropdownMenuLabel>{label}</DropdownMenuLabel>
        <DropdownMenuRadioGroup value={value} onValueChange={choose}>
          <DropdownMenuRadioItem value="">{any}</DropdownMenuRadioItem>
          {options.map((o) => (
            <DropdownMenuRadioItem key={o.id} value={o.id} textValue={o.name}>
              {o.provider ? content(o) : <span className="truncate">{o.name}</span>}
            </DropdownMenuRadioItem>
          ))}
        </DropdownMenuRadioGroup>
      </DropdownMenuContent>
    </DropdownMenu>
  )
}

export function KindChoice({ kind, setKind }: { kind: string; setKind: (value: string) => void }) {
  return <Choice label="Type" options={typeOptions} value={kind} any="All types" choose={setKind} />
}

export function LibraryFilters({
  value,
  change,
  projects,
  harnesses
}: {
  value: LibraryFilter
  change: (next: LibraryFilter) => void
  projects: LibraryOption[]
  harnesses: LibraryOption[]
}) {
  return (
    <div
      className="sticky top-0 z-10 flex flex-wrap items-center gap-2 bg-panel py-2"
      role="group"
      aria-label="Filter installed extensions"
    >
      <Choice
        label="Project"
        options={projects}
        value={value.project}
        any="All projects"
        choose={(project) => change({ ...value, project })}
      />
      <Choice
        label="Harness"
        options={harnesses}
        value={value.harness}
        any="All harnesses"
        choose={(harness) => change({ ...value, harness })}
      />
      <KindChoice kind={value.kind} setKind={(kind) => change({ ...value, kind })} />
      {(value.kind || value.project || value.harness || value.query) && (
        <Button
          size="sm"
          variant="ghost"
          onClick={() => change(allExtensions)}
          className="font-normal text-muted-foreground"
        >
          Clear filters
        </Button>
      )}
    </div>
  )
}

function Harnesses({ providers, discovered }: ExtensionRow) {
  return (
    <span aria-hidden="true" className="flex shrink-0 items-center -space-x-1.5 px-1">
      {providers.length ? (
        providers.slice(0, 4).map((provider, index) => (
          <span
            aria-hidden="true"
            key={index}
            className={cn(
              'flex size-7 items-center justify-center rounded-full bg-accent ring-2 ring-panel',
              discovered && 'opacity-50'
            )}
          >
            {provider.mark ? (
              <ProviderMark provider={provider} iconClassName="size-5" />
            ) : (
              <TerminalIcon className="size-4" />
            )}
          </span>
        ))
      ) : (
        <span className="text-xs font-normal text-muted-foreground">Off</span>
      )}
      {providers.length > 4 && <span className="pl-3 text-xs">+{providers.length - 4}</span>}
    </span>
  )
}

export function InstalledList({ rows }: { rows: ExtensionRow[] }) {
  return (
    <div className="space-y-6">
      {kinds.map((kind) => {
        const group = rows.filter((item) => item.kind === kind)
        if (!group.length) return null
        return (
          <section key={kind} aria-label={kind + 's'} className="space-y-1">
            <h2 className="flex items-baseline gap-2 font-medium text-reading">
              {kind}s<span className="text-xs font-normal tabular-nums text-muted-foreground">{group.length}</span>
            </h2>
            {group.map((row) => (
              <div
                key={row.id}
                className="group relative flex items-center gap-2 border-b last:border-b-0 @max-md/panel:gap-1"
              >
                <Tooltip>
                  <TooltipTrigger asChild>
                    <RowButton
                      aria-label={'Configure ' + row.name + (row.scope ? ' · ' + row.scope : '')}
                      variant="quiet"
                      className="-ml-2 min-h-18 flex-1 gap-3 px-2 py-3 after:absolute after:inset-0 hover:bg-accent @max-sm/panel:gap-2"
                      onClick={row.open}
                    >
                      <ResourceIcon item={row} />
                      <span className="flex min-w-0 flex-col gap-1">
                        <span className="truncate font-medium">{row.name}</span>
                        {row.description && (
                          <span className="truncate text-row text-muted-foreground">{row.description}</span>
                        )}
                        {row.hint && <span className="text-xs text-muted-foreground">{row.hint}</span>}
                      </span>
                    </RowButton>
                  </TooltipTrigger>
                  {!row.access && row.summary && (
                    <TooltipContent className="max-w-80 whitespace-pre-line">{row.summary}</TooltipContent>
                  )}
                </Tooltip>
                {row.review && (
                  <IconButton
                    label={'Review update for ' + row.name}
                    onClick={row.review}
                    className="relative text-status-warning-text"
                  >
                    <UpgradeIcon />
                  </IconButton>
                )}
                {row.access ? (
                  <Switch
                    className="relative"
                    checked={row.access.enabled}
                    aria-label={row.access.label}
                    onCheckedChange={row.access.change}
                  />
                ) : (
                  <Harnesses {...row} />
                )}
                <span className="pointer-events-none flex size-7 shrink-0 items-center justify-center text-muted-foreground">
                  <ChevronRightMdIcon className="size-4" />
                </span>
              </div>
            ))}
          </section>
        )
      })}
    </div>
  )
}
