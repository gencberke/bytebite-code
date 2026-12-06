import type { LimitNoticeView } from './limit-notice-view'

const details = "You've hit your usage limit. Try again later."

export const limitNoticeSamples = {
  resetKnown: { resetLabel: '2:30 PM', autoResume: false, canArm: true, details },
  resetUnknown: { autoResume: false, canArm: false, details },
  armed: { resetLabel: '2:30 PM', autoResume: true, canArm: false, details },
  armedTomorrow: { resetLabel: 'Dec 7, 9:00 AM', autoResume: true, canArm: false, details },
  resetPassed: { resetLabel: '11:05 AM', resetPassed: true, autoResume: false, canArm: false, details },
  obstacle: {
    resetLabel: '2:30 PM',
    resetPassed: true,
    autoResume: false,
    canArm: false,
    obstacle: 'The Session workspace no longer exists or has changed: ~/work/api',
    details
  },
  past: { resetLabel: '2:30 PM', resetPassed: true, autoResume: false, canArm: false, past: true, details }
} satisfies Record<string, LimitNoticeView>
