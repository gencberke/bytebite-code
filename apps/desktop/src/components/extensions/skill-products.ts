import type { InstalledExtension, NativeTarget } from './extension-view'
import { joined } from './server-products'

/** One Skill folder, whichever harnesses read it directly or through a link. */
export type SkillProduct = { id: string; name: string; kind: 'Skill'; entries: InstalledExtension[] }

export type SkillAccess = {
  harness: NativeTarget['harnesses'][number]
  on: boolean
  note: string
  /** Undefined when the harness offers no way to change this. */
  change?: () => Promise<void>
}

/** Project folders keep their own Skills. */
export function sharedSkill(item: InstalledExtension) {
  return !!item.skill && !item.target.project
}

export function skillProducts(items: InstalledExtension[]): SkillProduct[] {
  const products = new Map<string, SkillProduct>()
  for (const item of items) {
    if (!sharedSkill(item)) continue
    const id = 'skill:' + item.skill!.folder
    const product = products.get(id) ?? { id, name: item.name, kind: 'Skill', entries: [] }
    product.entries.push(item)
    products.set(id, product)
  }
  return [...products.values()]
}

const reads = (item: InstalledExtension, id: string) => item.target.harnesses.some((p) => p.id === id)

export function usesSkill(product: SkillProduct, harness: string) {
  return product.entries.some((item) => reads(item, harness) && !item.excluded?.includes(harness))
}

/** What each harness does with this Skill, and the least change that switches it. */
export function skillAccess(product: SkillProduct, targets: NativeTarget[]): SkillAccess[] {
  const homes = targets.filter((target) => target.link)
  const harnesses = new Map(
    [
      ...homes.flatMap((home) => home.harnesses.filter((p) => home.owners?.includes(p.id))),
      ...product.entries.flatMap((item) => item.target.harnesses)
    ].map((p) => [p.id, p])
  )
  return [...harnesses.values()]
    .sort((a, b) => a.name.localeCompare(b.name))
    .map((harness) => {
      const entries = product.entries.filter((item) => reads(item, harness.id))
      const rule = entries
        .flatMap((item) => item.assignments?.() ?? [])
        .find(({ target }) => !target.project && target.harnesses.some((p) => p.id === harness.id))
      const places = joined([
        ...new Set(
          entries.map(({ target }) =>
            target.owners?.includes(harness.id) ? 'its own Skill folder' : '~/' + target.source
          )
        )
      ])
      if (usesSkill(product, harness.id)) {
        // A link other harnesses also read stays. The harness's own setting hides the Skill then.
        const own = entries.every((item) => item.skill!.unlink && item.target.harnesses.length === 1)
        return {
          harness,
          on: true,
          note: own || rule ? (own ? 'Linked in ' : 'Reads ') + places : harness.name + ' always reads ' + places,
          change: own ? entries[0]!.skill!.unlink : rule ? () => rule.apply(false) : undefined
        }
      }
      if (entries.length)
        return {
          harness,
          on: false,
          note: 'Off in ' + (rule?.target.source ?? harness.name),
          change: rule && (() => rule.apply(null))
        }
      const home = homes.find((target) => target.owners?.includes(harness.id))
      const others = home?.harnesses.filter((p) => p.id !== harness.id) ?? []
      return {
        harness,
        on: false,
        note: others.length
          ? 'Not added. ' + joined(others.map((p) => p.name)) + ' reads this folder too'
          : 'Not added',
        change: home && (() => home.link!(product.entries[0]!.skill!.from))
      }
    })
}
