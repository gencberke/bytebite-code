import type { AppearanceSource } from '@/app-source/appearance-source'
import type { AppearancePreferences } from '@/generated/contracts'
import { applyColors, colorTheme } from '../lib/color-theme.ts'

const systemDark = () => window.matchMedia('(prefers-color-scheme: dark)')

/**
 * Puts the appearance on the root element, where the tokens in main.css read it: the mode's colors, the
 * theme's or the user's own (`applyColors`), and `data-motion` for Full or
 * Reduced motion (the motion-safe / motion-reduce variants and `motionReduced()` honor it), and each
 * area's font and type size. In System mode the host
 * leaves the window's theme to the system, so the webview's color-scheme query follows it; System
 * motion likewise leaves it to the system's reduced-motion setting.
 */
export function applyAppearance(root: HTMLElement, value: AppearancePreferences, prefersDark: boolean) {
  const mode = value.mode === 'system' ? (prefersDark ? 'dark' : 'light') : value.mode
  applyColors(root, value[`${mode}Colors`] ?? colorTheme(value.colorTheme)[mode], value.contrast, mode)
  if (value.providerColors) delete root.dataset.providerColors
  else root.dataset.providerColors = 'off'
  // Translucent surfaces need an unpainted page behind them (main.css, window material). Every
  // surface reads it from the root, so Settings follows it as the shell does (D-59).
  if (value.translucency === 'off') delete root.dataset.windowMaterial
  else root.dataset.windowMaterial = value.translucency
  if (value.motion === 'system') delete root.dataset.motion
  else root.dataset.motion = value.motion
  // Every text size derives from these three (main.css, Typography).
  if (value.font === 'system') delete root.dataset.font
  else root.dataset.font = value.font
  root.dataset.conversationFont = value.conversationFont
  if (value.codeFont === 'system') delete root.dataset.codeFont
  else root.dataset.codeFont = value.codeFont
  root.style.setProperty('--ui-font-size', `${value.uiFontSize}px`)
  root.style.setProperty('--conversation-font-size', `${value.conversationFontSize}px`)
  root.style.setProperty('--code-font-size', `${value.codeFontSize}px`)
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
