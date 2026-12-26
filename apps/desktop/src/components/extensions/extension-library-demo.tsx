// GEN-386. Both proposals use the same local, inactive installations and access rules.
import { useState, type ReactNode } from 'react'
import { Button } from '@/components/ui/button'
import {
  ArrowLeftIcon,
  ChevronRightMdIcon,
  FolderIcon,
  GlobeIcon,
  McpIcon,
  PluginIcon,
  SearchIcon,
  ToolsSkillsIcon,
  UpgradeIcon
} from '@/components/ui/icons'
import { Input } from '@/components/ui/input'
import { RowButton } from '@/components/ui/row-button'
import { cn } from '@/lib/class-names'
import { AccessChoice, ProfileLabel, ProjectChoice, type AccessDemo } from './extension-access-demo'
import { inventory, profiles, projectReview, reviewSkill, types, type ExtensionSample } from './extension-samples'

type Details = { item: ExtensionSample; access: AccessDemo; review: (item: ExtensionSample) => void; updated: boolean }
type LibraryProps = Omit<Details, 'item' | 'updated'> & {
  updated: Set<string>
  grid: boolean
  search: string
  onSearch: (query: string) => void
}

export function ResourceIcon({ item, large = false }: { item: ExtensionSample; large?: boolean }) {
  const Icon = item.kind === 'Plugin' ? PluginIcon : item.kind === 'Skill' ? ToolsSkillsIcon : McpIcon
  return (
    <span
      className={cn(
        'flex shrink-0 items-center justify-center text-secondary-foreground',
        large ? 'surface-inset size-12' : 'size-6'
      )}
    >
      <Icon className={large ? 'size-6' : 'size-4'} />
    </span>
  )
}

function summaryVersion(item: ExtensionSample, updated: boolean) {
  if (!updated || !item.update) return item.version
  return Object.keys(item.defaults).length === 1 ? item.update.next : 'Versions vary by profile'
}

function DetailsView({ item, access, review, updated }: Details) {
  const version = summaryVersion(item, updated)
  return (
    <div className="mx-auto flex w-full max-w-152 flex-col gap-6 py-2">
      <div className="flex flex-col gap-3">
        <div className="flex flex-wrap items-center gap-3">
          <ResourceIcon item={item} large />
          <div className="min-w-0 flex-1 basis-40">
            <h2 className="truncate text-title">{item.name}</h2>
            <p className="text-xs text-muted-foreground">
              {item.kind} · {item.source}
            </p>
          </div>
          {item.update && !updated ? (
            <Button size="sm" variant="outline" onClick={() => review(item)}>
              <UpgradeIcon />
              Review update
            </Button>
          ) : null}
        </div>
        <p className="text-row text-secondary-foreground">{item.description}</p>
        <p className="flex flex-wrap items-center gap-2 text-xs text-muted-foreground">
          {/^\d/.test(version) ? `Installed ${version}` : version}
          {item.update && !updated ? <span>· {item.update.next} available</span> : null}
          {item.contents && <span>· {item.contents}</span>}
        </p>
        {item.bundled && <p className="text-xs text-muted-foreground">Includes {item.bundled.join(', ')}</p>}
      </div>
      <div className="space-y-3">
        <div className="flex flex-wrap items-center justify-between gap-2">
          <h3 className="font-medium">{access.global ? 'Default access' : 'Project access'}</h3>
          <ProjectChoice project={access.project} onChoose={access.choose} />
        </div>
        <div className="surface-inset px-4">
          {profiles.map((profile) => {
            const { base, rule, enabled, pendingReload } = access.read({ item, profile })
            return (
              <div key={profile.mark} className="flex min-h-16 flex-wrap items-center justify-between gap-2 py-3">
                <div className="flex min-w-0 flex-col gap-0.5">
                  <ProfileLabel profile={profile} />
                  {base && (
                    <p className="pl-6 text-xs text-muted-foreground">
                      {updated && (
                        <span>{item.update?.profile === profile.mark ? item.update.next : item.version} · </span>
                      )}
                      {access.global
                        ? 'Projects can override this'
                        : rule === 'Default'
                          ? 'Uses profile default'
                          : enabled
                            ? 'Enabled here'
                            : 'Disabled here'}
                    </p>
                  )}
                  {pendingReload && (
                    <p className="pl-6 text-xs text-status-warning-text">
                      Open sessions still {enabled ? 'lack' : 'have'} access
                    </p>
                  )}
                </div>
                <AccessChoice item={item} profile={profile} access={access} />
              </div>
            )
          })}
        </div>
      </div>
      {(item === reviewSkill || item === projectReview) && access.project === 'ledger-api' && (
        <div className="space-y-3">
          <h3 className="font-medium">Sources in Codex · ledger-api</h3>
          <div className="space-y-2 text-xs text-muted-foreground">
            <p className="flex items-center gap-2">
              <FolderIcon className="size-4 shrink-0" />
              <span className="w-16 shrink-0 text-row text-foreground">Project</span>
              <span className="truncate font-mono">.agents/skills/code-review</span>
              <span className="ml-auto">
                {access.read({ item: projectReview, profile: profiles[0]! }).enabled ? 'On' : 'Off'}
              </span>
            </p>
            <p className="flex items-center gap-2">
              <GlobeIcon className="size-4 shrink-0" />
              <span className="w-16 shrink-0 text-row text-foreground">User</span>
              <span className="truncate font-mono">~/.agents/skills/code-review</span>
              <span className="ml-auto">
                {access.read({ item: reviewSkill, profile: profiles[0]! }).enabled ? 'On' : 'Off'}
              </span>
            </p>
          </div>
          <p className="text-xs text-muted-foreground">
            These controls change only the {item === reviewSkill ? 'user' : 'project'} copy. Each copy has its own
            access rule.
          </p>
        </div>
      )}
      {updated && (
        <p role="status" className="text-row text-secondary-foreground">
          Updated on disk.{' '}
          {item.kind === 'MCP server'
            ? 'Reconnect to load the new server.'
            : 'Reload open sessions to use the new version.'}
        </p>
      )}
    </div>
  )
}

function InventoryGroups({ items, rows }: { items: ExtensionSample[]; rows: (item: ExtensionSample) => ReactNode }) {
  if (!items.length)
    return (
      <p role="status" className="py-6 text-center text-muted-foreground">
        No matching extensions
      </p>
    )
  return (
    <>
      {types.map((type) => {
        const group = items.filter((item) => item.kind === type)
        return group.length ? (
          <div key={type}>
            <h3 className="flex items-center gap-2 px-2 py-2 text-xs font-medium text-muted-foreground">
              {type}s <span className="font-normal">{group.length}</span>
            </h3>
            {group.map(rows)}
          </div>
        ) : null
      })}
    </>
  )
}

const columns = 'grid grid-cols-[minmax(0,1fr)_repeat(4,7.5rem)] items-center @max-3xl/panel:grid-cols-1'

export function ExtensionLibraryDemo({ grid, access, review, updated, search, onSearch }: LibraryProps) {
  const [selected, select] = useState<ExtensionSample>(reviewSkill)
  const [details, showDetails] = useState(false)
  const query = search.trim().toLowerCase()
  const match = (item: ExtensionSample) => query && item.bundled?.find((entry) => entry.toLowerCase().includes(query))
  const items = inventory.filter(
    (item) =>
      (!item.projectOnly || access.project === 'ledger-api') &&
      ([item.name, item.source, item.kind, item.contents].join(' ').toLowerCase().includes(query) || match(item))
  )
  const outsideProject = details && selected.projectOnly && access.project !== 'ledger-api'
  const current = outsideProject ? undefined : items.includes(selected) ? selected : items[0]
  const searchField = (
    <div className="relative min-w-0">
      <SearchIcon className="pointer-events-none absolute top-1/2 left-2 size-4 -translate-y-1/2 text-muted-foreground" />
      <Input
        type="search"
        aria-label="Search extensions"
        placeholder="Search extensions"
        className="pl-8"
        value={search}
        onChange={(e) => {
          showDetails(false)
          onSearch(e.currentTarget.value)
        }}
      />
    </div>
  )
  const back = (
    <Button variant="ghost" size="sm" className="mb-4" onClick={() => showDetails(false)}>
      <ArrowLeftIcon />
      All extensions
    </Button>
  )
  const detail = outsideProject ? (
    <div className="flex flex-wrap items-center justify-between gap-3">
      <p role="status">{selected.name} is only installed in ledger-api.</p>
      <ProjectChoice project={access.project} onChoose={access.choose} />
    </div>
  ) : (
    current && <DetailsView item={current} access={access} updated={updated.has(current.name)} review={review} />
  )
  const open = (item: ExtensionSample) => {
    select(item)
    showDetails(true)
  }
  if (grid && details)
    return (
      <div className="min-h-0 overflow-auto px-1 pb-6">
        {back}
        {detail}
      </div>
    )
  if (grid)
    return (
      <div className="flex min-h-0 flex-1 flex-col gap-4">
        <div className="flex flex-wrap items-center justify-between gap-3">
          <ProjectChoice project={access.project} onChoose={access.choose} />
          <div className="w-64 max-w-full">{searchField}</div>
        </div>
        <div className="min-h-0 overflow-y-auto pb-6">
          <div className={cn(columns, 'sticky top-0 z-10 border-b bg-panel pb-3 text-row')}>
            <span className="flex items-center gap-1.5 px-2 text-xs text-muted-foreground">
              <GlobeIcon className="size-3.5" />
              {access.global ? 'Applies unless overridden' : 'Uses profile default'}
            </span>
            {profiles.map((profile) => (
              <span key={profile.mark} className="flex justify-center @max-3xl/panel:hidden">
                <ProfileLabel profile={profile} />
              </span>
            ))}
          </div>
          <div className="flex flex-col gap-2 pt-1">
            <InventoryGroups
              items={items}
              rows={(item) => (
                <div
                  className={cn(
                    columns,
                    'rounded-md hover:bg-accent @max-3xl/panel:mb-4 @max-3xl/panel:bg-inset @max-3xl/panel:p-2'
                  )}
                  key={item.name}
                >
                  <RowButton variant="quiet" className="gap-2 px-2 py-1.5" onClick={() => open(item)}>
                    <ResourceIcon item={item} />
                    <span className="flex min-w-0 flex-col">
                      <span className="flex min-w-0 items-center gap-1.5">
                        <span className="truncate font-medium">{item.name}</span>
                        {item.update && !updated.has(item.name) && (
                          <UpgradeIcon
                            aria-label="Update available"
                            className="size-3.5 shrink-0 text-status-warning"
                          />
                        )}
                      </span>
                      <span className="truncate text-xs text-muted-foreground">
                        {match(item)
                          ? 'Includes ' + match(item)
                          : item.source + ' · ' + summaryVersion(item, updated.has(item.name))}
                      </span>
                    </span>
                  </RowButton>
                  {profiles.map((profile) => (
                    <div
                      key={profile.mark}
                      className="flex items-center justify-center @max-3xl/panel:justify-between @max-3xl/panel:px-2"
                    >
                      <span className="hidden @max-3xl/panel:flex">
                        <ProfileLabel profile={profile} />
                      </span>
                      <div className="flex flex-col items-center">
                        <AccessChoice access={access} item={item} profile={profile} compact />
                        {access.otherCopy({ item, profile }) && !access.read({ item, profile }).enabled && (
                          <span className="text-xs text-muted-foreground">{access.otherCopy({ item, profile })}</span>
                        )}
                        {access.read({ item, profile }).pendingReload && (
                          <span className="text-xs text-status-warning-text">Reload needed</span>
                        )}
                      </div>
                    </div>
                  ))}
                </div>
              )}
            />
          </div>
        </div>
      </div>
    )
  return (
    <div className="flex min-h-0 flex-1 gap-8 @max-3xl/panel:gap-0">
      <div
        className={cn(
          'flex w-64 shrink-0 flex-col gap-3 border-r pr-4 @max-3xl/panel:w-full @max-3xl/panel:border-0 @max-3xl/panel:pr-0',
          details && '@max-3xl/panel:hidden'
        )}
      >
        {searchField}
        <div className="flex min-h-0 flex-col gap-4 overflow-y-auto pb-4">
          <InventoryGroups
            items={items}
            rows={(item) => (
              <RowButton
                key={item.name}
                current={current === item}
                aria-current={current === item ? 'true' : undefined}
                className="h-10 gap-2 px-2"
                onClick={() => open(item)}
              >
                <ResourceIcon item={item} />
                <span className="min-w-0 flex-1 truncate">
                  {item.name}
                  {match(item) && (
                    <span className="block truncate text-xs text-muted-foreground">Includes {match(item)}</span>
                  )}
                </span>
                {item.update && !updated.has(item.name) ? (
                  <UpgradeIcon aria-label="Update available" className="size-4 shrink-0 text-status-warning" />
                ) : null}
                <ChevronRightMdIcon className="hidden size-4 text-muted-foreground @max-3xl/panel:block" />
              </RowButton>
            )}
          />
        </div>
      </div>
      <div className={cn('min-w-0 flex-1 overflow-y-auto px-1 pb-8', !details && '@max-3xl/panel:hidden')}>
        <div className="hidden @max-3xl/panel:block">{back}</div>
        {detail}
      </div>
    </div>
  )
}
