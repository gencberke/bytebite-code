// GEN-310. Render the same named fixtures in place for quick, same-size comparisons.
import { useState, useSyncExternalStore } from 'react'
import { defineFixture, type Fixture } from '@/fixtures/define-fixture'
import { Button } from '@/components/ui/button'
import {
  ComposerComparison,
  composerStates,
  type ComposerState,
  type ComposerDesign
} from '@/components/composer/conversation-demo'
import * as chat from '@/components/composer/conversation-directions.fixture'
import * as archive from '@/components/session-list/archive-directions.fixture'
import * as panel from '@/components/side-panel/panel-directions.fixture'
import * as settings from '@/components/settings/settings-directions.fixture'
import * as usage from '@/components/usage/usage-directions.fixture'
import { CompactPreview } from './session-screen-demo'

type SceneView =
  { composer: true } | { preview: Fixture; label?: string; current?: Fixture } | { panel: Fixture; glass: Fixture }
const scenes = {
  Composer: { composer: true },
  Question: { preview: chat.layeredQuestion, label: 'B', current: chat.currentQuestion },
  Approval: { preview: chat.layeredApproval, label: 'B', current: chat.currentApproval },
  Queue: { preview: chat.layeredQueue, label: 'B', current: chat.currentQueue },
  Working: { preview: chat.integratedClear },
  Completed: { preview: chat.integratedComplete },
  Summary: { panel: panel.selectedSummary, glass: panel.glassSummary },
  'New tab': { panel: panel.selectedNewTab, glass: panel.glassNewTab },
  Changes: { panel: panel.selectedChanges, glass: panel.glassChanges },
  Archived: { preview: archive.anchoredCards },
  Usage: { preview: usage.lowest, label: 'C', current: usage.current },
  Settings: { preview: settings.generalQuiet, label: 'A', current: settings.generalCurrent }
} satisfies Record<string, SceneView>
type Scene = keyof typeof scenes
const narrow = window.matchMedia('(max-width: 960px)')
function subscribe(notify: () => void) {
  narrow.addEventListener('change', notify)
  return () => narrow.removeEventListener('change', notify)
}
function DesignComparison() {
  const [scene, setScene] = useState<Scene>('Composer')
  const [design, setDesign] = useState<ComposerDesign>('A')
  const [sample, setSample] = useState<ComposerState>('Empty')
  const [current, setCurrent] = useState(false)
  const view: SceneView = scenes[scene]
  const [glass, setGlass] = useState(false)
  const compact = useSyncExternalStore(subscribe, () => narrow.matches)
  return (
    <div className="flex h-dvh w-screen max-w-full flex-col gap-2 bg-background p-2 text-foreground">
      <div className="flex flex-wrap items-center gap-1">
        {(Object.keys(scenes) as Scene[]).map((key) => (
          <Button
            size="xs"
            variant="ghost"
            key={key}
            aria-pressed={scene === key}
            onClick={() => {
              setScene(key)
              setCurrent(false)
            }}
          >
            {key}
          </Button>
        ))}
        <div className="ml-auto flex gap-1">
          {'panel' in view && (
            <Button size="sm" variant="ghost" aria-pressed={glass} onClick={() => setGlass(!glass)}>
              Transparency
            </Button>
          )}
          {'current' in view &&
            view.current &&
            [true, false].map((baseline) => (
              <Button
                key={String(baseline)}
                size="sm"
                variant={current === baseline ? 'default' : 'secondary'}
                aria-pressed={current === baseline}
                onClick={() => setCurrent(baseline)}
              >
                {baseline ? 'Current' : view.label}
              </Button>
            ))}
        </div>
      </div>
      {'composer' in view && (
        <div className="flex flex-wrap items-center gap-1">
          {composerStates.map((state) => (
            <Button
              key={state}
              size="xs"
              variant="ghost"
              aria-pressed={sample === state}
              onClick={() => setSample(state)}
            >
              {state}
            </Button>
          ))}
          <div className="ml-auto flex gap-1">
            {(['Current', 'A', 'B'] as const).map((choice) => (
              <Button
                key={choice}
                size="sm"
                variant={choice === design ? 'default' : 'secondary'}
                aria-pressed={choice === design}
                onClick={() => setDesign(choice)}
              >
                {choice}
              </Button>
            ))}
          </div>
        </div>
      )}
      <div key={scene + current + compact} className="min-h-0 flex-1 overflow-auto [&>div]:h-full">
        <CompactPreview.Provider value={compact && scene !== 'Archived'}>
          {'composer' in view ? (
            <ComposerComparison design={design} sample={sample} />
          ) : 'panel' in view ? (
            (glass ? view.glass : view.panel).render()
          ) : (
            (current && view.current ? view.current : view.preview).render()
          )}
        </CompactPreview.Provider>
      </div>
    </div>
  )
}
export const compare = defineFixture({ render: () => <DesignComparison /> })
