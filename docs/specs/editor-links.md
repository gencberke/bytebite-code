# Editor links

Status: agreed

## Purpose

Open a workspace target in the selected editor. The [file viewer](workspace-files.md) owns inline previews.

General saves the editor for explicit editor actions and
conversation links routed to the editor. The native System open and Retry
passed before the routing change. Updated native routing and positioning in
installed VS Code and Cursor remain unverified.

Source: [GEN-24](https://linear.app/gencberke/issue/GEN-24),
[GEN-119](https://linear.app/gencberke/issue/GEN-119),
[attachment and editor link research](../reference/journey-j07-attachments-findings.md).
Upstream references include T3 Code `bbdc7dca320ee4fbc7131498aaffef2fa1eb3d41`
(`packages/contracts/src/editor.ts`, `packages/shared/src/editor.ts`,
`apps/server/src/process/externalLauncher.ts`).
[VS Code's argument parser](https://github.com/microsoft/vscode/blob/main/src/vs/base/common/extpath.ts)
documents the ambiguity of colons in positioned paths.

## Preference and request

The **Editor** control in General autosaves `system`, `vscode`
or `cursor` as the `editor` setting. A failed save keeps the committed choice
in use and exposes Retry. An absent setting selects System. An unrecognized saved value asks the
user to choose an editor in Settings. Editor selection survives restart and
continues to refer to the same choice if its application becomes unavailable.

An editor action sends the saved Session ID, path, and optional
one-based line and column through `open_editor`. A column requires a line. The
host reads the Session's stored workspace and committed editor together. It
uses the saved workspace for relative references and the specified path for
absolute references. A relative reference requires the workspace to exist at its
recorded location. The host resolves file symlinks and opens existing regular
files, including absolute files outside the workspace.

[Workspace files](workspace-files.md#file-links-in-the-conversation) owns
conversation link parsing, the **Open file links in** setting and the viewer.
Links default to the side panel. Both **Open in editor** in the viewer and
links with the editor destination use `open_editor`. A line range forwards
its start, and a positioned reference forwards its column when present.

## Launch and feedback

- System sends the file to the macOS default text editor through the system
  text-open action. This sends scripts as documents. A line or column request
  produces an explanation that macOS opens the file without positioning it.
- On Windows, System opens the file as a document in Notepad from the Windows
  system directory. File associations and PATH do not select the System editor.
  It reports the same positioning limitation. If Notepad is missing, the user
  can select VS Code or Cursor. Named editors resolve from `%LOCALAPPDATA%\Programs` or
  `%ProgramFiles%` (`Microsoft VS Code\Code.exe`, `cursor\Cursor.exe`), then
  from a safe PATH entry holding the editor's executable or its `.cmd`
  launcher, which is read, never run, for the executable it starts. A drive's
  colon does not count as a colon in the path. The editor starts detached,
  without inherited handles and without `ELECTRON_RUN_AS_NODE`,
  `VSCODE_IPC_HOOK_CLI` or `VSCODE_DEV`.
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

The notice belongs to the Session whose link was activated and appears where
the request was made: beside the composer for a conversation link, and above
the file in the side panel for the viewer's **Open in editor** while that file's
tab is shown. It shows the request while the editor is opening and explains a
launcher failure or position limitation when the host returns one. Retry opens
the same path and position for that Session using the current committed editor,
and reports in the same place.

## Evidence

The host process tests exercise scripted launchers with exact argument capture
and without opening an editor. The engine test reopens the real store and checks
the Session workspace and saved choice. The focused desktop case exercises a
real System open, missing file recovery through Retry, and position limitation
feedback. The named-editor launch tests capture the arguments, while installed
VS Code and Cursor positioning remains outside the native case.

Scripted desktop checks exercise the side-panel destination, inclusive range
reveal, column forwarding, and the direct editor destination after a failed
save is retried. The engine's confined workspace reads cover outside-workspace
classification before file opening.

## Acceptance

Open a target with the saved editor. On launch failure check the feedback and Retry against the same target.
