import type { AppearanceSource } from '@/app-source/appearance-source'
import type { AppearancePreferences } from '@/generated/contracts'

const systemDark = () => window.matchMedia('(prefers-color-scheme: dark)')

/**
 * Puts the appearance on the root element, where the tokens in main.css read it: `.dark` for the
 * mode, `data-palette` for the color theme and `data-motion` for Full or Reduced motion (the
 * motion-safe / motion-reduce variants and `motionReduced()` honor it). In System mode the host
 * leaves the window's theme to the system, so the webview's color-scheme query follows it; System
 * motion likewise leaves it to the system's reduced-motion setting.
 */
export function applyAppearance(root: HTMLElement, value: AppearancePreferences, prefersDark: boolean) {
  root.classList.toggle('dark', value.mode === 'dark' || (value.mode === 'system' && prefersDark))
  if (value.colorTheme === 'neutral') delete root.dataset.palette
  else root.dataset.palette = value.colorTheme
  // Translucent surfaces need an unpainted page behind the shell (main.css, window material).
  if (value.translucentSidebar || value.translucentConversation) root.dataset.windowMaterial = ''
  else delete root.dataset.windowMaterial
  if (value.motion === 'system') delete root.dataset.motion
  else root.dataset.motion = value.motion
}

/** Keeps the root element in step with the source and with the system's light or dark. */
export function followAppearance(source: AppearanceSource, root = document.documentElement) {
  const query = systemDark()
  const apply = () => applyAppearance(root, source.read().draft, query.matches)
  apply()
  const stop = source.subscribe(apply)
  query.addEventListener('change', apply)
  return () => {
    stop()
    query.removeEventListener('change', apply)
  }
}
