import data from './color-themes.json' with { type: 'json' }

/**
 * The three colors a theme is made of, as `#rrggbb`. main.css derives every other tone from them. The
 * sidebar is a step of the background unless the user gives it a color of its own.
 */
export type ThemeColors = { accent: string; background: string; text: string; sidebar: string | null }
export type ColorMode = 'light' | 'dark'
export const colorThemeIds = ['neutral', 'graphite', 'warm', 'cool', 'midnight', 'forest', 'ember', 'orchid'] as const
export type ColorThemeId = (typeof colorThemeIds)[number]
type ColorTheme = { id: string; name: string } & Record<ColorMode, ThemeColors>

const themes: Record<string, ColorTheme> = Object.fromEntries(
  data.themes.map(({ light, dark, ...theme }) => [
    theme.id,
    { ...theme, light: { ...light, sidebar: null }, dark: { ...dark, sidebar: null } }
  ])
)
export const colorTheme = (id: ColorThemeId): ColorTheme => themes[id]!

export const isHexColor = (value: unknown): value is string =>
  typeof value === 'string' && /^#[0-9a-f]{6}$/i.test(value)

const channels = (hex: string) => [1, 3, 5].map((at) => parseInt(hex.slice(at, at + 2), 16) / 255)

function luminance(hex: string) {
  const [r = 0, g = 0, b = 0] = channels(hex).map((c) => (c <= 0.04045 ? c / 12.92 : ((c + 0.055) / 1.055) ** 2.4))
  return 0.2126 * r + 0.7152 * g + 0.0722 * b
}

/** Where white and black stand out equally: 1.05 / (l + 0.05) = (l + 0.05) / 0.05. */
const EVEN = Math.sqrt(1.05 * 0.05) - 0.05

export function contrastRatio(a: string, b: string) {
  const [high = 0, low = 0] = [luminance(a), luminance(b)].sort((x, y) => y - x)
  return (high + 0.05) / (low + 0.05)
}

/** The color a typed or pasted value names: `#rrggbb` or the short `#rgb`, with or without its `#`. */
export function hexColor(typed: string) {
  const digits = typed.trim().replace(/^#/, '').toLowerCase()
  const full = digits.length === 3 ? digits.replace(/./g, '$&$&') : digits
  return isHexColor(`#${full}`) ? `#${full}` : undefined
}

/**
 * The surface's own light or dark, which its text, states and code colors follow: a dark background
 * chosen for light mode needs the light inks.
 */
export const colorTone = (surface: string): ColorMode => (luminance(surface) < EVEN ? 'dark' : 'light')

/** The sidebar as drawn: its own color, or the step from the background that main.css mixes. */
export function sidebarColor({ sidebar, background, text }: ThemeColors) {
  if (sidebar) return sidebar
  const ink = channels(text)
  const mixed = channels(background).map((c, at) => {
    if (colorTone(background) === 'light') return c * 0.96 + ink[at]! * 0.04
    // `color-mix(in oklab, background 74%, black)` scales linear light by the cube.
    const linear = (c <= 0.04045 ? c / 12.92 : ((c + 0.055) / 1.055) ** 2.4) * 0.74 ** 3
    return linear <= 0.0031308 ? linear * 12.92 : 1.055 * linear ** (1 / 2.4) - 0.055
  })
  const hex = mixed.map((c) =>
    Math.round(c * 255)
      .toString(16)
      .padStart(2, '0')
  )
  return `#${hex.join('')}`
}

const inkOn = (surface: string) => {
  const { light, dark } = data.onAccent
  return contrastRatio(surface, light) > contrastRatio(surface, dark) ? light : dark
}

/** The theme's text where it reads on the sidebar's own color, else black or white. */
export const sidebarText = ({ sidebar, text }: ThemeColors) =>
  !sidebar || contrastRatio(text, sidebar) >= 4.5 ? text : inkOn(sidebar)

/** Whether the accent has a hue. A gray one leaves links their usual blue. */
const colorful = (hex: string) => Math.max(...channels(hex)) - Math.min(...channels(hex)) > 0.12

/** What a color or Contrast (0 to 100) changes in main.css. */
function colorTokens(colors: ThemeColors, contrast: number) {
  const { accent, background, text, sidebar } = colors
  const share = contrast / 100
  const tone = colorTone(background)
  // Both start at 4.5:1 on the current row. A light surface gains contrast much faster, so its middle
  // stays near the start and secondary text keeps its distance from titles.
  const quiet = tone === 'dark' ? 58 + 30 * share : 63 + 25 * share ** 3
  // The focus ring must stand out from its surface, and a link must read as text on it; an accent that
  // does neither is for fills only.
  const ringOn = (surface: string, ink: string) => (contrastRatio(accent, surface) >= 3 ? accent : ink)
  const inks = contrastRatio(accent, background) >= 4.5 && colorful(accent)
  return {
    '--theme-accent': accent,
    '--theme-on-accent': inkOn(accent),
    '--theme-background': background,
    '--theme-text': text,
    '--theme-sidebar': sidebar ?? undefined,
    '--theme-sidebar-text': sidebar ? sidebarText(colors) : undefined,
    '--theme-sidebar-ring': sidebar ? ringOn(sidebar, sidebarText(colors)) : undefined,
    '--theme-ring': ringOn(background, text),
    '--theme-link': inks ? accent : undefined,
    '--theme-bubble': colorful(accent) ? `color-mix(in oklab, ${accent} 13%, ${background})` : undefined,
    '--theme-reading-mix': `${88 + 12 * share}%`,
    '--theme-quiet-mix': `${quiet}%`,
    '--theme-quiet-glass-mix': `${Math.max(76, quiet)}%`,
    '--theme-line-mix': tone === 'dark' ? `${5 + 9 * share}%` : `${8 + 12 * share}%`
  }
}

/**
 * Puts the colors on the root element, where main.css reads them: the tokens, `.dark` for a dark
 * background, `data-sidebar-tone` for a sidebar with a color of its own and `data-mode` for the mode
 * the colors belong to.
 */
export function applyColors(root: HTMLElement, colors: ThemeColors, contrast: number, mode: ColorMode) {
  for (const [name, value] of Object.entries(colorTokens(colors, contrast))) {
    if (value === undefined) root.style.removeProperty(name)
    else root.style.setProperty(name, value)
  }
  root.classList.toggle('dark', colorTone(colors.background) === 'dark')
  root.dataset.mode = mode
  if (colors.sidebar) root.dataset.sidebarTone = colorTone(colors.sidebar)
  else delete root.dataset.sidebarTone
  // The scenes read their colors again when this changes.
  root.dataset.theme = [mode, colors.accent, colors.background, colors.text, contrast].join(' ')
}
