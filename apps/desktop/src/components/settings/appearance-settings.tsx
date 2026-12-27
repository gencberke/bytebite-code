import { useId, useState, useSyncExternalStore, type ReactNode } from 'react'
import { Button } from '@/components/ui/button'
import {
  DropdownMenu,
  DropdownMenuContent,
  DropdownMenuRadioGroup,
  DropdownMenuRadioItem,
  DropdownMenuTrigger
} from '@/components/ui/dropdown-menu'
import { IconButton } from '@/components/ui/icon-button'
import { MinusIcon, PlusIcon, WarningIcon } from '@/components/ui/icons'
import { Input } from '@/components/ui/input'
import { SelectButton } from '@/components/ui/select-button'
import { Slider } from '@/components/ui/slider'
import { ToggleGroup, ToggleGroupItem } from '@/components/ui/toggle-group'
import {
  colorTheme,
  colorThemeIds,
  contrastRatio,
  hexColor,
  sidebarColor,
  sidebarText,
  type ColorMode,
  type ThemeColors
} from '@/lib/color-theme'
import { fontSizes } from '@/lib/font-sizes'
import { usesAppFrame } from '@/lib/desktop-platform'
import { AppPicture } from './app-picture'
import { drawnScene } from './scene-settings'
import { ChoiceRow, SettingsGroup, SettingsRow, SwitchRow } from './settings-rows'
import type { AppearanceSettingsValue, OwnScenesView, TranslucencySetting } from './settings-sections'

/** Windows and Linux offer no 10% or 30% (D-66); main.css paints a saved one as the next level up. */
function sharpTranslucency(value: TranslucencySetting) {
  if (value === 'min') return 'low'
  return value === 'mediumLow' ? 'medium' : value
}

const watchMode = (listener: () => void) => {
  const watch = new MutationObserver(listener)
  watch.observe(document.documentElement, { attributeFilter: ['class', 'data-mode'] })
  return () => watch.disconnect()
}
/** Light or dark as the window shows it now, which System leaves to the system. */
const useShownMode = (): ColorMode =>
  useSyncExternalStore(
    watchMode,
    () => {
      // The user's background may be light in dark mode, so the class alone does not say.
      const { classList, dataset } = document.documentElement
      return (dataset.mode ?? (classList.contains('dark') ? 'dark' : 'light')) === 'dark' ? 'dark' : 'light'
    },
    () => 'light'
  )

/** A theme as a small window in its own colors. */
function ThemeSwatch({ colors }: { colors: ThemeColors }) {
  const { accent, background, text } = colors
  const ink = { background: text }
  const sideInk = { background: sidebarText(colors) }
  return (
    <span
      aria-hidden="true"
      style={{ background }}
      className="flex h-14 w-full overflow-hidden rounded-md ring-1 ring-border ring-inset"
    >
      <span style={{ background: sidebarColor(colors) }} className="flex w-1/3 flex-col gap-1 p-1.5">
        <span style={sideInk} className="h-0.5 w-full rounded-full" />
        <span style={sideInk} className="h-0.5 w-2/3 rounded-full opacity-50" />
        <span style={sideInk} className="h-0.5 w-5/6 rounded-full opacity-50" />
      </span>
      <span className="flex flex-1 flex-col justify-between p-1.5">
        <span style={ink} className="h-0.5 w-4/5 rounded-full" />
        <span style={{ background: accent }} className="size-2.5 self-end rounded-full" />
      </span>
    </span>
  )
}

/** A color as a swatch that opens the system's picker, and its value for typing or pasting. */
function ColorRow({
  label,
  description,
  value,
  warning,
  action,
  onChange
}: {
  label: string
  description: string
  value: string
  warning?: string
  /** Before the swatch, such as giving the color back. */
  action?: ReactNode
  onChange: (value: string) => void
}) {
  const id = useId()
  const [typed, setTyped] = useState<string>()
  // Said once the field is left, so a value being typed is not wrong yet.
  const [refused, setRefused] = useState(false)
  const notice = refused ? 'Use a six-digit hex color.' : warning
  return (
    <SettingsRow
      label={label}
      descriptionId={id}
      description={
        <>
          {description}
          {notice && (
            <span role="status" className="mt-1 flex items-center gap-1 text-status-warning-text">
              <WarningIcon className="size-3.5 shrink-0" />
              {notice}
            </span>
          )}
        </>
      }
    >
      {action}
      <label
        style={{ background: value }}
        className="relative size-control-sm shrink-0 overflow-hidden rounded-full ring-1 ring-input has-focus-visible:outline-2 has-focus-visible:outline-offset-2 has-focus-visible:outline-ring"
      >
        <span className="sr-only">Choose {label.toLowerCase()} color</span>
        {/* ui-check-ignore raw-input: the system color picker behind the swatch */}
        <input
          type="color"
          value={value}
          onChange={(event) => {
            setTyped(undefined)
            setRefused(false)
            onChange(event.target.value)
          }}
          className="absolute inset-0 size-full cursor-pointer opacity-0"
        />
      </label>
      <Input
        aria-label={`${label} color value`}
        aria-describedby={id}
        value={typed ?? value.toUpperCase()}
        aria-invalid={refused || undefined}
        onChange={(event) => {
          setTyped(event.target.value)
          setRefused(false)
          // The short form waits for the field to be left: it may be the start of a full one.
          const next = hexColor(event.target.value)
          if (next && event.target.value.trim().length >= 6) onChange(next)
        }}
        onBlur={() => {
          if (typed === undefined) return
          const next = hexColor(typed)
          setRefused(!next)
          if (!next) return
          setTyped(undefined)
          if (next !== value) onChange(next)
        }}
        className="h-control-sm w-24 font-mono text-xs"
      />
    </SettingsRow>
  )
}

/** One area's face and type size. */
function AreaRow<Font extends string>({
  label,
  description,
  fonts,
  sizes: [min, max],
  font,
  size,
  onFont,
  onSize
}: {
  label: string
  description: string
  fonts: Record<Font, string>
  sizes: readonly [number, number]
  font: Font
  size: number
  onFont: (font: Font) => void
  onSize: (size: number) => void
}) {
  const ids = Object.keys(fonts) as Font[]
  return (
    <SettingsRow label={label} description={description}>
      <DropdownMenu>
        <DropdownMenuTrigger asChild>
          <SelectButton aria-label={`${label} font, ${fonts[font]}`} className="w-36">
            {fonts[font]}
          </SelectButton>
        </DropdownMenuTrigger>
        <DropdownMenuContent align="end">
          <DropdownMenuRadioGroup
            value={font}
            onValueChange={(next) => {
              const chosen = ids.find((id) => id === next)
              if (chosen) onFont(chosen)
            }}
          >
            {ids.map((id) => (
              <DropdownMenuRadioItem key={id} value={id}>
                {fonts[id]}
              </DropdownMenuRadioItem>
            ))}
          </DropdownMenuRadioGroup>
        </DropdownMenuContent>
      </DropdownMenu>
      <div role="group" aria-label={`${label} size`} className="flex items-center rounded-md bg-inset">
        <IconButton
          label={`Smaller ${label.toLowerCase()} text`}
          // Still focusable at the limit, so a keyboard user keeps their place.
          aria-disabled={size <= min}
          className="aria-disabled:opacity-50"
          onClick={() => size > min && onSize(size - 1)}
        >
          <MinusIcon />
        </IconButton>
        <output className="w-11 text-center text-row tabular-nums">{size} px</output>
        <IconButton
          label={`Larger ${label.toLowerCase()} text`}
          aria-disabled={size >= max}
          className="aria-disabled:opacity-50"
          onClick={() => size < max && onSize(size + 1)}
        >
          <PlusIcon />
        </IconButton>
      </div>
    </SettingsRow>
  )
}

/** The Appearance page: a picture of the app over its theme, its colors and the text of each area. */
export function AppearanceSettings({
  value,
  ownScenes,
  onValueChange: onChange
}: {
  value: AppearanceSettingsValue
  ownScenes?: OwnScenesView
  onValueChange: (value: AppearanceSettingsValue) => void
}) {
  const mode = useShownMode()
  const change = (patch: Partial<AppearanceSettingsValue>) => onChange({ ...value, ...patch })
  const own = mode === 'dark' ? value.darkColors : value.lightColors
  const colors = own ?? colorTheme(value.palette)[mode]
  const setOwn = (next: ThemeColors | null) => (mode === 'dark' ? { darkColors: next } : { lightColors: next })
  const recolor = (patch: Partial<ThemeColors>) => change(setOwn({ ...colors, ...patch }))
  const transparency = {
    label: 'Transparency',
    description: 'Shows the desktop through the window. Conversations stay more opaque.',
    onChange: (translucency: TranslucencySetting) => change({ translucency })
  }
  return (
    <>
      {/* It stays in view while the choices below it scroll, where the window is tall enough for both. */}
      <div data-slot="sticky-picture" className="top-0 z-10 tall:sticky -mx-2 bg-panel px-2 pb-2">
        <AppPicture scene={drawnScene(value.scene, ownScenes)} strength={value.sceneStrength} />
      </div>
      <SettingsGroup title="Theme">
        <div className="px-3 py-2">
          <ToggleGroup
            type="single"
            aria-label="Theme"
            className="grid w-full grid-cols-2 bg-transparent @xl/settings:grid-cols-4"
            value={own ? 'custom' : value.palette}
            onValueChange={(next) => {
              const palette = colorThemeIds.find((id) => id === next)
              if (palette) change({ palette, ...setOwn(null) })
            }}
          >
            {colorThemeIds.map((id) => (
              <ToggleGroupItem key={id} value={id} className="h-auto flex-col gap-1.5 p-1.5">
                <ThemeSwatch colors={colorTheme(id)[mode]} />
                {colorTheme(id).name}
              </ToggleGroupItem>
            ))}
            {own && (
              <ToggleGroupItem value="custom" className="h-auto flex-col gap-1.5 p-1.5">
                <ThemeSwatch colors={colors} />
                Custom
              </ToggleGroupItem>
            )}
          </ToggleGroup>
        </div>
        <ChoiceRow
          label="Mode"
          value={value.theme}
          options={{ system: 'System', light: 'Light', dark: 'Dark' }}
          onChange={(theme) => change({ theme })}
        />
        {usesAppFrame ? (
          <ChoiceRow
            {...transparency}
            value={sharpTranslucency(value.translucency)}
            options={{ off: 'Off', low: '20%', medium: '40%', high: '60%', max: '80%' }}
          />
        ) : (
          <ChoiceRow
            {...transparency}
            value={value.translucency}
            options={{ off: 'Off', min: '10%', low: '20%', mediumLow: '30%', medium: '40%', high: '60%', max: '80%' }}
          />
        )}
        <ChoiceRow
          label="Motion"
          description="Reduced turns off animations and shows replies as they arrive."
          value={value.motion}
          options={{ system: 'System', full: 'Full', reduced: 'Reduced' }}
          onChange={(motion) => change({ motion })}
        />
      </SettingsGroup>
      <SettingsGroup
        title="Colors"
        description={`For ${mode} mode. ${mode === 'dark' ? 'Light' : 'Dark'} mode keeps its own.`}
      >
        <ColorRow
          label="Accent"
          description="Buttons, links, focus and the scene’s light."
          value={colors.accent}
          warning={
            contrastRatio(colors.accent, colors.background) < 3
              ? 'Buttons and switches are hard to see on this background.'
              : undefined
          }
          onChange={(accent) => recolor({ accent })}
        />
        <ColorRow
          label="Background"
          description="The conversation. Cards and menus are steps of it."
          value={colors.background}
          onChange={(background) => recolor({ background })}
        />
        <ColorRow
          label="Sidebar"
          description={
            colors.sidebar
              ? 'Its text turns light or dark to stay readable.'
              : 'Follows the background until you choose one.'
          }
          value={sidebarColor(colors)}
          action={
            colors.sidebar && (
              <Button variant="ghost" size="sm" onClick={() => recolor({ sidebar: null })}>
                Follow background
              </Button>
            )
          }
          onChange={(sidebar) => recolor({ sidebar })}
        />
        <ColorRow
          label="Text"
          description="Words, icons and the scene’s figures."
          value={colors.text}
          warning={contrastRatio(colors.text, colors.background) < 4.5 ? 'Hard to read on this background.' : undefined}
          onChange={(text) => recolor({ text })}
        />
        <SettingsRow label="Contrast" description="Secondary text and dividers.">
          <Slider
            className="w-56"
            trackClassName="bg-switch-off"
            thumbProps={{ 'aria-label': 'Contrast' }}
            value={[value.contrast]}
            step={5}
            onValueChange={([contrast = 50]) => change({ contrast })}
          />
          <output className="w-8 text-right text-row text-muted-foreground tabular-nums">{value.contrast}</output>
        </SettingsRow>
        <SwitchRow
          label="Provider colors"
          description="Brand colors for provider icons and usage charts."
          checked={value.providerColors}
          onChange={(providerColors) => change({ providerColors })}
        />
      </SettingsGroup>
      <SettingsGroup title="Text">
        <AreaRow
          label="Sidebar"
          description="Sessions, tabs, menus and settings."
          fonts={{ system: 'System', geist: 'Geist' }}
          sizes={fontSizes.uiFontSize}
          font={value.font}
          size={value.uiFontSize}
          onFont={(font) => change({ font })}
          onSize={(uiFontSize) => change({ uiFontSize })}
        />
        <AreaRow
          label="Conversation"
          description="Messages, tool lines and the composer."
          fonts={{ system: 'System', geist: 'Geist', serif: 'Serif' }}
          sizes={fontSizes.conversationFontSize}
          font={value.conversationFont}
          size={value.conversationFontSize}
          onFont={(conversationFont) => change({ conversationFont })}
          onSize={(conversationFontSize) => change({ conversationFontSize })}
        />
        <AreaRow
          label="Code"
          description="Code blocks, diffs and command output."
          fonts={{ system: 'System mono', classic: 'Classic mono' }}
          sizes={fontSizes.codeFontSize}
          font={value.codeFont}
          size={value.codeFontSize}
          onFont={(codeFont) => change({ codeFont })}
          onSize={(codeFontSize) => change({ codeFontSize })}
        />
      </SettingsGroup>
    </>
  )
}
