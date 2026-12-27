# Documentation and project workflows

> Archived 2026-12-27 from `docs/plans/documentation.md`. [GEN-379](https://linear.app/gencberke/issue/GEN-379) closed as Done on 2026-12-26 (`96c4f0cc..267da31d`). Current maintenance rules live in [documentation maintenance](../workflows/documentation.md) and the [documentation map](../README.md). Follow-up tooling landed separately under [GEN-387](https://linear.app/gencberke/issue/GEN-387).

Status: active. [GEN-379](https://linear.app/gencberke/issue/GEN-379)
owns progress and handoffs. On December 25, 2026 the owner requested the
documentation changes below. This assignment covers instructions and public
templates only. No release, CI change or personal agent configuration change.

## Outcome and scope

An agent can pick up a task without earlier chats. The owner can see what to
try and decide without reconstructing project history. Users and contributors
can get help and contribute without private Linear access.

The lead implementing GEN-379 owns completion, the shared indexes and all
documentation paths below. Keep each change independently usable on `main`.
Follow the [existing maintenance rules](../workflows/documentation.md) when
moving material. Preserve old links, evidence, decisions and attribution.
Keep live work and next actions on the issue.

Keep maintenance light. Update the source of a changed fact in the same
change and use existing checks. No scheduled audit or new tracking system.
Changes to fixture code, hooks, test selection, caching, CI, packaging or
automation need separate implementation work. Describe only what works today.

Before changing each route, identify the reader, the decision they need
to make, the one place that owns the answer and what changes it. Replace
duplicate instructions with links. Check the route again after the change.

## Delivery order

### 1. Product identity and agent instructions

Start with [product](../product.md), [AGENTS](../../AGENTS.md), the
[working agreement](../working-agreement.md) and [map](../README.md).
Compare a small sidebar fix with a new feature before changing the reading
paths. Record which sections actually affect either decision.

- Lead with the owner's daily work across harnesses and models. Keep broader
  developer tools as future direction. Define “cheap” as responsive, predictable
  and efficient use of time, CPU, disk, memory and model allowance while preserving
  user control, reliability and visual quality.
- Make the main session responsible for integration and the outcome.
  Let it decide small in-scope product details, announce meaningful UX
  improvements and continue, and ask before changing scope or visual direction.
  Keep independent Product Design and QA checks for their respective risks.
  Keep push, publishing, installation, live model use and deletion within
  explicit authority. Separate contributor and maintainer paths at entry.
- Reuse prior decisions. Research unresolved questions proportionally, using
  T3 Code and other relevant sources as inputs. Retire mandatory Orca and Capy
  lookups. Supersede conflicting parts of D-50, D-48, D-53 and D-75 as
  their replacements land. Reconcile conflicting guidance in workflows, design and references
  in the same change. Preserve attribution in [notices](../../THIRD_PARTY_NOTICES.md).
- Keep one agent entry point. Route project catch-up to [status](../status.md)
  on demand. Check Claude and Codex instructions against the resulting routes.

**Pass when** the small fix reaches its component, visual rules and checks
without milestone history, and the feature route explains when to research,
propose a design or ask for a decision. Try both paths immediately.
The later clean-checkout review tests them independently.

### 2. Feedback, prioritization and handoff

Update [tracking](../workflows/tracking.md), [plans](README.md) and the
[roadmap](../roadmap.md). Trace [GitHub #5](https://github.com/gencberke/bytebite-code/issues/5)
to [GEN-373](https://linear.app/gencberke/issue/GEN-373).

- Keep public reports and contributor discussion on GitHub. Check for
  duplicates, link confirmed bugs or owner-selected ideas to Linear and
  identify who follows up after release. Respect public posting permissions.
- A routine fix finished in one session can end with its commit. Track
  new features and work needing coordination, later action or owner review.
  Assign to the owner only when a decision is needed. Keep the outcome,
  acceptance, current state, next action and links easy to find. Use signed
  comments for evidence and handoff. Read older history to resolve gaps.
- Keep technical plans for significant dependencies, risk or handoffs.
  At `4cdfcec9`, 11 of 17 plans had their main indexed issues marked Done.
  Check related issues and outstanding obligations before retiring each.
  For example, check [GEN-371](https://linear.app/gencberke/issue/GEN-371)
  before archiving the visual replies plan. Transfer surviving work first.

**Pass when** a new agent can resume from the issue and checkout, and an
owner can distinguish a decision, unfinished engineering and published work.

### 3. Architecture and behavior

Keep boundaries, data flows, invariants, rationale and code entry points in
[architecture](../architecture.md). Replace hand-maintained module inventories
with links to source. Keep local technical notes beside code where they
explain a constraint that is hard to discover.

Review the [spec index](../specs/README.md) by user action. Start with
Session delegation, then cover the remaining domains. Keep behavior,
provider differences, guarantees, failures and acceptance together.
Consolidate overlap, move historical observations out of current guidance
and resolve misleading draft labels. Preserve decisions and old identifiers.

**Pass when** architecture points to source instead of listing modules,
settled specs are distinguishable from proposals, and the delegation rules
are accessible without the build diary. Compare the answers about child
requests and archive expiry before and after to guard against lost guarantees.
Screen all domains and edit only those with concrete issues.

### 4. Design, verification and release

Reconcile [surfaces](../design/surfaces.md), [design acceptance](../design/ui-implementation-checkpoint.md),
[UI comparison](../workflows/ui-parity.md), [testing](../testing.md),
[platforms](../platforms.md), tracking and [release](../workflows/release.md).

- Preview new designs before integration. Label design previews and real
  app captures. Retain approved images and revision identity. Keep reusable
  components and hard-to-reproduce states available. Identify temporary
  prototypes by purpose. Leave code removal and dependency inventory to
  separate work. Link durable approved references in `docs/images/` from the checkpoint.
  Small corrections to an approved design can close on matching app proof.
- Match checks to risk. Reuse evidence only when relevant inputs, platform
  and conditions still match. Distinguish local behavior checks, CI packaging,
  signatures, installed upgrades and recovery. Document current command defaults
  and when focused checks are available. For performance claims compare the
  same workload before and after, including any extra provider requests.
- Reserve In Review for specific owner decisions. Beta can precede visual
  acceptance. Record the released build on still-open reviews. Before Stable,
  show only pending reviews in the candidate.
  Close only explicitly covered items. Missing technical proof remains open.
  Explicit permission to publish a named release covers its required push,
  CI and publication after checks. Pause for unmet Stable decisions or new
  risk. Respect separate authorization for focused checks, installation,
  draft deletion and public replies.

**Pass when** [GEN-367](https://linear.app/gencberke/issue/GEN-367) can be
traced to [0.3.1](../../apps/desktop/releases/0.3.1.md) without inferring
visual acceptance from distribution. Rehearse a failed upgrade and identify
the recovery and support steps.

### 5. Public entry and validation

Align [README](../../README.md), [contributing](../../CONTRIBUTING.md),
GitHub templates and navigation. Include Windows setup, support after an
update failure and an outside coding agent without Linear access. From a clean checkout without sibling repos,
private notes or local artifacts, follow installation, first Session, safe
bug reporting, contribution, review and support. Use a fresh read-only agent
for the [continuation check](../workflows/documentation.md#continuation-check).
Compare the two reading paths from step 1 and remove unnecessary detours.

Rehearse one real change from feedback through review, release and user
follow-up using existing records. Record gaps without publishing or contacting
users. Have the owner assess the catch-up, design and Stable review paths.
Keep unresolved acceptance on GEN-379.

For each documentation change check inbound links and affected paths,
preview `pnpm check --quick --dry-run` after staging and run `pnpm check --quick`.
Confirm documentation and whitespace pass. Repeat `pnpm docs:check` in the
clean checkout after reorganization. Retire this plan once obligations transfer.

## Implementation review

- **State:** not applicable. This assignment changes documentation and public templates only.
- **Last review:** no application implementation. Record the independent
  navigation check and any remaining acceptance on GEN-379.
- **Open findings:** see the issue for documentation findings.
