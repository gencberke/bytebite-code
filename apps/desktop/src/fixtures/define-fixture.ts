import type { ReactNode } from 'react'

/** One fixed-data state of a component, rendered by the fixture gallery. */
export type Fixture = {
  render: () => ReactNode
  /** Frame width in pixels. Omit to let the content size the frame. */
  width?: number
}

/**
 * Declares a fixture. Each named export of a `*.fixture.tsx` file is one state:
 *
 *   export const pending = defineFixture({ render: () => <RequestCard state="pending" /> })
 */
export function defineFixture(fixture: Fixture): Fixture {
  return fixture
}
