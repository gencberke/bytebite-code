import type { ReactNode } from 'react'
import { defineFixture } from '@/fixtures/define-fixture'
import { SettingsDemo } from './settings-demo'

function WindowFrame({ children }: { children: ReactNode }) {
  return <div className="h-150 overflow-hidden rounded-md border">{children}</div>
}

export const appearance = defineFixture({
  width: 1100,
  render: () => (
    <WindowFrame>
      <SettingsDemo pageId="appearance" />
    </WindowFrame>
  )
})

/** A file in the user's scenes folder that the app cannot draw. */
export const sceneProblem = defineFixture({
  width: 1100,
  render: () => (
    <WindowFrame>
      <SettingsDemo pageId="appearance" sceneProblem />
    </WindowFrame>
  )
})

export const sessionView = defineFixture({
  width: 1100,
  render: () => (
    <WindowFrame>
      <SettingsDemo pageId="session-view" />
    </WindowFrame>
  )
})

export const notifications = defineFixture({
  width: 1100,
  render: () => (
    <WindowFrame>
      <SettingsDemo pageId="notifications" />
    </WindowFrame>
  )
})
