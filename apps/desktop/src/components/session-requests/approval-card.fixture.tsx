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

export const mcpConnector = defineFixture({
  width: 736,
  render: () => (
    <ApprovalCard
      request={{
        title: 'MCP approval',
        subject: 'Calendar',
        reason: 'Allow Codex to use Calendar?',
        access: 'calendar-tools',
        options: [
          { id: 'once', label: 'Allow once', detail: 'Allow this request once.' },
          {
            id: 'session',
            label: 'Allow for this session',
            detail: 'Ask the MCP server to remember this approval for the session.'
          },
          { id: 'decline', label: 'Decline', detail: 'Do not grant access. Codex may continue.' },
          { id: 'cancel', label: 'Cancel', detail: 'Cancel this request in Codex.' }
        ]
      }}
    />
  )
})

export const claudeMcpConnector = defineFixture({
  width: 736,
  render: () => (
    <ApprovalCard
      request={{
        title: 'MCP approval',
        subject: 'Calendar',
        reason: 'Allow Claude to use Calendar?',
        access: 'calendar-tools',
        options: [
          { id: 'once', label: 'Allow once', detail: 'Allow this request once.' },
          { id: 'decline', label: 'Decline', detail: 'Do not grant access. Claude can continue.' },
          { id: 'cancel', label: 'Cancel', detail: 'Cancel this request in Claude.' }
        ],
        details: '{\n  "approval": "allow_once",\n  "persist": false\n}'
      }}
    />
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
