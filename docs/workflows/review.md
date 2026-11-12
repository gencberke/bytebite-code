# Review

Judging existing work. A review changes nothing.

1. Establish what is being reviewed: a diff, a set of files or a step's output. Read the spec, decision or roadmap step it claims to satisfy.
2. Check, in this order:
   - correctness against the spec or the step's "done when";
   - the rules in `AGENTS.md` (scope, terms, engine boundary, design tokens, naming, tests);
   - consistency with the docs that own each fact (`../working-agreement.md`, "One home per fact");
   - whether running-app evidence demonstrates the required user flows (`../testing.md`), and whether tests or fixtures would catch a regression rather than only mirror the implementation.
   For a whole UI screen, use `../design/orca-reference/ux-review-rubric.md`.
3. Report findings most severe first, each with a file and line and a concrete consequence. Do not report style preferences the rules do not support.
4. Split the findings into owner decisions and mechanical fixes. Apply the fixes only when the owner says so.
