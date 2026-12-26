import { useMemo, useSyncExternalStore, type RefObject } from 'react'
import type { SessionController } from '@/app/session-controller'
import type { SessionSource } from '@/app-source/session-source'
import type { ProviderState } from '@/app-source/provider-source'
import { extensionInventory } from '@/app/extension-inventory'
import type { ExtensionKind } from '@/generated/contracts'
import { serverDirectory } from '@/components/extensions/server-directory'
import { Extensions } from '@/components/extensions/extensions'
import type { Assignment, LocalLibrary, NativeTarget } from '@/components/extensions/extension-view'
import { providerDisplayName, providerMark } from './provider-mapping'

const names = { plugin: 'Plugin', mcpServer: 'MCP server', skill: 'Skill' } as const satisfies Record<
  ExtensionKind,
  string
>
type Source = NonNullable<SessionSource['extensions']>

export function ExtensionsScreen({
  controller,
  source,
  providers,
  onBack,
  onClose,
  opening
}: {
  controller: SessionController
  source: Source
  providers?: ProviderState
  onBack: RefObject<(() => boolean) | null>
  onClose: () => void
  opening?: { harness?: string; folder?: string; query?: string; noMatch?: boolean }
}) {
  const { projects } = useSyncExternalStore(controller.sidebar.subscribe, controller.sidebar.read)
  const context = JSON.stringify([
    projects.map((p) => [p.id, p.root]),
    providers?.instances.map((p) => [p.id, p.profile?.revision])
  ])
  const store = useMemo(() => extensionInventory(source), [source, context])
  const { data, loading, error } = useSyncExternalStore(store.subscribe, store.read)
  const harnesses = useMemo(
    () =>
      providers?.instances.map((p) => {
        const provider = providerDisplayName(p.provider)
        const name = p.profile ? provider + ' · ' + p.name : provider
        return { id: p.id, name, provider: { ...providerMark(p.provider), name } }
      }) ?? [],
    [providers]
  )
  const library: LocalLibrary | undefined = useMemo(() => {
    if (!data) return
    const versions = data.comparisons
      .flatMap((c, index) => {
        const harness = harnesses.find((p) => p.id === c.instance)
        const project = projects.find((p) => p.id === c.projectId)
        if (!harness || (c.projectId && !project)) return []
        return [
          {
            id: JSON.stringify([c.instance, c.projectId, c.name, index]),
            scope: (project?.name ?? 'Personal marketplace') + ' · ' + harness.name,
            name: c.name,
            cached: c.cached,
            offered: c.offered,
            newer: c.newer
          }
        ]
      })
      .sort((a, b) => Number(b.newer) - Number(a.newer) || a.name.localeCompare(b.name))
    const library: LocalLibrary = { targets: [], items: [], versions, partial: data.partial }
    const files = new Map(data.files.map((file) => [file.id, file]))
    const skillRules = new Map(
      data.files
        .filter((f) => !f.projectId && Object.keys(f.skillRules).length)
        .flatMap((f) => f.instances.map((id) => [id, f.skillRules] as const))
    )
    for (const file of data.files) {
      const readers = harnesses.filter((p) => file.instances.includes(p.id))
      const project = projects.find((p) => p.id === file.projectId)
      if (!readers.length || (file.projectId && !project)) continue
      const change = (edit: Parameters<Source['change']>[0]['edit']) =>
        source.change({ id: file.id, revision: file.revision, edit })
      const target: NativeTarget = {
        id: file.id,
        source: file.source,
        project,
        harnesses: readers,
        add: file.editable ? (name, url) => change({ kind: 'addServer', name, url }) : undefined
      }
      library.targets.push(target)
      for (const item of file.entries) {
        const service = serverDirectory.find((s) => s.id === item.service)
        const label = item.kind === 'mcpServer' ? item.name.replace(/--bb-[0-9a-f]{16}$/, '') : item.name
        const projectPlugin = file.editable && !project && item.kind === 'plugin' && item.name.includes('@')
        const assignments = (): Assignment[] => {
          const links: Assignment[] = []
          for (const dest of library.targets) {
            if (!dest.add || !dest.harnesses.some((p) => file.instances.includes(p.id))) continue
            const config = files.get(dest.id)!
            const apply = (edit: Parameters<Source['change']>[0]['edit']) =>
              source.change({ id: config.id, revision: config.revision, edit })
            if (item.skill && !dest.project) {
              const skill = item.skill
              links.push({
                target: dest,
                setting: config.skillRules[skill.id],
                apply: (enabled) =>
                  apply({ kind: 'skillRule', directory: file.id, name: item.name, revision: skill.revision, enabled })
              })
            } else if (projectPlugin && dest.project) {
              const declaration = config.entries.find((e) => e.kind === 'plugin' && e.name === item.name)
              links.push({
                target: dest,
                setting: declaration?.enabled ?? undefined,
                apply: (enabled) =>
                  apply({
                    kind: 'projectPlugin',
                    profile: file.id,
                    profileRevision: file.revision,
                    name: item.name,
                    enabled
                  })
              })
            }
          }
          return links.sort((a, b) => (a.target.project?.name ?? '').localeCompare(b.target.project?.name ?? ''))
        }
        library.items.push({
          id: JSON.stringify([file.id, item.kind, item.name]),
          name: service && label.toLowerCase() === service.id ? service.name : label,
          service: service?.name,
          excluded: item.skill
            ? file.instances.filter((id) => skillRules.get(id)?.[item.skill!.id] === false)
            : undefined,
          artwork: item.kind === 'mcpServer' ? (service?.name ?? null) : undefined,
          assignments: item.skill || projectPlugin ? assignments : undefined,
          nativeName: item.name,
          kind: names[item.kind],
          target,
          enabled: item.enabled ?? undefined,
          version: item.version ?? undefined,
          setEnabled:
            file.editable && item.enabled !== null
              ? (enabled) =>
                  change({
                    kind: 'setEnabled',
                    extension: item.kind,
                    name: item.name,
                    enabled
                  })
              : undefined
        })
      }
    }
    library.items.sort((a, b) => a.name.localeCompare(b.name))
    return library
  }, [data, source, projects, harnesses])
  return (
    <Extensions
      key={context}
      library={library}
      opening={
        opening?.harness
          ? {
              harness: opening.harness,
              project: projects.find((p) => p.root === opening.folder)?.id ?? 'profile-only',
              query: opening.query ?? '',
              noMatch: opening.noMatch,
              kind: ''
            }
          : undefined
      }
      loading={loading}
      error={error}
      projects={projects}
      harnesses={harnesses}
      refresh={store.refresh}
      onBack={onBack}
      onClose={onClose}
    />
  )
}
