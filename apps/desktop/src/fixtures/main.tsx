import { StrictMode } from 'react'
import { createRoot } from 'react-dom/client'
import '@/app/fonts'
import '@/styles/app.css'
import { TooltipProvider } from '@/components/ui/tooltip'
import { FixtureGallery } from './fixture-gallery'

createRoot(document.getElementById('root')!).render(
  <StrictMode>
    <TooltipProvider>
      <FixtureGallery />
    </TooltipProvider>
  </StrictMode>
)
