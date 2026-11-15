import type { Fixture } from '@/fixtures/define-fixture'

/** Render a gallery state with the same frame and width as the gallery. */
export function galleryFixture(fixture: Fixture) {
  return function GalleryFixture() {
    return (
      <div
        className="inline-block self-start rounded-xl border bg-background p-4 text-foreground"
        style={fixture.width ? { width: fixture.width } : undefined}
      >
        {fixture.render()}
      </div>
    )
  }
}

/** Pick existing states explicitly so future draft exports do not appear by accident. */
export function galleryFixtures<Module extends Record<string, Fixture>>(
  fixtures: Module,
  states: readonly (keyof Module & string)[]
) {
  const result: Record<string, ReturnType<typeof galleryFixture>> = {}
  for (const state of states) {
    const fixture = fixtures[state]
    if (!fixture) throw new Error(`Missing gallery fixture: ${state}`)
    const label = state
      .replace(/([a-z0-9])([A-Z])/g, (_, previous: string, next: string) => `${previous} ${next.toLowerCase()}`)
      .replace(/^./, (first) => first.toUpperCase())
    if (Object.hasOwn(result, label)) throw new Error(`Duplicate Cosmos fixture name: ${label}`)
    result[label] = galleryFixture(fixture)
  }
  return result
}
