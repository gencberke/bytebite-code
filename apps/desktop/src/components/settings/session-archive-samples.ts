import type { ArchivedSessionRowView } from './session-archive-view'

export const archivedRows: ArchivedSessionRowView[] = [
  {
    id: 'flaky',
    title: 'Fix the flaky ledger test',
    projectName: 'ledger-api',
    archivedLabel: 'Archived Nov 29, 9:12 AM',
    restoring: false
  },
  {
    id: 'outline',
    title: 'Outline the release notes',
    archivedLabel: 'Archived Nov 27, 6:40 PM',
    restoring: false
  },
  {
    id: 'backpressure',
    title: 'PTY backpressure test',
    projectName: 'bytebite-code',
    archivedLabel: 'Archived Oct 3, 11:05 AM',
    restoring: false
  }
]
