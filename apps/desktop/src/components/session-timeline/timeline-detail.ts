import { createContext, useContext, useState } from 'react'

/** X20: how much of the agent's work the timeline shows before the user opens it. */
export type DetailLevel = 'hidden' | 'folded' | 'open'

export type TimelineDetail = {
  reasoning: DetailLevel
  toolCalls: Exclude<DetailLevel, 'hidden'>
  commandOutput: Exclude<DetailLevel, 'hidden'>
}

export const defaultTimelineDetail: TimelineDetail = { reasoning: 'folded', toolCalls: 'folded', commandOutput: 'folded' }

/** The screen provides the user's setting; the rows read it. */
export const TimelineDetailContext = createContext<TimelineDetail>(defaultTimelineDetail)

export function useTimelineDetail(): TimelineDetail {
  return useContext(TimelineDetailContext)
}

/**
 * Open or folded, starting from the setting. A row the user toggled keeps their choice until
 * the setting itself changes, then follows the setting again.
 */
export function useFold(openBySetting: boolean): [boolean, (expanded: boolean) => void] {
  const [toggled, setToggled] = useState<{ setting: boolean; expanded: boolean }>()
  const expanded = toggled?.setting === openBySetting ? toggled.expanded : openBySetting
  return [expanded, (next) => setToggled({ setting: openBySetting, expanded: next })]
}
