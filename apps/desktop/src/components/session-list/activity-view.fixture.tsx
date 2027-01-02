// Design (pending, GEN-77): Activity view states the approved `sidebar-views` compositions do not
// show, built from the same composites for the owner's review.
import { defineFixture } from '@/fixtures/define-fixture'
import { SidebarFrame } from '@/fixtures/sidebar-frame'
import { defaultActivityGrouping } from '@/lib/activity-grouping'
import { ActivityGroupingSample } from './sidebar-samples'
import { SessionCard } from './session-card'
import { SessionSection } from './session-list-groups'
import { sessions } from './session-list-samples'
import { activityDateLabel, activityLabels } from './session-list-wording'

const today = new Date(2026, 10, 29).getTime()
const dateLabel = (year: number, month: number, day: number) =>
  activityDateLabel(new Date(year, month - 1, day).getTime(), today)

/** Combined grouping, with attention taking priority over day headings (GEN-400). */
export const combined = defineFixture({
  render: () => (
    <SidebarFrame>
      <ActivityGroupingSample grouping={defaultActivityGrouping} />
    </SidebarFrame>
  )
})

/** A Session without a Project, in Needs you and in Recent: its card says so where the Project would be. */
export const projectlessCards = defineFixture({
  render: () => (
    <SidebarFrame>
      <SessionSection cards label={activityLabels.needsYou} count={1}>
        <SessionCard session={{ ...sessions.question, project: undefined }} />
      </SessionSection>
      <SessionSection cards label={activityLabels.recent}>
        <SessionCard session={{ ...sessions.flakyTest, project: undefined, timeLabel: '2h' }} />
        <SessionCard session={sessions.designReference} />
      </SessionSection>
    </SidebarFrame>
  )
})

/** Last activity past Yesterday: weekdays this week, then dates with the year only for another year. */
export const olderDateGroups = defineFixture({
  render: () => (
    <SidebarFrame>
      <SessionSection cards label={activityLabels.today}>
        <SessionCard session={sessions.designReference} />
      </SessionSection>
      <SessionSection cards label={activityLabels.yesterday}>
        <SessionCard session={{ ...sessions.flakyTest, timeLabel: '1d' }} />
      </SessionSection>
      <SessionSection cards label={dateLabel(2026, 11, 27)}>
        <SessionCard session={{ ...sessions.settlementStates, timeLabel: '2d' }} />
        <SessionCard session={{ ...sessions.relatedWork, timeLabel: '2d' }} />
      </SessionSection>
      <SessionSection cards label={dateLabel(2025, 12, 31)}>
        <SessionCard session={{ ...sessions.outline, timeLabel: '333d' }} />
      </SessionSection>
    </SidebarFrame>
  )
})

/** Activity with no Sessions: no section headings and no placeholder, like Projects without Projects. */
export const empty = defineFixture({ render: () => <SidebarFrame>{null}</SidebarFrame> })
