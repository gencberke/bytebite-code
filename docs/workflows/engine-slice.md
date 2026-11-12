# Engine slice

Implementing one agreed engine domain. Applies from roadmap step 3 on.

1. Start only from a spec with status `agreed` (`spec.md`). If behavior you need is not in it, ask the owner and update the spec; do not invent it in code.
2. Extend the contracts first: ids, entities, commands and events, using glossary terms. Regenerate the TypeScript types; never edit them by hand.
3. Read `../testing.md`. Write the fake provider script that drives the behavior, including failure and cancel paths, across the real process boundary.
4. Establish the running-app acceptance path early. Cover user flows through real UI actions, IPC and engine code. Add a small number of headless engine integration tests for invariants that need protocol, ordering or race control; one scenario may cover several invariants. Narrow code tests need a concrete risk or regression, not a test-per-function target.
5. Implement in the engine crates. Engine crates never depend on Tauri or UI types; adapter crates never depend on the engine (`../architecture.md`).
6. If the UI shows this domain, check its view types against the new contracts (`../architecture.md`, "UI and engine seam"). Add a mapping, or a `../design/ui-backlog.md` entry if the UI change belongs to the UI track.
7. Run the repo check command from `AGENTS.md` and the required app acceptance scenarios. Record runtime evidence and remaining gaps. Set the spec status to `implemented` only when the required behavior is verified.

Done when: the check command and required app acceptance pass, the invariants have meaningful coverage, the evidence is reproducible, and the spec status is `implemented`.
