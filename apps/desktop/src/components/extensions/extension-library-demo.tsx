import type { AccessDemo } from './extension-access-demo'
import { InstalledList, LibraryFilters, type ExtensionRow, type LibraryFilter } from './extension-library'
import { Directory, matches } from './extension-directory'
import { collections, directory, folders, profiles, type ExtensionSample } from './extension-samples'

type CatalogProps = { items: ExtensionSample[]; open: (item: ExtensionSample) => void }
const offerings = directory.flatMap((group) => group.items)
export function Discover(props: Omit<Parameters<typeof Directory<ExtensionSample>>[0], 'collections' | 'offerings'>) {
  return <Directory {...props} offerings={offerings} collections={collections} />
}

const projectOptions = folders.map((name) => ({ name, id: name }))
const harnessOptions = profiles.map((provider) => ({ name: provider.name, id: provider.mark, provider }))

export function Installed({
  items,
  open,
  access,
  updated,
  review,
  filter,
  change
}: Pick<CatalogProps, 'items' | 'open'> & {
  access: AccessDemo
  updated: Set<string>
  review: (item: ExtensionSample) => void
  filter: LibraryFilter
  change: (next: LibraryFilter) => void
}) {
  const { project, harness, query, kind } = filter
  const rows: ExtensionRow[] = []
  for (const item of items) {
    if (!matches(item, query, kind) || (item.projectOnly && project && project !== 'ledger-api')) continue
    const supported = profiles.filter((p) => (!harness || p.mark === harness) && item.defaults[p.mark])
    if (!supported.length) continue
    const active = supported
      .map((profile) => ({
        profile,
        projects: (item.projectOnly ? ['ledger-api'] : project ? [project] : folders).filter(
          (folder) => access.read({ item, profile }, folder).enabled
        )
      }))
      .filter((p) => p.projects.length)
    const profile = supported[0]!
    const target = { item, profile }
    const { enabled, pendingReload } = access.read(target, project)
    const other = access.otherCopy(target, project)
    const single = !!harness && !!project
    const bundled =
      query.trim() && item.bundled?.find((child) => child.toLowerCase().includes(query.trim().toLowerCase()))
    const hasUpdate =
      item.update &&
      (!harness || item.update.profile === harness) &&
      (item.name !== 'PostgreSQL' || !project || project === 'ledger-api')
    const choose = () => {
      access.choose(project)
      access.chooseProfile(profile)
    }
    rows.push({
      ...item,
      id: item.name,
      description: bundled ? 'Includes ' + bundled : item.description,
      providers: active.map((p) => p.profile),
      summary: active.length
        ? 'Enabled in\n' + active.map((p) => p.profile.name + ' · ' + p.projects.join(', ')).join('\n')
        : 'Off for this selection',
      open: () => {
        if (single) choose()
        open(item)
      },
      review: hasUpdate && !updated.has(item.name) ? () => review(item) : undefined,
      hint: single
        ? [!enabled && other, (pendingReload || (hasUpdate && updated.has(item.name))) && 'Reload needed']
            .filter(Boolean)
            .join(' · ')
        : undefined,
      access: single
        ? {
            label: [item.name, profile.name, project].join(' · '),
            enabled,
            change: (on) => {
              choose()
              access.setChange({ ...target, next: on ? 'On' : 'Off' })
            }
          }
        : undefined
    })
  }
  return (
    <div className="space-y-4">
      <LibraryFilters value={filter} change={change} projects={projectOptions} harnesses={harnessOptions} />
      {access.notice && (
        <p role="status" className="text-row text-secondary-foreground">
          {access.notice}
        </p>
      )}
      {!rows.length && (
        <p role="status" className="py-16 text-center text-muted-foreground">
          No matching installed extensions
        </p>
      )}
      <InstalledList rows={rows} />
    </div>
  )
}
