import { useEffect, type ReactNode } from 'react'
import { useFixtureSelect } from 'react-cosmos/client'
import { TooltipProvider } from '@/components/ui/tooltip'
import { applyColors, colorTheme, colorThemeIds } from '@/lib/color-theme'

export default function CosmosDecorator({ children }: { children: ReactNode }) {
  const [theme] = useFixtureSelect('Theme', { options: ['light', 'dark'] })
  const [palette] = useFixtureSelect('Palette', {
    options: [...colorThemeIds]
  })
  const [motion] = useFixtureSelect('Motion', { options: ['system', 'full', 'reduced'] })

  useEffect(() => {
    document.documentElement.classList.toggle('dark', theme === 'dark')
    applyColors(document.documentElement, colorTheme(palette)[theme], 50, theme)
    if (motion === 'system') delete document.documentElement.dataset.motion
    else document.documentElement.dataset.motion = motion
    return () => {
      document.documentElement.classList.remove('dark')
      document.documentElement.removeAttribute('style')
      delete document.documentElement.dataset.motion
    }
  }, [theme, palette, motion])

  return <TooltipProvider>{children}</TooltipProvider>
}
