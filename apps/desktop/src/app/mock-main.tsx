import { StrictMode, useState } from 'react'
import { createRoot } from 'react-dom/client'
import './fonts'
import '@/styles/main.css'
import { TooltipProvider } from '@/components/ui/tooltip'
import { SessionScreen } from '@/screens/session-screen'
import { PresentationClock } from '@/lib/presentation-clock'
import { SessionController } from './session-controller'
import { MockWorld, type MockProfile, type PilotStage } from '@/mock/mock-world'
import { createMockSessionSource } from '@/mock/session-source'
import { MockDevelopmentPanel, MockClosedWindow } from '@/mock/development-panel'

const root = createRoot(document.getElementById('root')!)
let runId = 0
let current: { controller: SessionController; world: MockWorld } | undefined
let rendererId = 0
function mount(world: MockWorld, selected?: string) {
  const controller = new SessionController(createMockSessionSource(world), {
    chooseWorkspace: async () => `/mock/projects/project-${world.id()}`,
    quit: async () => reset('launch', world.profile)
  })
  current = { controller, world }
  if (selected) void controller.select(selected)
  const render = ++rendererId
  const reload = (restart = false) => {
    const selected = controller.read().selected
    controller.close()
    if (restart) world.simulateRestart()
    mount(world, selected)
  }
  root.render(
    <StrictMode>
      <TooltipProvider>
        <PresentationClock.Provider value={world.clock}>
          <MockApplication key={render} controller={controller} world={world} reload={reload} />
        </PresentationClock.Provider>
      </TooltipProvider>
    </StrictMode>
  )
}
function MockApplication({
  controller,
  world,
  reload
}: {
  controller: SessionController
  world: MockWorld
  reload(restart?: boolean): void
}) {
  const [windowClosed, setWindowClosed] = useState(false)
  return (
    <>
      {windowClosed ? (
        <MockClosedWindow
          onReopen={() => {
            world.simulateWindowOpen()
            setWindowClosed(false)
          }}
        />
      ) : (
        <SessionScreen controller={controller} />
      )}
      <MockDevelopmentPanel
        controller={controller}
        world={world}
        reset={reset}
        reload={reload}
        closeWindow={
          world.settings
            ? () => {
                world.simulateWindowClose()
                setWindowClosed(true)
              }
            : undefined
        }
      />
    </>
  )
}
function reset(stage: PilotStage, profile: MockProfile) {
  current?.controller.close()
  current?.world.close()
  const world = new MockWorld(++runId, profile, scenario)
  const selected = world.seed(stage)
  const url = new URL(location.href)
  url.searchParams.set('scenario', scenario)
  url.searchParams.set('stage', stage)
  url.searchParams.set('profile', profile)
  history.replaceState(null, '', url)
  document.documentElement.classList.toggle('dark', url.searchParams.get('theme') === 'dark')
  document.documentElement.dataset.motion = url.searchParams.get('motion') ?? 'system'
  if (url.searchParams.get('autoplay') !== '0') world.clock.play()
  if (url.searchParams.get('checks') !== 'ready') world.providers?.checkAll()
  mount(world, selected)
}
const parameters = new URLSearchParams(location.search)
const scenario = parameters.get('scenario') === 'pilot' ? 'pilot' : 'm1'
const stage = parameters.get('stage')
const profile = parameters.get('profile')
reset(
  stage === 'working' || stage === 'approval' || stage === 'settled' || stage === 'question' || stage === 'finalizing'
    ? stage
    : 'launch',
  profile === 'unavailable' || profile === 'failure' ? profile : 'ready'
)
import.meta.hot?.dispose(() => {
  current?.controller.close()
  current?.world.close()
})
