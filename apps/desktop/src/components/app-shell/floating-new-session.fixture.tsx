// Pending proposal, GEN-290 step 2: not approved. New session in the floating layout, the place
// and the branch in its headline ("What should we work on in ledger-api on main?"), each opening
// its picker, and the one-card composer below without location controls. The default state is
// `floating-shell:newSession`; these are its pickers and its other places.
import { gitProject, plainFolder } from '@/components/new-session/new-session-samples'
import type { LaunchLocationView } from '@/components/new-session/new-session-view'
import { defineFixture } from '@/fixtures/define-fixture'
import { FloatingScreenDemo, NewSessionOnBackdrop } from './floating-screen-demo'

const width = 1440

/** Long enough that both headline words end in an ellipsis. */
const longNames: LaunchLocationView = {
  kind: 'project',
  project: { id: 'settlement', name: 'payments-settlement-reconciliation-service' },
  git: {
    branch: 'feat/idempotency-keys-for-settlement-retries',
    branches: ['main', 'feat/idempotency-keys-for-settlement-retries'],
    worktrees: []
  }
}

/** The Project's name opens the Project choice under it. */
export const projectPickerOpen = defineFixture({
  width,
  render: () => (
    <FloatingScreenDemo newSessionOpen center={<NewSessionOnBackdrop location={gitProject} open="project" />} />
  )
})

/** The branch opens the composer's branch picker under it; a branch in a worktree cannot be picked. */
export const branchPickerOpen = defineFixture({
  width,
  render: () => (
    <FloatingScreenDemo newSessionOpen center={<NewSessionOnBackdrop location={gitProject} open="branch" />} />
  )
})

/** A folder that is not a Git repository: its own name, no branch, and the Git note under the composer. */
export const folderWithoutGit = defineFixture({
  width,
  render: () => (
    <FloatingScreenDemo
      newSessionOpen
      center={<NewSessionOnBackdrop location={plainFolder} instanceId="codex-personal" />}
    />
  )
})

/** Without a Project, in a separate workspace for the Session, as the app offers it. */
export const withoutProject = defineFixture({
  width,
  render: () => (
    <FloatingScreenDemo
      newSessionOpen
      center={<NewSessionOnBackdrop location={{ kind: 'folder', path: '', managed: true }} managed />}
    />
  )
})

/** No place chosen yet: the choice follows the question. */
export const noFolderYet = defineFixture({
  width,
  render: () => (
    <FloatingScreenDemo newSessionOpen center={<NewSessionOnBackdrop location={{ kind: 'folder', path: '' }} />} />
  )
})

/** A long Project name and branch: each ends in an ellipsis and its title holds the whole. */
export const longPlaceNames = defineFixture({
  width,
  render: () => <FloatingScreenDemo newSessionOpen center={<NewSessionOnBackdrop location={longNames} />} />
})

/** The harness and model, chosen in the card's model picker as before. */
export const providerPickerOpen = defineFixture({
  width,
  render: () => (
    <FloatingScreenDemo newSessionOpen center={<NewSessionOnBackdrop location={gitProject} open="provider" />} />
  )
})
