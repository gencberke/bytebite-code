import type { ReactNode } from 'react'
import { defineFixture } from '@/fixtures/define-fixture'
import { ProjectPicker } from './project-picker'
import { projectList } from './new-session-samples'
import { NewSessionDemo } from './new-session-demo'
import { gitProject, longNamesProject, plainFolder } from './new-session-samples'
import { imageDraft, mixedDraftAttachments } from '@/components/composer/composer-samples'

/** The session view's size, with room above the composer for the launch menus. */
function Frame({ children }: { children: ReactNode }) {
  return <div className="flex h-150 w-200 flex-col bg-chat-canvas">{children}</div>
}

export const gitProjectReady = defineFixture({
  render: () => (
    <Frame>
      <NewSessionDemo location={gitProject} />
    </Frame>
  )
})

export const folderWithoutGit = defineFixture({
  render: () => (
    <Frame>
      <NewSessionDemo location={plainFolder} instanceId="codex-personal" />
    </Frame>
  )
})

// GEN-281: an image draft on the launch canvas, with thumbnails on the text's leading edge.
export const imageDraftThumbnails = defineFixture({
  render: () => (
    <Frame>
      <NewSessionDemo location={gitProject} draft={imageDraft} attachments={mixedDraftAttachments} />
    </Frame>
  )
})

export const projectPickerOpen = defineFixture({
  render: () => (
    <Frame>
      <NewSessionDemo location={gitProject} open="project" />
    </Frame>
  )
})

// Pending owner review for the projectless target.
export const managedPickerOpen = defineFixture({
  render: () => (
    <Frame>
      <ProjectPicker
        location={{ kind: 'folder', path: '', managed: true }}
        projects={[]}
        onProjectChange={() => {}}
        onChooseFolder={() => {}}
        onAddProject={() => {}}
        defaultOpen
        managed
      />
    </Frame>
  )
})

export const providerPickerOpen = defineFixture({
  render: () => (
    <Frame>
      <NewSessionDemo location={gitProject} open="provider" />
    </Frame>
  )
})

export const workspacePickerOpen = defineFixture({
  render: () => (
    <Frame>
      <NewSessionDemo location={gitProject} open="workspace" />
    </Frame>
  )
})

export const baseBranchSubmenuOpen = defineFixture({
  render: () => (
    <Frame>
      <NewSessionDemo
        location={gitProject}
        open="base-branch"
        workspace={{ kind: 'new-worktree', baseBranch: 'develop' }}
      />
    </Frame>
  )
})

export const recentFoldersPicker = defineFixture({
  render: () => (
    <Frame>
      <ProjectPicker
        projects={projectList}
        location={plainFolder}
        recentFolders={['/Users/example/work/notes', '/Users/example/work/sandbox']}
        onRecentFolder={() => {}}
        onProjectChange={() => {}}
        onChooseFolder={() => {}}
        onAddProject={() => {}}
        defaultOpen
      />
    </Frame>
  )
})

// Pending (GEN-290, owner 2026-12-03): the Project and the branch in the headline, each opening its
// picker below it, and the card composer under it without location controls. Not wired.
export const headlineGitProject = defineFixture({
  render: () => (
    <Frame>
      <NewSessionDemo location={gitProject} headline />
    </Frame>
  )
})

export const headlineProjectPickerOpen = defineFixture({
  render: () => (
    <Frame>
      <NewSessionDemo location={gitProject} headline open="project" />
    </Frame>
  )
})

export const headlineBranchPickerOpen = defineFixture({
  render: () => (
    <Frame>
      <NewSessionDemo location={gitProject} headline open="branch" />
    </Frame>
  )
})

/** A folder that is not a Git repository: its own name, no branch, and the Git note under the card. */
export const headlineFolderWithoutGit = defineFixture({
  render: () => (
    <Frame>
      <NewSessionDemo location={plainFolder} headline instanceId="codex-personal" />
    </Frame>
  )
})

/** Without a Project, in a separate workspace for the Session. */
export const headlineWithoutProject = defineFixture({
  render: () => (
    <Frame>
      <NewSessionDemo location={{ kind: 'folder', path: '', managed: true }} managed headline />
    </Frame>
  )
})

/** A long Project name and branch end in an ellipsis; the title holds the whole name. */
export const headlineLongNames = defineFixture({
  render: () => (
    <Frame>
      <NewSessionDemo location={longNamesProject} headline />
    </Frame>
  )
})

// Pending (GEN-74): where the Session works, chosen from the headline. Variant A, recommended and
// wired: the branch word opens the workspace menu; Current checkout opens its branches, New
// worktree its base branches, and existing worktrees are listed under them.
const workspaceA = (props: Partial<Parameters<typeof NewSessionDemo>[0]>) =>
  defineFixture({
    render: () => (
      <Frame>
        <NewSessionDemo location={gitProject} headline workspaceMenu="A" {...props} />
      </Frame>
    )
  })

export const workspaceMenuA = workspaceA({})
export const workspaceMenuAOpen = workspaceA({ open: 'workspace' })
export const workspaceMenuACheckoutBranches = workspaceA({ open: 'checkout-branch' })
export const workspaceMenuABaseBranches = workspaceA({
  open: 'base-branch',
  workspace: { kind: 'new-worktree', baseBranch: 'develop' }
})
export const workspaceMenuANewWorktree = workspaceA({ workspace: { kind: 'new-worktree', baseBranch: 'develop' } })
export const workspaceMenuAExistingWorktree = workspaceA({ workspace: { kind: 'worktree', id: 'wt-idempotency' } })

// Pending (GEN-74), for comparison: variant B, a workspace word before the branch word.
export const workspaceMenuB = workspaceA({ workspaceMenu: 'B' })
export const workspaceMenuBOpen = workspaceA({ workspaceMenu: 'B', open: 'workspace' })
export const workspaceMenuBNewWorktree = workspaceA({
  workspaceMenu: 'B',
  workspace: { kind: 'new-worktree', baseBranch: 'develop' }
})

// Pending (GEN-74), for comparison: variant C, the approved workspace picker in the composer's foot.
export const workspaceMenuC = workspaceA({ workspaceMenu: 'C' })
export const workspaceMenuCOpen = workspaceA({ workspaceMenu: 'C', open: 'workspace' })
