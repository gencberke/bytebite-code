import { ChatFrame } from '@/fixtures/chat-frame'
import { defineFixture } from '@/fixtures/define-fixture'
import { QuestionCard } from './question-card'
import { colorQuestion, scopeQuestion } from './request-samples'

export const singleSelect = defineFixture({
  render: () => (
    <ChatFrame>
      <QuestionCard questions={[colorQuestion]} onCancel={() => {}} />
    </ChatFrame>
  )
})

export const singleSelectAnswered = defineFixture({
  render: () => (
    <ChatFrame>
      <QuestionCard
        questions={[colorQuestion]}
        initialAnswers={[{ questionId: 'color', optionIds: ['blue'], text: '' }]}
        onCancel={() => {}}
      />
    </ChatFrame>
  )
})

export const twoQuestionsOnSecond = defineFixture({
  render: () => (
    <ChatFrame>
      <QuestionCard
        questions={[colorQuestion, scopeQuestion]}
        initialStep={1}
        initialAnswers={[
          { questionId: 'color', optionIds: ['blue'], text: '' },
          { questionId: 'scope', optionIds: ['sidebar', 'composer'], text: '' }
        ]}
        onCancel={() => {}}
      />
    </ChatFrame>
  )
})

export const sending = defineFixture({
  render: () => (
    <ChatFrame>
      <QuestionCard
        questions={[colorQuestion]}
        initialAnswers={[{ questionId: 'color', optionIds: [], text: 'Teal, to match the project tile' }]}
        submitting
      />
    </ChatFrame>
  )
})
