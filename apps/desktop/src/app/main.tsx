import { StrictMode } from 'react'
import { createRoot } from 'react-dom/client'
import './fonts'
import '@/styles/main.css'
import { TooltipProvider } from '@/components/ui/tooltip'

import { SessionScreen } from '@/screens/session-screen'

createRoot(document.getElementById('root')!).render(
  <StrictMode>
    <TooltipProvider>
      <SessionScreen />
    </TooltipProvider>
  </StrictMode>
)
