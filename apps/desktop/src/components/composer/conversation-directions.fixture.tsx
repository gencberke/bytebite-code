import { defineFixture } from '@/fixtures/define-fixture'
import { Conversation, type Layout, type Scene } from './conversation-demo'

const preview = (layout: Layout, scene: Scene) =>
  defineFixture({ width: 1280, render: () => <Conversation layout={layout} scene={scene} /> })
export const currentQuestion = preview('current', 'question')
export const integratedQuestion = preview('integrated', 'question')
export const layeredQuestion = preview('layered', 'question')
export const currentApproval = preview('current', 'approval')
export const integratedApproval = preview('integrated', 'approval')
export const layeredApproval = preview('layered', 'approval')
export const currentQueue = preview('current', 'queue')
export const integratedQueue = preview('integrated', 'queue')
export const layeredQueue = preview('layered', 'queue')
export const integratedClear = preview('integrated', 'clear')
export const layeredClear = preview('layered', 'clear')
export const integratedComplete = preview('integrated', 'complete')
export const layeredComplete = preview('layered', 'complete')
