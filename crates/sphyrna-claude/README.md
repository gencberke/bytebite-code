# Claude Code adapter

`ClaudeProvider::installed(ExecutableSearch::environment())` discovers the installed CLI; `ClaudeProvider::new(path)` selects a specific executable. Manual is the default mode; `with_mode` also supports Accept edits and Plan. Setup checks authenticate and read the catalog without starting a Turn. Each Turn runs in an owned process.

Claude's catalog does not report a default effort. The initial selection presented by the app is `medium` when available, otherwise the first supported effort; this is an app choice, not a provider-reported default. A Turn always sends its selected effort explicitly.
