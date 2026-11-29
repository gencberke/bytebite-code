import { ArrowRotateCwIcon, CheckCircleIcon, CircleDashedIcon, ExclamationMarkCircleIcon } from '@/components/ui/icons'
import type { DetailLevel, TimelineDetail } from '@/components/session-timeline/timeline-detail'
import { ProviderMark } from '@/components/session-list/provider-mark'
import { Button } from '@/components/ui/button'
import { Spinner } from '@/components/ui/spinner'
import { Switch } from '@/components/ui/switch'
import { cn } from '@/lib/class-names'
import { shortcutLabel } from '@/lib/shortcuts'
import { SettingsChoice, SettingsGroup, SettingsRow } from './settings-rows'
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

export type SidebarSettingsValue = Pick<GeneralSettingsValue, 'sidebarView' | 'activityOrder'>

/** The sidebar's view and the Activity order (answer 12, activity-view.md). */
export function SidebarSettingsGroup({
  value,
  onValueChange
}: {
  value: SidebarSettingsValue
  onValueChange: (value: SidebarSettingsValue) => void
}) {
  return (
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
  )
}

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
      <SidebarSettingsGroup
        value={value}
        onValueChange={(sidebar) => onValueChange({ ...value, ...sidebar })}
      />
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

/** The theme: background tone, text and a restrained accent (main.css, D-46, D-59). */
export type PaletteSetting = 'neutral' | 'warm' | 'cool' | 'midnight' | 'forest' | 'graphite'
export type ContrastSetting = 'standard' | 'high'

export type AppearanceSettingsValue = {
  theme: ThemeSetting
  palette: PaletteSetting
  contrast: ContrastSetting
  /** System follows the system's reduced-motion setting (GEN-47). */
  motion: MotionSetting
  /** One choice for the whole window: the desktop shows through every surface (D-59). */
  translucency: TranslucencySetting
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

/** How much of the desktop shows through the blurred window material: off, 40%, 60% or 80% (D-66). */
export type TranslucencySetting = 'off' | 'medium' | 'high' | 'max'

const translucencyChoices: ChoiceView<TranslucencySetting>[] = [
  { value: 'off', label: 'Off' },
  { value: 'medium', label: '40%' },
  { value: 'high', label: '60%' },
  { value: 'max', label: '80%' }
]

const paletteChoices: ChoiceView<PaletteSetting>[] = [
  { value: 'neutral', label: 'Neutral' },
  { value: 'warm', label: 'Warm' },
  { value: 'cool', label: 'Cool' },
  { value: 'midnight', label: 'Midnight' },
  { value: 'forest', label: 'Forest' },
  { value: 'graphite', label: 'Graphite' }
]
const contrastChoices: ChoiceView<ContrastSetting>[] = [
  { value: 'standard', label: 'Standard' },
  { value: 'high', label: 'High' }
]

/** Theme, color theme, motion and transparency (orca-screens.md, answer 18). */
export function AppearanceSettings({
  value,
  onValueChange
}: {
  value: AppearanceSettingsValue
  onValueChange: (value: AppearanceSettingsValue) => void
}) {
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
        <SettingsRow label="Color theme" description="Background tone, text and accent, in light and in dark.">
          <SettingsChoice
            label="Color theme"
            value={value.palette}
            choices={paletteChoices}
            onValueChange={(palette) => onValueChange({ ...value, palette })}
          />
        </SettingsRow>
        <SettingsRow label="Contrast" description="High makes text and dividers stand out more from the background.">
          <SettingsChoice
            label="Contrast"
            value={value.contrast}
            choices={contrastChoices}
            onValueChange={(contrast) => onValueChange({ ...value, contrast })}
          />
        </SettingsRow>
        <SettingsRow
          label="Motion"
          description="Reduced turns off animations and shows a streaming reply as it arrives, without pacing it."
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
        <SettingsRow
          label="Transparency"
          description="How much of the desktop shows through the sidebar, the conversation, the composer and Settings, blurred. The conversation stays more opaque so text stays easy to read."
        >
          <SettingsChoice
            label="Transparency"
            value={value.translucency}
            choices={translucencyChoices}
            onValueChange={(translucency) => onValueChange({ ...value, translucency })}
          />
        </SettingsRow>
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
  ready: { icon: CheckCircleIcon, className: 'text-status-success', label: 'Ready' },
  'signed-out': { icon: ExclamationMarkCircleIcon, className: 'text-status-warning', label: 'Not signed in' },
  'not-found': { icon: CircleDashedIcon, className: 'text-muted-foreground', label: 'Not found' }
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
          {checking ? <Spinner /> : <ArrowRotateCwIcon />}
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
