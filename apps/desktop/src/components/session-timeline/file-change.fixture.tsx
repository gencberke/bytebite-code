import { ChatFrame } from '@/fixtures/chat-frame'
import { defineFixture } from '@/fixtures/define-fixture'
import { createdFile, deletedFile, editedFile, manyFiles, renamedFile } from './diff-samples'
import { FileChangeCard } from './file-change-card'
import { TurnChangesCard, TurnChangesUnavailable } from './turn-changes-card'

export const fileChangesFolded = defineFixture({
  render: () => (
    <ChatFrame>
      <div className="flex flex-col gap-1">
        <FileChangeCard file={editedFile} />
        <FileChangeCard file={createdFile} />
        <FileChangeCard file={deletedFile} />
        <FileChangeCard file={renamedFile} />
      </div>
    </ChatFrame>
  )
})

export const fileChangeOpenWithGap = defineFixture({
  render: () => (
    <ChatFrame>
      <FileChangeCard file={editedFile} defaultExpanded />
      <FileChangeCard file={{ ...createdFile, truncated: true }} defaultExpanded />
    </ChatFrame>
  )
})

export const turnChanges = defineFixture({
  render: () => (
    <ChatFrame>
      <TurnChangesCard files={manyFiles} onOpenDiff={() => {}} />
      <TurnChangesCard files={[editedFile]} partial onOpenDiff={() => {}} />
    </ChatFrame>
  )
})

export const turnChangesWithoutGit = defineFixture({
  render: () => (
    <ChatFrame>
      <TurnChangesUnavailable onInitializeGit={() => {}} />
    </ChatFrame>
  )
})

/** Pending: a provider body exists but has no usable line diff. */
export const fileChangeUnavailable = defineFixture({
  render: () => (
    <ChatFrame>
      <FileChangeCard
        file={{ ...editedFile, hunks: [], additions: 0, deletions: 0, diffUnavailable: true }}
        defaultExpanded
      />
    </ChatFrame>
  )
})
