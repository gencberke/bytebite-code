# Review

Judging existing work. A review changes nothing.

1. Establish what is being reviewed: a diff, a set of files or a step's output. Read the spec, decision or roadmap step it claims to satisfy.
2. Check, in this order:
   - correctness against the spec or the step's "done when";
   - the rules in [AGENTS.md](../../AGENTS.md) (scope, terms, engine boundary, design tokens, naming, tests);
   - consistency with each fact's owner in the [documentation map](../README.md#one-home-per-fact);
   - whether running-app evidence demonstrates the required user flows ([testing.md](../testing.md)), and whether tests or fixtures would catch a regression rather than only mirror the implementation.
   For UI interaction or accessibility, use the applicable [focused checks](ui-review.md).
   For a whole connected UI screen, also use the shared reviewer protocol in
   [UI parity](ui-parity.md); upstream Orca-only criteria are not Sphyrna requirements.
3. Report findings most severe first, each with a file and line and a concrete consequence. Do not report style preferences the rules do not support.
4. Split the findings into owner decisions and mechanical fixes. Apply fixes only within an authorized change. Preserve the review as a dated observation of its revision; current unresolved items become Linear issues ([tracking](tracking.md)) when the owner asks for them to be filed. A source fix is not runtime or visual acceptance. Read-only review itself files or changes no issue.
5. For implementation review, report the reviewer identity, date, scope, exact
   revision/snapshot, result and open finding IDs for the plan's
   [review record](../plans/README.md#implementation-review). The completion owner
   records it; the reviewer remains read-only. A follow-up states which changed
   scope it covered and which previous findings remain open.
