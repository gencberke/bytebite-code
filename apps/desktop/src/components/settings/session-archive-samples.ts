import type { ArchivedSessionRowView } from './session-archive-view'

export const archivedRows: ArchivedSessionRowView[] = [
  {
    id: 'flaky',
    title: 'Fix the flaky ledger test',
    projectName: 'ledger-api',
    archivedLabel: 'Archived Nov 29, 09:12',
    restoring: false
  },
  {
    id: 'outline',
    title: 'Outline the release notes',
    archivedLabel: 'Archived Nov 27, 18:40',
    restoring: false
  },
  {
    id: 'backpressure',
    title: 'PTY backpressure test',
    projectName: 'sphyrna',
    archivedLabel: 'Archived Oct 3, 11:05',
    restoring: false
  }
]
