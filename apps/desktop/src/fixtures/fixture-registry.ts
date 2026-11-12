import type { Fixture } from './define-fixture'

export type FixtureModule = Record<string, Fixture>

export type FixtureFile = {
  /** Path under src/ without the `.fixture.tsx` suffix, e.g. `components/ui/button`. */
  id: string
  load: () => Promise<FixtureModule>
}

const modules = import.meta.glob<FixtureModule>('../**/*.fixture.tsx')

export const fixtureFiles: FixtureFile[] = Object.entries(modules)
  .map(([path, load]) => ({
    id: path.replace(/^\.\.\//, '').replace(/\.fixture\.tsx$/, ''),
    load
  }))
  .sort((a, b) => a.id.localeCompare(b.id))
