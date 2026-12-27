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
export function skillAccess(product: SkillProduct, targets: NativeTarget[], namesake = false): SkillAccess[] {
  const homes = targets.filter((target) => target.link)
  const harnesses = new Map(
    [
      ...homes.flatMap((home) => home.harnesses.filter((p) => home.owners?.includes(p.id))),
      ...product.entries.flatMap((item) => item.target.harnesses)
    ].map((p) => [p.id, p])
  )
  const { from, file } = product.entries[0]!.skill!
  const ruleOf = (id: string) =>
    targets.find((target) => target.skillRule && target.harnesses.some((p) => p.id === id))?.skillRule
  const isOff = (id: string) => ruleOf(id)?.setting({ file, name: from.name }) === false
  // A rule that turns every Skill off needs an exception. Otherwise no setting is needed.
  const cleared = (id: string) => (ruleOf(id)?.setting({ file: '', name: '*' }) === false ? true : null)
  const place = ({ target }: InstalledExtension, id: string) => {
    if (target.owners?.includes(id)) return 'its own Skill folder'
    const owner = target.harnesses.find((p) => target.owners?.includes(p.id))
    return owner ? owner.name + '’s Skill folder' : '~/' + target.source
  }
  return [...harnesses.values()]
    .sort((a, b) => a.name.localeCompare(b.name))
    .map((harness) => {
      const entries = product.entries.filter((item) => reads(item, harness.id))
      const rule = entries
        .flatMap((item) => item.assignments?.() ?? [])
        .find(({ target }) => !target.project && target.harnesses.some((p) => p.id === harness.id))
      const places = joined([...new Set(entries.map((item) => place(item, harness.id)))])
      const shared = namesake && ruleOf(harness.id)?.byName ? '. This also applies to other Skills with this name' : ''
      if (usesSkill(product, harness.id)) {
        const others = (item: InstalledExtension) => item.target.harnesses.filter((p) => p.id !== harness.id)
        // A link stays while another harness uses it. The harness's own setting hides the Skill then.
        // The last link stays too. Without it the app could not show the Skill or turn it on again.
        const last = product.entries.length === entries.length
        const own =
          !last &&
          entries.every((item) => item.skill!.unlink && others(item).every((p) => item.excluded?.includes(p.id)))
        const unlink = async () => {
          for (const item of entries) await item.skill!.unlink!()
          // Without the link, a setting that kept another harness off would only block a later choice.
          if (namesake) return
          for (const p of entries.flatMap(others))
            if (product.entries.every((item) => entries.includes(item) || !reads(item, p.id)))
              await ruleOf(p.id)?.apply(from, null)
        }
        return {
          harness,
          on: true,
          note: own
            ? 'Linked in ' + places
            : rule
              ? 'Reads ' + places + shared
              : last && entries.every((item) => item.skill!.unlink)
                ? 'Linked only here. Remove the link in ' + harness.name + '’s Skill folder to turn it off'
                : 'Always on. ' + harness.name + ' has no setting to turn this off',
          change: own ? unlink : rule ? () => rule.apply(false) : undefined
        }
      }
      if (entries.length)
        return {
          harness,
          on: false,
          note: 'Off in ' + (rule?.target.source ?? harness.name) + shared,
          change: rule && (() => rule.apply(cleared(harness.id)))
        }
      const home = homes.find((target) => target.owners?.includes(harness.id))
      const others = home?.harnesses.filter((p) => p.id !== harness.id && !usesSkill(product, p.id)) ?? []
      const forced = others.filter((p) => !ruleOf(p.id))
      return {
        harness,
        on: false,
        note: forced.length
          ? 'Not added. Turning this on also turns it on in ' + joined(forced.map((p) => p.name))
          : 'Not added',
        change:
          home &&
          (async () => {
            // Others that read this folder are turned off first, so the link never reaches them.
            for (const p of others) if (!isOff(p.id)) await ruleOf(p.id)?.apply(from, false)
            if (isOff(harness.id)) await ruleOf(harness.id)!.apply(from, cleared(harness.id))
            await home.link!(from)
          })
      }
    })
}

/** Where the one folder is, in words. */
export function skillPlace(product: SkillProduct) {
  const stored = product.entries.find((item) => item.remove)
  if (stored) return stored.skill!.unlink ? 'Your own folder, linked from the ByteBite library' : 'ByteBite library'
  const item = product.entries.find((entry) => !entry.skill!.unlink)
  if (!item) return 'A folder outside the harnesses'
  const owner = item.target.harnesses.find((p) => item.target.owners?.includes(p.id))
  return owner ? owner.name + '’s Skill folder' : '~/' + item.target.source
}
