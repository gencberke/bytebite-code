import type { AppearanceSource } from '@/app-source/appearance-source'
import type { AppearancePreferences } from '@/generated/contracts'
import type { WindowFrame } from './window-frame'

const systemDark = () => window.matchMedia('(prefers-color-scheme: dark)')

/**
 * Puts the appearance on the root element, where the tokens in main.css read it: `.dark` for the
 * mode, `data-palette` for the color theme and `data-motion` for Full or Reduced motion (the
 * motion-safe / motion-reduce variants and `motionReduced()` honor it), `data-font` and the two
 * type sizes. In System mode the host
 * leaves the window's theme to the system, so the webview's color-scheme query follows it; System
 * motion likewise leaves it to the system's reduced-motion setting. The floating frame is marked
 * there too (`data-frame`), so menus, popovers and dialogs that portal to the body take its tokens.
 */
export function applyAppearance(
  root: HTMLElement,
  value: AppearancePreferences,
  prefersDark: boolean,
  frame: WindowFrame = 'classic'
) {
  if (frame === 'floating') root.dataset.frame = 'floating'
  root.classList.toggle('dark', value.mode === 'dark' || (value.mode === 'system' && prefersDark))
  if (value.colorTheme === 'neutral') delete root.dataset.palette
  else root.dataset.palette = value.colorTheme
  if (value.contrast === 'standard') delete root.dataset.contrast
  else root.dataset.contrast = value.contrast
  // Translucent surfaces need an unpainted page behind them (main.css, window material). Every
  // surface reads it from the root, so Settings follows it as the shell does (D-59). The floating
  // frame's backdrop is opaque and hides Transparency, so it keeps no window material (GEN-290).
  if (value.translucency === 'off' || frame === 'floating') delete root.dataset.windowMaterial
  else root.dataset.windowMaterial = value.translucency
  if (value.motion === 'system') delete root.dataset.motion
  else root.dataset.motion = value.motion
  // Every text size derives from these two (main.css, Typography; D-59).
  if (value.font === 'system') delete root.dataset.font
  else root.dataset.font = value.font
  root.style.setProperty('--ui-font-size', `${value.uiFontSize}px`)
  root.style.setProperty('--code-font-size', `${value.codeFontSize}px`)
}

/** Keeps the root element in step with the source and with the system's light or dark. */
export function followAppearance(
  source: AppearanceSource,
  root = document.documentElement,
  frame: WindowFrame = 'classic'
) {
  const query = systemDark()
  const apply = () => applyAppearance(root, source.read().draft, query.matches, frame)
  apply()
  const stop = source.subscribe(apply)
  query.addEventListener('change', apply)
  return () => {
    stop()
    query.removeEventListener('change', apply)
  }
}
