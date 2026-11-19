import { defineFixture } from '@/fixtures/define-fixture'
import { AppearanceStudy, type AppearanceStudyProps } from './appearance-study'

const preview = (props: AppearanceStudyProps) =>
  defineFixture({
    width: props.narrow ? 760 : 1280,
    render: () => <AppearanceStudy {...props} />
  })

export const newSession = preview({ initialView: 'new' })
export const conversation = preview({ initialView: 'backpressure' })
export const modelPicker = preview({ initialView: 'backpressure', models: true })
export const awaitingApproval = preview({ initialView: 'engineIpc' })
export const changesOpen = preview({ initialView: 'backpressure', changes: true })
export const narrowConversation = preview({ initialView: 'backpressure', narrow: true })
export const currentNewSession = preview({ initialView: 'new', currentAppearance: true })
export const currentConversation = preview({ initialView: 'backpressure', currentAppearance: true })
