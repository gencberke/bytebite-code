import { useMemo, useSyncExternalStore } from 'react'
import type { SessionController } from '@/app/session-controller'
import type { SessionSource } from '@/app-source/session-source'
import type { ProviderState } from '@/app-source/provider-source'
import { extensionInventory } from '@/app/extension-inventory'
import type { ExtensionKind, PluginChange } from '@/generated/contracts'
import { serverDirectory } from '@/components/extensions/server-directory'
import type { Assignment, LocalLibrary, NativeTarget, Marketplace } from '@/components/extensions/extension-view'
import { providerDisplayName, providerMark } from './provider-mapping'

const names = { plugin: 'Plugin', mcpServer: 'MCP server', skill: 'Skill' } as const satisfies Record<
  ExtensionKind,
  string
>
type Source = NonNullable<SessionSource['extensions']>

/** Codex names a Skill's file in its settings. Claude Code and OpenCode use the Skill's name. */
function skillRule(rules: Record<string, boolean | undefined>, id: string, name: string) {
  return rules[id] ?? rules['name:' + name] ?? rules['name:*']
}

/** Reads the local sources once for the surface that shows them. */
export function useExtensionLibrary(controller: SessionController, source: Source, providers?: ProviderState) {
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
    const markets = data.markets.flatMap<Marketplace>(({ instance, market, binding }) => {
      const harness = harnesses.find((p) => p.id === instance)
      if (!harness) return []
      const call = (change: PluginChange | null, signal?: AbortSignal) =>
        source.marketplace({ instance, binding, change }, signal)
      const install = async (selector: string) => {
        await call({ selector, revision: null, action: 'install' })
      }
      const labels = { install: 'Install', update: 'Check & update', enable: 'Enable', disable: 'Disable' }
      return [
        {
          id: instance,
          name: harness.name,
          provider: harness.provider,
          packages: market === 'openCode',
          direct:
            market === 'antigravity'
              ? {
                  example: 'firebase@antigravity-plugins-official',
                  install
                }
              : market === 'openCode'
                ? {
                    example: 'package-name@1.2.3',
                    install
                  }
                : undefined,
          list: async (signal) =>
            (await call(null, signal)).map(({ selector, version, origin, revision, installed, actions }) => ({
              selector,
              version,
              origin,
              installed,
              actions: actions.map((action) => ({
                label: labels[action],
                run: async () => {
                  await call({ selector, revision, action })
                }
              }))
            }))
        }
      ]
    })
    const library: LocalLibrary = { targets: [], items: [], versions, markets, partial: data.partial }
    const files = new Map(data.files.map((file) => [file.id, file]))
    const rejections = new Map(
      data.files
        .filter((f) => f.writer === 'projectPlugins' && f.projectId)
        .map((f) => [f.projectId, new Set(f.entries.filter((e) => e.kind === 'mcpServer').map((e) => e.name))])
    )
    const skillRules = new Map(
      data.files
        .filter((f) => !f.projectId && f.skillRules)
        .flatMap((f) => f.instances.map((id) => [id, f.skillRules!] as const))
    )
    for (const file of data.files) {
      const readers = harnesses.filter((p) => file.instances.includes(p.id))
      const project = projects.find((p) => p.id === file.projectId)
      if ((!readers.length && !file.library) || (file.projectId && !project)) continue
      const change = (edit: Parameters<Source['change']>[0]['edit'], proposal?: string) =>
        source.change({ id: file.id, revision: file.revision, edit, ...(proposal ? { proposal } : {}) })
      const signsIn = file.instances.find((id) => data.signIn.includes(id))
      const target: NativeTarget = {
        id: file.id,
        source: file.source,
        project,
        harnesses: readers,
        approval: file.writer === 'projectServers',
        owners: file.owners,
        link:
          file.writer === 'skills' && !file.projectId ? (from) => change({ kind: 'linkSkill', ...from }) : undefined,
        skillRule:
          file.skillRules && !file.projectId
            ? {
                byName: file.writer !== 'codex',
                setting: (skill) => skillRule(file.skillRules!, skill.file, skill.name),
                apply: (from, enabled) => change({ kind: 'skillRule', ...from, enabled })
              }
            : undefined,
        add:
          file.writer === 'codex' ||
          file.writer === 'servers' ||
          file.writer === 'projectServers' ||
          file.writer === 'userServers'
            ? (server, proposal) =>
                change(
                  'url' in server
                    ? { kind: 'addServer', name: server.name, url: server.url, enabled: true }
                    : { kind: 'copyServer', ...server.from, name: server.name, enabled: true },
                  proposal
                )
            : undefined
      }
      library.targets.push(target)
      for (const item of file.entries) {
        if (file.writer === 'projectPlugins' && item.kind === 'mcpServer') continue
        const service = serverDirectory.find((s) => s.id === item.service)
        const label = item.kind === 'mcpServer' ? item.name.replace(/--bb-[0-9a-f]{16}$/, '') : item.name
        const projectPlugin =
          (file.writer === 'codex' || file.writer === 'profilePlugins') &&
          !project &&
          item.kind === 'plugin' &&
          item.enabled !== null &&
          item.name.includes('@')
        const approval = file.writer === 'projectServers' && item.kind === 'mcpServer'
        const blocked = approval && rejections.get(file.projectId)?.has(item.name)
        const assignments = (): Assignment[] => {
          const links: Assignment[] = []
          for (const dest of library.targets) {
            if (!dest.harnesses.some((p) => file.instances.includes(p.id))) continue
            const config = files.get(dest.id)!
            const apply = (edit: Parameters<Source['change']>[0]['edit']) =>
              source.change({ id: config.id, revision: config.revision, edit })
            if (approval && config.writer === 'projectPlugins' && project && config.projectId === project.id) {
              links.push({
                target: dest,
                rejection: true,
                setting: blocked ? false : undefined,
                apply: (enabled) =>
                  apply({
                    kind: 'blockServer',
                    declaration: file.id,
                    sourceRevision: file.revision,
                    name: item.name,
                    blocked: enabled === false
                  })
              })
            } else if (item.skill && !dest.project && config.skillRules) {
              const skill = item.skill
              links.push({
                target: dest,
                setting: skillRule(config.skillRules, skill.id, item.name),
                apply: (enabled) =>
                  apply({ kind: 'skillRule', directory: file.id, name: item.name, revision: skill.revision, enabled })
              })
            } else if (
              projectPlugin &&
              dest.project &&
              (config.writer === 'codex' || config.writer === 'projectPlugins')
            ) {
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
          excluded: blocked
            ? file.instances
            : item.skill
              ? file.instances.filter((id) => skillRule(skillRules.get(id) ?? {}, item.skill!.id, item.name) === false)
              : undefined,
          artwork: item.kind === 'mcpServer' ? (service?.name ?? null) : undefined,
          assignments: item.skill || projectPlugin || approval ? assignments : undefined,
          nativeName: item.name,
          kind: names[item.kind],
          target,
          enabled: item.enabled ?? undefined,
          version: item.version ?? undefined,
          skill: item.skill
            ? {
                folder: item.skill.origin,
                file: item.skill.id,
                from: { directory: file.id, name: item.name, revision: item.skill.revision },
                unlink:
                  item.skill.linked && file.writer === 'skills'
                    ? () => change({ kind: 'unlinkSkill', name: item.name, revision: item.skill!.revision })
                    : undefined
              }
            : undefined,
          endpoint: item.endpoint ?? undefined,
          addedBy:
            item.kind === 'mcpServer' && data.addedBy[item.name]
              ? {
                  agent: providerDisplayName(data.addedBy[item.name]!.provider),
                  session: data.addedBy[item.name]!.session
                }
              : undefined,
          origin:
            item.endpoint && item.plain
              ? { declaration: file.id, sourceRevision: file.revision, server: item.name }
              : undefined,
          remove:
            item.kind === 'mcpServer' && target.add
              ? () => change({ kind: 'removeServer', name: item.name })
              : item.skill && file.library
                ? () => change({ kind: 'removeSkill', name: item.name, revision: item.skill!.revision })
                : undefined,
          signIn:
            signsIn && !project && item.kind === 'mcpServer' && item.endpoint
              ? (signal) => source.signIn({ instance: signsIn, id: file.id, name: item.name }, signal)
              : undefined,
          setEnabled:
            file.writer &&
            item.enabled !== null &&
            !(project && readers.length > 1 && item.kind === 'plugin' && !item.enabled)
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
  return { library, loading, error, refresh: store.refresh, projects, harnesses, context }
}
