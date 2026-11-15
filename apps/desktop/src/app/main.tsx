import { StrictMode } from 'react'
import { createRoot } from 'react-dom/client'
import './fonts'
import '@/styles/app.css'
import { TooltipProvider } from '@/components/ui/tooltip'

import { SessionScreen } from '@/screens/session-screen'
import { SessionController } from './session-controller'
import { createRealSessionSource } from '@/real-source/session-source'
import { realPlatform } from '@/real-source/platform-source'
import { createSystemClock } from '@/lib/clock'
import { PresentationClock } from '@/lib/presentation-clock'
import { followAppearance } from './appearance-root'

const source = createRealSessionSource()
const stopAppearance = followAppearance(source.appearance)
const controller = new SessionController(source, realPlatform)
if (import.meta.env.VITE_SPHYRNA_ACCEPTANCE === '1')
  Object.defineProperty(window, '__SPHYRNA_HISTORY_METRICS__', { value: controller.historyDiagnostics })
const clock = createSystemClock()
import.meta.hot?.dispose(() => {
  stopAppearance()
  controller.close()
})

// The first paint already uses the saved theme; the host applies the window's side at startup.
void source.appearance.load().then(() =>
  createRoot(document.getElementById('root')!).render(
    <StrictMode>
      <TooltipProvider>
        <PresentationClock.Provider value={clock}>
          <SessionScreen controller={controller} />
        </PresentationClock.Provider>
      </TooltipProvider>
    </StrictMode>
  )
)
