import type { BranchList, BranchSwitchOutcome, BranchTarget, SwitchBranchRequest } from '../generated/contracts'

/** The local branches of a target's workspace repository, and switching between them (branch-switching spec). */
export interface BranchSource {
  read(target: BranchTarget): Promise<BranchList>
  switch(request: SwitchBranchRequest): Promise<BranchSwitchOutcome>
}
