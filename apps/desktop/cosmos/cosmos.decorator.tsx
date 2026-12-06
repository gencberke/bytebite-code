import { useEffect, type ReactNode } from 'react'
import { useFixtureSelect } from 'react-cosmos/client'
import { TooltipProvider } from '@/components/ui/tooltip'

export default function CosmosDecorator({ children }: { children: ReactNode }) {
  const [theme] = useFixtureSelect('Theme', { options: ['light', 'dark'] })
  const [palette] = useFixtureSelect('Palette', {
    options: ['neutral', 'warm', 'cool', 'midnight', 'forest', 'graphite']
  })
  const [motion] = useFixtureSelect('Motion', { options: ['system', 'full', 'reduced'] })

  useEffect(() => {
    document.documentElement.classList.toggle('dark', theme === 'dark')
    if (palette === 'neutral') delete document.documentElement.dataset.palette
    else document.documentElement.dataset.palette = palette
    if (motion === 'system') delete document.documentElement.dataset.motion
    else document.documentElement.dataset.motion = motion
    return () => {
      document.documentElement.classList.remove('dark')
      delete document.documentElement.dataset.palette
      delete document.documentElement.dataset.motion
    }
  }, [theme, palette, motion])

  return <TooltipProvider>{children}</TooltipProvider>
}
