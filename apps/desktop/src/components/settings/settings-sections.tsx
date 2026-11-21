import { CircleAlert, CircleCheck, CircleDashed, RefreshCw } from 'lucide-react'
import type { DetailLevel, TimelineDetail } from '@/components/session-timeline/timeline-detail'
import type { TransparencyLevel } from '@/components/app-shell/app-shell'
import { ProviderMark } from '@/components/session-list/provider-mark'
import { Button } from '@/components/ui/button'
import { Spinner } from '@/components/ui/spinner'
import { Switch } from '@/components/ui/switch'
import { cn } from '@/lib/class-names'
import { shortcutLabel } from '@/lib/shortcuts'
import { SettingsChoice, SettingsGroup, SettingsNote, SettingsRow } from './settings-rows'
import type { ChoiceView, ProviderStatusView } from './settings-view'

export type SidebarViewSetting = 'projects' | 'activity'
export type ActivityOrderSetting = 'attention' | 'last-activity'

export type GeneralSettingsValue = {
  sidebarView: SidebarViewSetting
  activityOrder: ActivityOrderSetting
  /** D-11. Its default waits on the spec. */
  keepRunning: boolean
  /** O10, answer 19: off by default; applies only where the provider can continue. */
  autoContinue: boolean
}

const sidebarViewChoices: ChoiceView<SidebarViewSetting>[] = [
  { value: 'projects', label: 'Projects' },
  { value: 'activity', label: 'Activity' }
]
const activityOrderChoices: ChoiceView<ActivityOrderSetting>[] = [
  { value: 'attention', label: 'By attention' },
  { value: 'last-activity', label: 'By last activity' }
]

/** The sidebar's view (answer 12), the window-close behavior (D-11) and restart continuation (O10). */
export function GeneralSettings({
  value,
  onValueChange
}: {
  value: GeneralSettingsValue
  onValueChange: (value: GeneralSettingsValue) => void
}) {
  return (
    <>
      <SettingsGroup title="Sidebar">
        <SettingsRow
          label="View"
          description={`Sessions under their projects, or sorted by what they need from you. ${shortcutHint}`}
        >
          <SettingsChoice
            label="Sidebar view"
            value={value.sidebarView}
            choices={sidebarViewChoices}
            onValueChange={(sidebarView) => onValueChange({ ...value, sidebarView })}
          />
        </SettingsRow>
        <SettingsRow
          label="Activity order"
          description="Needs you, Working and Recent; or Working, then Today, Yesterday and older."
        >
          <SettingsChoice
            label="Activity order"
            value={value.activityOrder}
            choices={activityOrderChoices}
            onValueChange={(activityOrder) => onValueChange({ ...value, activityOrder })}
          />
        </SettingsRow>
      </SettingsGroup>
      <SettingsGroup title="Sessions">
        <SettingsRow
          label="Keep sessions running when the window closes"
          description="Running turns go on in the background and the sidebar shows their state when you return."
        >
          <Switch
            aria-label="Keep sessions running when the window closes"
            checked={value.keepRunning}
            onCheckedChange={(keepRunning) => onValueChange({ ...value, keepRunning })}
          />
        </SettingsRow>
        <SettingsRow
          label="Continue interrupted turns automatically"
          description="After a restart, a turn that was cut off continues after a short countdown, when its provider allows it."
        >
          <Switch
            aria-label="Continue interrupted turns automatically"
            checked={value.autoContinue}
            onCheckedChange={(autoContinue) => onValueChange({ ...value, autoContinue })}
          />
        </SettingsRow>
      </SettingsGroup>
    </>
  )
}

const shortcutHint = `${shortcutLabel('projects-view')} and ${shortcutLabel('activity-view')} switch views.`

export type ThemeSetting = 'system' | 'light' | 'dark'
export type MotionSetting = 'system' | 'full' | 'reduced'

const themeChoices: ChoiceView<ThemeSetting>[] = [
  { value: 'system', label: 'System' },
  { value: 'light', label: 'Light' },
  { value: 'dark', label: 'Dark' }
]
const motionChoices: ChoiceView<MotionSetting>[] = [
  { value: 'system', label: 'System' },
  { value: 'full', label: 'Full' },
  { value: 'reduced', label: 'Reduced' }
]

/** The color theme: Neutral, or a quiet Warm or Cool tint (main.css, D-46). */
export type PaletteSetting = 'neutral' | 'warm' | 'cool'

export type AppearanceSettingsValue = {
  theme: ThemeSetting
  palette: PaletteSetting
  /** System follows the system's reduced-motion setting (GEN-47). */
  motion: MotionSetting
  /** Answer 18: the window's native macOS material shows through (GEN-47). */
  translucentSidebar: boolean
  translucentConversation: boolean
  /** The composer as liquid glass over the transcript (owner choice 2026-11-20). */
  translucentComposer: boolean
  transparency: TransparencyLevel
  material: WindowMaterialSetting
  /** The sans face, interface size and code size; every text size follows them (D-59). */
  font: FontSetting
  uiFontSize: number
  codeFontSize: number
}

export type FontSetting = 'system' | 'geist'

const fontChoices: ChoiceView<FontSetting>[] = [
  { value: 'system', label: 'System' },
  { value: 'geist', label: 'Geist' }
]
const sizeChoices = (sizes: readonly number[]): ChoiceView<string>[] =>
  sizes.map((size) => ({ value: String(size), label: String(size) }))
const uiSizeChoices = sizeChoices([13, 14, 15, 16])
const codeSizeChoices = sizeChoices([12, 13, 14])

/** The native material behind translucent surfaces (GEN-47). */
export type WindowMaterialSetting = 'frosted' | 'liquidGlass'

const materialChoices: ChoiceView<WindowMaterialSetting>[] = [
  { value: 'frosted', label: 'Frosted' },
  { value: 'liquidGlass', label: 'Liquid Glass' }
]

const transparencyChoices: ChoiceView<TransparencyLevel>[] = [
  { value: 'low', label: 'Low 20%' },
  { value: 'medium', label: 'Medium 40%' },
  { value: 'high', label: 'High 60%' }
]

const paletteChoices: ChoiceView<PaletteSetting>[] = [
  { value: 'neutral', label: 'Neutral' },
  { value: 'warm', label: 'Warm' },
  { value: 'cool', label: 'Cool' }
]

/** Theme, color theme, motion and transparency (orca-screens.md, answer 18). */
export function AppearanceSettings({
  value,
  onValueChange
}: {
  value: AppearanceSettingsValue
  onValueChange: (value: AppearanceSettingsValue) => void
}) {
  const window = value.translucentSidebar || value.translucentConversation
  const any = window || value.translucentComposer
  return (
    <>
      <SettingsGroup title="Appearance">
        <SettingsRow label="Theme">
          <SettingsChoice
            label="Theme"
            value={value.theme}
            choices={themeChoices}
            onValueChange={(theme) => onValueChange({ ...value, theme })}
          />
        </SettingsRow>
        <SettingsRow label="Color theme" description="Tints the neutral surfaces, in light and in dark.">
          <SettingsChoice
            label="Color theme"
            value={value.palette}
            choices={paletteChoices}
            onValueChange={(palette) => onValueChange({ ...value, palette })}
          />
        </SettingsRow>
        <SettingsRow
          label="Motion"
          description="Reduced turns off animations such as the word fade while a reply streams."
        >
          <SettingsChoice
            label="Motion"
            value={value.motion}
            choices={motionChoices}
            onValueChange={(motion) => onValueChange({ ...value, motion })}
          />
        </SettingsRow>
      </SettingsGroup>
      <SettingsGroup title="Text">
        <SettingsRow label="Font" description="System uses the macOS interface face, SF Pro.">
          <SettingsChoice
            label="Font"
            value={value.font}
            choices={fontChoices}
            onValueChange={(font) => onValueChange({ ...value, font })}
          />
        </SettingsRow>
        <SettingsRow
          label="Interface size"
          description="The sidebar, the conversation and the controls, in pixels. Every text size follows it."
        >
          <SettingsChoice
            label="Interface size"
            value={String(value.uiFontSize)}
            choices={uiSizeChoices}
            onValueChange={(size) => onValueChange({ ...value, uiFontSize: Number(size) })}
          />
        </SettingsRow>
        <SettingsRow label="Code size" description="Code blocks, diffs and command output, in pixels.">
          <SettingsChoice
            label="Code size"
            value={String(value.codeFontSize)}
            choices={codeSizeChoices}
            onValueChange={(size) => onValueChange({ ...value, codeFontSize: Number(size) })}
          />
        </SettingsRow>
      </SettingsGroup>
      <SettingsGroup title="Transparency">
        <SettingsRow label="Translucent sidebar" description="The desktop shows through the sidebar, blurred.">
          <Switch
            aria-label="Translucent sidebar"
            checked={value.translucentSidebar}
            onCheckedChange={(translucentSidebar) => onValueChange({ ...value, translucentSidebar })}
          />
        </SettingsRow>
        <SettingsRow
          label="Translucent conversation"
          description="The desktop shows through behind the conversation, blurred."
        >
          <Switch
            aria-label="Translucent conversation"
            checked={value.translucentConversation}
            onCheckedChange={(translucentConversation) => onValueChange({ ...value, translucentConversation })}
          />
        </SettingsRow>
        <SettingsRow
          label="Glass composer"
          description="The conversation shows through the composer, blurred, as it scrolls beneath."
        >
          <Switch
            aria-label="Glass composer"
            checked={value.translucentComposer}
            onCheckedChange={(translucentComposer) => onValueChange({ ...value, translucentComposer })}
          />
        </SettingsRow>
        <SettingsRow
          label="Amount"
          description="How much shows through. The conversation and the composer stay a little more opaque than the sidebar, so their text stays readable."
          disabled={!any}
        >
          <SettingsChoice
            label="Transparency amount"
            value={value.transparency}
            choices={transparencyChoices}
            disabled={!any}
            onValueChange={(transparency) => onValueChange({ ...value, transparency })}
          />
        </SettingsRow>
        <SettingsRow
          label="Material"
          description="The desktop's material behind the sidebar and the conversation. Frosted keeps text easiest to read. Liquid Glass shows more of the desktop and looks lighter in dark mode."
          disabled={!window}
        >
          <SettingsChoice
            label="Material"
            value={value.material}
            choices={materialChoices}
            disabled={!window}
            onValueChange={(material) => onValueChange({ ...value, material })}
          />
        </SettingsRow>
        {!any ? (
          <SettingsNote>
            Amount applies once a surface is translucent; Material once the sidebar or the conversation is.
          </SettingsNote>
        ) : !window ? (
          <SettingsNote>Material applies once the sidebar or the conversation is translucent.</SettingsNote>
        ) : null}
      </SettingsGroup>
    </>
  )
}

const reasoningChoices: ChoiceView<DetailLevel>[] = [
  { value: 'hidden', label: 'Hidden' },
  { value: 'folded', label: 'Folded' },
  { value: 'open', label: 'Open' }
]
const openChoices: ChoiceView<Exclude<DetailLevel, 'hidden'>>[] = [
  { value: 'folded', label: 'Folded' },
  { value: 'open', label: 'Open' }
]

/** X20: how much of the agent's work the timeline shows by default. */
export function SessionViewSettings({
  detail,
  onDetailChange
}: {
  detail: TimelineDetail
  onDetailChange: (detail: TimelineDetail) => void
}) {
  return (
    <SettingsGroup
      title="Detail level"
      description="How much of the agent's work the timeline shows before you open it."
    >
      <SettingsRow label="Reasoning" description="The agent's thinking, when the provider shares it.">
        <SettingsChoice
          label="Reasoning"
          value={detail.reasoning}
          choices={reasoningChoices}
          onValueChange={(reasoning) => onDetailChange({ ...detail, reasoning })}
        />
      </SettingsRow>
      <SettingsRow label="Tool calls" description="Reads, edits and searches, grouped under one line.">
        <SettingsChoice
          label="Tool calls"
          value={detail.toolCalls}
          choices={openChoices}
          onValueChange={(toolCalls) => onDetailChange({ ...detail, toolCalls })}
        />
      </SettingsRow>
      <SettingsRow label="Command output" description="What a command printed, under the command.">
        <SettingsChoice
          label="Command output"
          value={detail.commandOutput}
          choices={openChoices}
          onValueChange={(commandOutput) => onDetailChange({ ...detail, commandOutput })}
        />
      </SettingsRow>
    </SettingsGroup>
  )
}

export type NotificationSettingsValue = { enabled: boolean; workCompletes: boolean; inputNeeded: boolean }

/** R6: desktop notifications while ByteBite Code is in the background. */
export function NotificationSettings({
  value,
  onValueChange
}: {
  value: NotificationSettingsValue
  onValueChange: (value: NotificationSettingsValue) => void
}) {
  return (
    <SettingsGroup title="Desktop notifications" description="Shown only while ByteBite Code is in the background.">
      <SettingsRow label="Notifications">
        <Switch
          aria-label="Notifications"
          checked={value.enabled}
          onCheckedChange={(enabled) => onValueChange({ ...value, enabled })}
        />
      </SettingsRow>
      <SettingsRow label="Work completes" description="A turn finishes or fails." disabled={!value.enabled}>
        <Switch
          aria-label="Work completes"
          checked={value.workCompletes}
          disabled={!value.enabled}
          onCheckedChange={(workCompletes) => onValueChange({ ...value, workCompletes })}
        />
      </SettingsRow>
      <SettingsRow
        label="Input is needed"
        description="An agent asks for approval or an answer."
        disabled={!value.enabled}
      >
        <Switch
          aria-label="Input is needed"
          checked={value.inputNeeded}
          disabled={!value.enabled}
          onCheckedChange={(inputNeeded) => onValueChange({ ...value, inputNeeded })}
        />
      </SettingsRow>
    </SettingsGroup>
  )
}

const providerStatus = {
  ready: { icon: CircleCheck, className: 'text-status-success', label: 'Ready' },
  'signed-out': { icon: CircleAlert, className: 'text-status-warning', label: 'Not signed in' },
  'not-found': { icon: CircleDashed, className: 'text-muted-foreground', label: 'Not found' }
} as const

/** P2 and P4: the provider instances ByteBite Code found and whether each can start a session. */
export function ProviderSettings({
  instances,
  checking,
  onRefresh
}: {
  instances: ProviderStatusView[]
  checking: boolean
  onRefresh: () => void
}) {
  return (
    <SettingsGroup
      title="Providers"
      description="ByteBite Code uses the providers installed and signed in on this computer."
      action={
        <Button variant="ghost" size="sm" onClick={onRefresh} disabled={checking}>
          {checking ? <Spinner /> : <RefreshCw />}
          {checking ? 'Checking…' : 'Check again'}
        </Button>
      }
    >
      {instances.map((instance) => {
        const status = providerStatus[instance.status]
        const StatusIcon = status.icon
        return (
          <SettingsRow
            key={instance.id}
            label={
              <span className="flex items-center gap-3">
                <span className="flex size-control-sm shrink-0 items-center justify-center rounded-md bg-muted">
                  <ProviderMark provider={instance.provider} />
                </span>
                <span className="flex min-w-0 flex-col">
                  <span className="truncate">
                    {instance.name ? `${instance.provider.name} · ${instance.name}` : instance.provider.name}
                  </span>
                  <span className="truncate font-mono text-xs text-muted-foreground">{instance.command}</span>
                  {instance.hint ? <span className="mt-0.5 text-xs text-muted-foreground">{instance.hint}</span> : null}
                </span>
              </span>
            }
          >
            <span
              className={cn(
                'flex shrink-0 items-center gap-1.5 text-xs',
                instance.status === 'not-found' ? 'text-muted-foreground' : 'text-foreground'
              )}
            >
              <StatusIcon className={cn('size-3.5', status.className)} />
              {status.label}
              {instance.version ? <span className="text-muted-foreground tabular-nums">{instance.version}</span> : null}
            </span>
          </SettingsRow>
        )
      })}
    </SettingsGroup>
  )
}
