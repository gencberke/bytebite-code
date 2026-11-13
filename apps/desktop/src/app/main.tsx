import { StrictMode } from 'react'
import { createRoot } from 'react-dom/client'
import './fonts'
import '@/styles/main.css'
import { TooltipProvider } from '@/components/ui/tooltip'

import { SessionScreen } from '@/screens/session-screen'
import { SessionController } from './session-controller'
import { createRealSessionSource } from '@/real-source/session-source'
import { realPlatform } from '@/real-source/platform-source'
import { createSystemClock } from '@/lib/clock'
import { PresentationClock } from '@/lib/presentation-clock'

const controller = new SessionController(createRealSessionSource(), realPlatform)
const clock = createSystemClock()
import.meta.hot?.dispose(() => controller.close())

createRoot(document.getElementById('root')!).render(
  <StrictMode>
    <TooltipProvider>
      <PresentationClock.Provider value={clock}>
        <SessionScreen controller={controller} />
      </PresentationClock.Provider>
    </TooltipProvider>
  </StrictMode>
)
