// The Windows frame the app draws (Windows phase, decision 3): the caption buttons over the top row
// that reaches the window's right edge. Design only until the Windows host is connected.
import { useState, type ReactNode } from 'react'
import { SplitWorkspaceDemo } from '@/components/session-tabs/session-panes-demo'
import { ProjectViewSample } from '@/components/session-list/sidebar-samples'
import { SettingsDemo } from '@/components/settings/settings-demo'
import { defineFixture } from '@/fixtures/define-fixture'
import { SessionScreen, settledTurns } from './session-screen-demo'
import { WindowControls, WindowControlsArea, type WindowControlsView } from './window-controls'

const ignore = () => {}

function WindowsFrame({ children, active = true }: { children: ReactNode; active?: boolean }) {
  const [maximized, setMaximized] = useState(false)
  return (
    <div className="relative">
      <WindowControlsArea covered>{children}</WindowControlsArea>
      <WindowControls
        className="absolute top-px right-px"
        view={{ maximized, active }}
        onMinimize={ignore}
        onToggleMaximize={() => setMaximized((value) => !value)}
        onClose={ignore}
      />
    </div>
  )
}

const sidebar = <ProjectViewSample />
const session = { sidebar, timeline: settledTurns, composer: {} }

export const conversation = defineFixture({
  width: 1280,
  render: () => (
    <WindowsFrame>
      <SessionScreen {...session} />
    </WindowsFrame>
  )
})

/** The side panel's row reaches the edge, so it makes the room and the tabs take theirs back. */
export const sidePanel = defineFixture({
  width: 1280,
  render: () => (
    <WindowsFrame>
      <SessionScreen {...session} sidePanel="changes" />
    </WindowsFrame>
  )
})

export const settings = defineFixture({
  width: 1280,
  render: () => (
    <WindowsFrame>
      <SessionScreen {...session} settings={<SettingsDemo />} />
    </WindowsFrame>
  )
})

export const split = defineFixture({
  width: 1280,
  render: () => (
    <WindowsFrame>
      <SessionScreen sidebar={sidebar} center={<SplitWorkspaceDemo />} />
    </WindowsFrame>
  )
})

/** Panes too narrow for the buttons start below them, here in the narrowest window. */
export const splitNarrow = defineFixture({
  width: 800,
  render: () => (
    <WindowsFrame>
      <SessionScreen sidebar={sidebar} center={<SplitWorkspaceDemo />} />
    </WindowsFrame>
  )
})

/** The narrowest window (800 px) with the sidebar hidden, in the background. */
export const narrowInactive = defineFixture({
  width: 800,
  render: () => (
    <WindowsFrame active={false}>
      <SessionScreen {...session} collapsed />
    </WindowsFrame>
  )
})

const states: [string, WindowControlsView][] = [
  ['Window', { maximized: false, active: true }],
  ['Maximized', { maximized: true, active: true }],
  ['In the background', { maximized: false, active: false }],
  ['Pointer on Maximize', { maximized: false, active: true, maximizeState: 'hover' }],
  ['Maximize pressed', { maximized: false, active: true, maximizeState: 'pressed' }]
]

export const buttons = defineFixture({
  width: 480,
  render: () => (
    <div className="flex flex-col gap-3">
      {states.map(([name, view]) => (
        <div key={name} className="relative flex h-bar items-center bg-panel px-3 text-xs text-muted-foreground">
          {name}
          <WindowControls
            className="absolute"
            view={view}
            onMinimize={ignore}
            onToggleMaximize={ignore}
            onClose={ignore}
          />
        </div>
      ))}
    </div>
  )
})
