import chart from '@/fixtures/assets/chat-image-sample.svg'
import type { CaptureSession, DraftWindowCapture } from './window-capture-view'

// Synthetic chart document. The optional text also includes the app's selection.
export const chartWindow: DraftWindowCapture = {
  id: 'sample-chart',
  app: 'Chartbook',
  title: 'Changes panel timing',
  timeLabel: 'Today at 10:42 AM',
  session: { id: 'performance', title: 'Speed up the Changes panel' },
  imageUrl: chart,
  appText: [
    'Menu open to Changes panel, M2 Air',
    'Elapsed ms, median of five runs',
    'Files     Before    After',
    '    0        139      139',
    '   50        766      276',
    '  100       1653      424',
    'Selected series: After'
  ].join('\n')
}

export const otherSession: CaptureSession = { id: 'archive', title: 'Review archive behavior' }
