import { ChatFrame } from '@/fixtures/chat-frame'
import { defineFixture } from '@/fixtures/define-fixture'
import { bars, prompt } from '@/components/session-timeline/timeline-samples'
import { ToolRun } from '@/components/session-timeline/tool-run'
import { TurnLine } from '@/components/session-timeline/turn-line'
import { UserMessage } from '@/components/session-timeline/user-message'
import { ApprovalCard } from './approval-card'
import { AwaitingRequestRow } from './awaiting-request-row'
import { RequestReceipt } from './request-receipt'
import { editApproval, receipts } from './request-samples'

export const pendingInPlaceOfComposer = defineFixture({
  render: () => (
    <ChatFrame>
      <UserMessage message={{ ...prompt, text: 'Add a comment to src/a.ts.' }} />
      <div className="-mt-2 flex flex-col gap-1">
        <TurnLine bar={{ ...bars.working, durationLabel: '34s' }} />
        <ToolRun
          run={{
            summary: 'Editing 1 file',
            live: true,
            calls: [{ id: 'edit', kind: 'edit', verb: 'Editing', target: 'src/a.ts', status: 'running' }]
          }}
        />
        <AwaitingRequestRow kind="approval" title="Allow edit? src/a.ts" />
      </div>
      <div className="pt-6">
        <ApprovalCard request={editApproval} />
      </div>
    </ChatFrame>
  )
})

export const receiptStates = defineFixture({
  render: () => (
    <ChatFrame>
      <AwaitingRequestRow kind="question" title="Which of the three colors should I use?" />
      <RequestReceipt receipt={receipts.approved} />
      <RequestReceipt receipt={receipts.answered} />
      <RequestReceipt receipt={receipts.cancelled} />
      <RequestReceipt receipt={receipts.expired} />
    </ChatFrame>
  )
})

export const receiptDeliveryUncertain = defineFixture({
  render: () => (
    <ChatFrame>
      <RequestReceipt
        receipt={{ ...receipts.expired, answers: ['Allow once'], timeLabel: undefined, deliveryUncertain: true }}
      />
    </ChatFrame>
  )
})

export const receiptAnswerSent = defineFixture({
  render: () => (
    <ChatFrame>
      <RequestReceipt
        receipt={{ ...receipts.answered, status: 'sent', timeLabel: undefined, deliveryUncertain: true }}
      />
    </ChatFrame>
  )
})

export const longApprovalReceipt = defineFixture({
  render: () => (
    <ChatFrame>
      <RequestReceipt
        receipt={{
          title: 'Run this command?',
          detail: `python3 - <<'PY'
${'print("Inspect saved history 🙂")\n'.repeat(32)}# END_OF_FULL_SUBJECT
PY`,
          answers: ['Run once'],
          status: 'resolved'
        }}
      />
    </ChatFrame>
  )
})
