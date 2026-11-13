import { ChatFrame } from '@/fixtures/chat-frame'
import { defineFixture } from '@/fixtures/define-fixture'
import { ApprovalCard } from './approval-card'
import { commandApproval, describedCommandApproval, editApproval } from './request-samples'

export const fileEdit = defineFixture({
  render: () => (
    <ChatFrame>
      <ApprovalCard request={editApproval} onCancel={() => {}} />
    </ChatFrame>
  )
})

export const commandWithReasonAndAccess = defineFixture({
  render: () => (
    <ChatFrame>
      <ApprovalCard request={commandApproval} onCancel={() => {}} />
    </ChatFrame>
  )
})

export const optionDescriptionsInDetails = defineFixture({
  render: () => (
    <ChatFrame>
      <ApprovalCard request={describedCommandApproval} defaultDetailsOpen onCancel={() => {}} />
    </ChatFrame>
  )
})

export const sendingAnswer = defineFixture({
  render: () => (
    <ChatFrame>
      <ApprovalCard request={commandApproval} submittingOptionId="approve" onCancel={() => {}} />
    </ChatFrame>
  )
})

export const narrow = defineFixture({
  width: 420,
  render: () => <ApprovalCard request={commandApproval} onCancel={() => {}} />
})
