import type { SkillPillView, SlashItemView, SlashMenuView } from '@/components/composer/composer-view'
import type { CommandCatalog, ProviderCommand, SkillSelection } from '@/generated/contracts'
import { providerDisplayName } from './provider-mapping.ts'

/** Where an entry comes from, on the right of its row; built-in and unknown sources say nothing. */
function sourceLabel(entry: ProviderCommand) {
  if (entry.source === 'project') return 'Project'
  if (entry.source === 'user') return 'User'
  if (entry.source === 'system') return 'System'
  if (entry.source === 'plugin') return entry.plugin?.split('@')[0] ?? 'Plugin'
  return undefined
}

const itemId = (entry: ProviderCommand) =>
  JSON.stringify([entry.kind, entry.name, entry.source, entry.plugin, entry.skillPath])

/** A catalog's rows for the composer. Kept by identity while the catalog is unchanged. */
export function slashItems(catalog: CommandCatalog | undefined): SlashItemView[] {
  return (catalog?.entries ?? []).map((entry) => ({
    id: itemId(entry),
    kind: entry.kind,
    token: `/${entry.name}`,
    label: entry.name,
    description: entry.description ?? undefined,
    scope: sourceLabel(entry),
    hint: entry.argumentHint ?? undefined
  }))
}

/**
 * Why the menu has no rows yet, as one muted line. A list being refreshed, or one that failed to
 * refresh, keeps its earlier rows and says nothing (slash-menu.md, Failure modes). Without a list,
 * an instance that cannot work (removed, unchecked, failing) says why instead of loading forever.
 */
export function slashMenuStatus(
  catalog: CommandCatalog | undefined,
  provider: string,
  unavailable?: string
): string | undefined {
  const name = providerDisplayName(provider)
  if (catalog?.entries.length) return undefined
  const state = catalog?.state
  if (!state) return unavailable ?? 'Loading commands…'
  if (state.kind === 'loading') return 'Loading commands…'
  if (state.kind === 'failed') return `${name} could not list its commands.`
  if (state.kind === 'unsupported') return `${name} does not list commands.`
  if (state.kind === 'unavailable') return state.reason
  return `${name} lists no commands or Skills in this folder.`
}

export function slashMenuView(
  items: SlashItemView[],
  catalog: CommandCatalog | undefined,
  provider: string,
  actions: { onOpen: () => void; onRetry: () => void; onManage?: (query: string, noMatch: boolean) => void },
  /** The provider instance and folder whose list the menu shows. */
  target: { instanceId: string; workspace: string },
  /** Why the instance cannot work now, when it cannot. */
  unavailable?: string
): SlashMenuView {
  const failed = catalog?.state.kind === 'failed' && !catalog.entries.length
  return {
    items,
    status: slashMenuStatus(catalog, provider, unavailable),
    onRetry: failed && !catalog.refreshing ? actions.onRetry : undefined,
    onOpen: actions.onOpen,
    onManage: actions.onManage,
    target: JSON.stringify([target.instanceId, target.workspace])
  }
}

/** The Skill a chosen row names, for the instance and folder whose catalog listed it. */
export function skillSelection(catalog: CommandCatalog, item: SlashItemView): SkillSelection | undefined {
  const entry = catalog.entries.find((candidate) => candidate.kind === 'skill' && itemId(candidate) === item.id)
  if (!entry) return undefined
  return {
    providerInstance: catalog.providerInstance,
    workspace: catalog.workspace,
    name: entry.name,
    path: entry.skillPath,
    source: entry.source,
    userInvocationOnly: entry.userInvocationOnly
  }
}

export function skillPills(skills: SkillSelection[]): SkillPillView[] {
  return skills.map((skill) => ({ id: skill.name, label: skill.name }))
}
