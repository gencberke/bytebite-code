# Spec

Writing the precise behavior of one domain before it is implemented.

1. Check that every capability the spec covers is Keep, or the Keep part of a Partial row, in [t3code-inventory.md](../reference/t3code-inventory.md). Do not specify Later or Cut parts; name them under "Differences from the reference".
2. Read the decisions the domain touches in [decisions.md](../decisions.md) and the matching open questions in [architecture.md](../architecture.md).
3. Read the reference behavior ([reference-port.md](reference-port.md)) and existing findings in `../reference/`.
4. Write `docs/specs/<domain>.md` from the template in [README.md](../specs/README.md), in language-neutral terms. Every invariant must be checkable by a test.
5. Behavior the owner has not chosen follows T3 Code (D-50): write what T3 Code does into the text as the behavior, and name the commit and paths you read in the `Source` line. Put under "Open questions", with a recommendation, only a departure from T3 Code, a case it has no answer for, or something a provider cannot do. Do not settle those in the text. D-50 settles how something in scope behaves, never whether it is in scope: a part that step 1 or a decision puts outside the milestone stays out until the owner brings it in.
6. Add the spec to the index in [README.md](../specs/README.md) with status `draft`.
7. A spec with no open question is `agreed` without waiting for the owner. Otherwise put the open questions to the owner in the issue and set the status to `agreed` when they are answered. If an answer constrains later work, add it to [decisions.md](../decisions.md) too.

8. Keep the spec current by domain. When it replaces a milestone spec, preserve inherited invariants and acceptance scenarios, then archive the old boundary using [documentation maintenance](documentation.md).

Done when: the spec is `agreed` and could be implemented and tested without opening a reference.
