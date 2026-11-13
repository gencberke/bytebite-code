# Spec

Writing the precise behavior of one domain before it is implemented.

1. Check that every capability the spec covers is Keep, or the Keep part of a Partial row, in [t3code-inventory.md](../reference/t3code-inventory.md). Do not specify Later or Cut parts; name them under "Differences from the reference".
2. Read the decisions the domain touches in [decisions.md](../decisions.md) and the matching open questions in [architecture.md](../architecture.md).
3. Read the reference behavior ([reference-port.md](reference-port.md)) and existing findings in `../reference/`.
4. Write `docs/specs/<domain>.md` from the template in [README.md](../specs/README.md), in language-neutral terms. Every invariant must be checkable by a test.
5. Put every behavior choice the owner has not made under "Open questions" with a recommendation. Do not settle it in the text.
6. Add the spec to the index in [README.md](../specs/README.md) with status `draft`.
7. Present the open questions to the owner. When they agree, set the status to `agreed`. If an answer constrains later work, add it to [decisions.md](../decisions.md) too.

8. Keep the spec current by domain. When it replaces a milestone spec, preserve inherited invariants and acceptance scenarios, then archive the old boundary using [documentation maintenance](documentation.md).

Done when: the spec is `agreed` and could be implemented and tested without opening a reference.
