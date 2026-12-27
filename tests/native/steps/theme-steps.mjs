import colorThemes from '../../../apps/desktop/src/lib/color-themes.json' with { type: 'json' }

/** Draws the page in a color theme without saving it. */
export const recolor = (browser, id) =>
  browser.execute(
    (theme) => {
      const { classList, style } = document.documentElement
      const colors = classList.contains('dark') ? theme.dark : theme.light
      for (const name of ['accent', 'background', 'text']) style.setProperty(`--theme-${name}`, colors[name])
    },
    colorThemes.themes.find((theme) => theme.id === id)
  )
