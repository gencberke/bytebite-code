import type { LimitNoticeView } from './limit-notice-view'

export const limitNoticeSamples = {
  resetKnown: { resetLabel: '2:30 PM', autoResume: false, canArm: true },
  resetUnknown: { autoResume: false, canArm: false },
  armed: { resetLabel: '2:30 PM', autoResume: true, canArm: false },
  armedTomorrow: { resetLabel: 'Dec 7, 9:00 AM', autoResume: true, canArm: false },
  resetPassed: { resetLabel: '11:05 AM', resetPassed: true, autoResume: false, canArm: false },
  obstacle: {
    resetLabel: '2:30 PM',
    resetPassed: true,
    autoResume: false,
    canArm: false,
    obstacle: 'The session workspace no longer exists or has changed: ~/work/api'
  },
  past: { resetLabel: '2:30 PM', resetPassed: true, autoResume: false, canArm: false, past: true }
} satisfies Record<string, LimitNoticeView>
