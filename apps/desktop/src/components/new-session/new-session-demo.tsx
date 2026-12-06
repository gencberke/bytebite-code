// Fixture support: the empty session view wired to local state, so the pickers respond in the
// gallery. Screens wire it to the engine instead.
import { useState, type ReactNode, type RefObject } from 'react'
import { BranchPicker } from '@/components/composer/branch-picker'
import { CardComposerDemo } from '@/components/composer/card-composer-demo'
import { ComposerDemo } from '@/components/composer/composer-demo'
import type { AttachmentView } from '@/components/composer/composer-view'
import { NewSessionLaunch, newSessionPlaceholder } from './new-session-launch'
import { instances, projectList } from './new-session-samples'
import type { GitCheckoutView, LaunchLocationView, WorkspaceChoice } from './new-session-view'
import { ProjectPicker } from './project-picker'
import { WorkspacePicker, workspaceLead } from './workspace-picker'

export type NewSessionDemoProps = {
  location: LaunchLocationView
  instanceId?: string
  open?: 'project' | 'provider' | 'workspace' | 'base-branch' | 'branch' | 'checkout-branch'
  workspace?: WorkspaceChoice
  art?: ReactNode
  backdrop?: (quiet: RefObject<HTMLElement | null>) => ReactNode
  draft?: string
  attachments?: AttachmentView[]
  /**
   * The app's New session (GEN-290): the headline names the place and the branch and opens their
   * pickers, and the card composer below holds no location controls. Without it, the composer of
   * the earlier design holds the place in its capsules.
   */
  headline?: boolean
  /** Without a Project: a separate workspace for the Session, as the managed app offers. */
  managed?: boolean
  /**
   * Pending (GEN-74), with `headline`: where the Session works. `A` makes the branch word open the
   * workspace menu, with the checkout's branches in its submenu; `B` adds a workspace word before
   * the branch; `C` puts the workspace picker in the composer's foot.
   */
  workspaceMenu?: 'A' | 'B' | 'C'
}

export function NewSessionDemo(props: NewSessionDemoProps) {
  const [location, setLocation] = useState(props.location)
  const [workspace, setWorkspace] = useState<WorkspaceChoice>(props.workspace ?? { kind: 'checkout' })
  const projectPicker = (appearance: 'control' | 'headline') => (
    <ProjectPicker
      projects={projectList}
      location={location}
      managed={props.managed}
      appearance={appearance}
      onProjectChange={(id) => {
        const project = projectList.find((candidate) => candidate.id === id)
        if (project)
          setLocation({
            kind: 'project',
            project,
            git: { branch: 'main', branches: ['main'], worktrees: [] }
          })
      }}
      onChooseFolder={() => undefined}
      onAddProject={() => undefined}
      defaultOpen={props.open === 'project'}
    />
  )

  const pinnedMenu =
    props.open === 'workspace' || props.open === 'base-branch' || props.open === 'checkout-branch'
      ? props.open
      : undefined
  const menu = props.workspaceMenu
  const git = location.git
  const branchWord = git ? (
    <HeadlineBranchPicker
      key={location.kind === 'project' ? location.project.id : location.path}
      git={git}
      open={props.open === 'branch'}
    />
  ) : undefined
  const headlineCheckout =
    !git || !menu || menu === 'C' ? (
      branchWord
    ) : menu === 'A' ? (
      <WorkspacePicker
        appearance="headline"
        git={git}
        choice={workspace}
        onChoiceChange={setWorkspace}
        checkoutBranches={{
          list: { status: 'ready', branches: git.branches.map((name) => ({ name, current: name === git.branch })) },
          onPick: () => undefined
        }}
        defaultOpen={pinnedMenu}
      />
    ) : (
      <>
        <WorkspacePicker
          appearance="headline"
          git={git}
          choice={workspace}
          onChoiceChange={setWorkspace}
          checkoutLabel="this checkout"
          defaultOpen={pinnedMenu}
        />
        {workspace.kind === 'checkout' ? <>, on {branchWord}</> : null}
      </>
    )
  const headlineLead = !git || !menu || menu === 'C' ? 'on' : menu === 'A' ? workspaceLead(workspace) : 'in'

  if (props.headline)
    return (
      <NewSessionLaunch
        location={location}
        art={props.art}
        backdrop={props.backdrop}
        place={projectPicker('headline')}
        checkout={headlineCheckout}
        checkoutLead={headlineLead}
        composer={
          <CardComposerDemo
            draft={props.draft}
            attachments={props.attachments}
            placeholder={newSessionPlaceholder}
            instances={instances}
            instanceId={props.instanceId ?? 'claude'}
            open={props.open === 'provider' ? 'models' : undefined}
            place={
              git && menu === 'C' ? (
                <WorkspacePicker git={git} choice={workspace} onChoiceChange={setWorkspace} defaultOpen={pinnedMenu} />
              ) : undefined
            }
          />
        }
      />
    )

  return (
    <NewSessionLaunch
      location={location}
      art={props.art}
      backdrop={props.backdrop}
      composer={
        <ComposerDemo
          draft={props.draft}
          attachments={props.attachments}
          placeholder={newSessionPlaceholder}
          locationControls={
            <>
              {projectPicker('control')}
              {location.git ? (
                <WorkspacePicker
                  git={location.git}
                  choice={workspace}
                  onChoiceChange={setWorkspace}
                  defaultOpen={props.open === 'workspace' || props.open === 'base-branch' ? props.open : undefined}
                />
              ) : null}
            </>
          }
          instances={instances}
          instanceId={props.instanceId ?? 'claude'}
          open={props.open === 'provider' ? 'models' : undefined}
        />
      }
    />
  )
}

/**
 * The branch in the headline, opening the composer's branch picker today has: picking one makes it
 * the draft's branch, as the real draft does until its first message switches to it.
 */
function HeadlineBranchPicker({ git, open: pinned }: { git: GitCheckoutView; open: boolean }) {
  const [branch, setBranch] = useState(git.branch)
  const [open, setOpen] = useState(pinned)
  const worktrees = new Map(git.worktrees.map((worktree) => [worktree.branch, worktree.name]))
  return (
    <BranchPicker
      appearance="headline"
      checkout={{ label: branch, isWorktree: false, detached: false }}
      list={{
        status: 'ready',
        branches: git.branches.map((name) => ({
          name,
          current: name === branch,
          ...(worktrees.has(name) ? { worktree: worktrees.get(name) } : {})
        }))
      }}
      open={open}
      onOpenChange={setOpen}
      onPick={(name) => {
        setBranch(name)
        setOpen(false)
      }}
      onConfirm={() => undefined}
      pinned={pinned}
    />
  )
}
