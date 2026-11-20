# Editor links

Status: draft. The host operation and saved preference are implemented. The
desktop link action, visible feedback and native acceptance are pending.

Source: [GEN-24](https://linear.app/gencberke/issue/GEN-24),
[GEN-119](https://linear.app/gencberke/issue/GEN-119),
[attachment and editor link research](../reference/journey-j07-attachments-findings.md),
and T3 Code `bbdc7dca320ee4fbc7131498aaffef2fa1eb3d41`
(`packages/contracts/src/editor.ts`, `packages/shared/src/editor.ts`,
`apps/server/src/process/externalLauncher.ts`).
[VS Code's argument parser](https://github.com/microsoft/vscode/blob/main/src/vs/base/common/extpath.ts)
documents the ambiguity of colons in positioned paths.

## Preference and request

The global `editor` setting stores `system`, `vscode` or `cursor` as a JSON
string. An absent setting selects System. An unrecognized saved value asks the
user to choose an editor in Settings. Editor selection survives restart and
continues to refer to the same choice if its application becomes unavailable.

An explicit file link action sends the saved Session ID, path, and optional
one-based line and column through `open_editor`. A column requires a line. The
host reads the Session's stored workspace and committed editor together. It
uses the saved workspace for relative references and the specified path for
absolute references. A relative reference requires the workspace to exist at its
recorded location. The host resolves file symlinks and opens existing regular
files, including absolute files outside the workspace.

## Launch and feedback

- System sends the file to the macOS default text editor through the system
  text-open action. This sends scripts as documents. A line or column request
  produces an explanation that macOS opens the file without positioning it.
- VS Code and Cursor receive a file and position as a single argument after
  `--goto`. Cursor also receives `--classic`, following T3 Code. For positioned
  paths containing a colon, the host sends the exact file path as a file-only
  request and explains why positioning was skipped. For paths ending in a space
  or tab, the host asks the user to choose System, because the named editor's
  argument processing can trim those characters. Editor workspace documents
  require System for a text-only open.
- Named editors resolve from their stable app bundles in the user's Applications
  folder or `/Applications`, then an executable in a safe absolute PATH entry.
  Discovery excludes the host's current directory and the Session workspace
  from PATH lookup, including symlink destinations. Launch uses the resolved
  executable and an argument array. The child runs from a neutral directory
  with the standard system utility search path and local editor routing.
- Missing files, unusable workspaces, unsupported positions, unavailable
  editors, launch failures, a nonzero launcher exit and a response deadline
  surface errors. Successful results report whether the launcher received the
  position and include any explanation. The editor can still decide how to
  display the file. The saved choice is preserved after success or failure.

## Evidence

The host process tests exercise scripted launchers with exact argument capture
and without opening an editor. The engine test reopens the real store and checks
the Session workspace and saved choice. The assembled desktop still needs a
link click and visible feedback check for each editor path.
