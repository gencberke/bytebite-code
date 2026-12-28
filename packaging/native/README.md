# Native desktop test packages (GEN-410)

`scripts/native-package.mjs` builds separate, test-channel packages for the
native Rust desktop candidate (`apps/native`, binary `bytebite-code-native`).
It never touches the Tauri app, the production store or release scripts.

## Invoke

Run from the repository root with the platform's toolchain available:

```sh
# macOS arm64: ad-hoc signed .app plus .app.tar.gz
node scripts/native-package.mjs

# Windows x64: per-user NSIS installer (no browser runtime bootstrap)
node scripts/native-package.mjs
node scripts/native-package.mjs --makensis "C:\Program Files (x86)\NSIS\makensis.exe"

# Linux x64: .deb and/or .pkg.tar.zst; requires the native-page workspace member
node scripts/native-package.mjs
node scripts/native-package.mjs --format deb
node scripts/native-package.mjs --format arch

# Package already built release executables instead of running cargo
node scripts/native-package.mjs --built target/release/bytebite-code-native
node scripts/native-package.mjs --built target/release/bytebite-code-native \
  --built-launcher target/release/bytebite-code-launcher
node scripts/native-package.mjs --built target/release/bytebite-code-native \
  --built-launcher target/release/bytebite-code-launcher \
  --built-page target/release/bytebite-code-native-page
```

Every Cargo build pins `--target` to the host triple, overriding
`CARGO_BUILD_TARGET` and Cargo's configured `build.target`. The packager
requires Cargo to report each expected filename in
`target/<triple>/release/`. The triples are `aarch64-apple-darwin` on macOS,
`x86_64-pc-windows-msvc` on Windows and `x86_64-unknown-linux-gnu` on Linux.
The first build on each platform can recompile target dependencies and use
extra disk space even with a warm `target/release/` cache. Subsequent builds
reuse that platform's target cache.

`--built` skips Cargo. macOS requires an arm64 Mach-O executable. Windows
requires an x86_64 PE32+ GUI executable and rejects DLLs and console apps.
Linux requires an x86_64 ELF executable with the glibc loader. The Linux
check uses program headers and the entry point, so stripped binaries work.

macOS and Linux require `bytebite-code-launcher`. Windows uses Job Objects.
Linux also requires the separate `bytebite-code-native-page` workspace
binary. With `--built`, the packager looks for each required helper beside
the main executable. If a helper lives elsewhere, specify
`--built-launcher` or, on Linux, `--built-page`. Missing helpers fail the run.

The version comes from `apps/native/Cargo.toml` or the inherited workspace
version. Each executable must carry its Cargo binary name and exact package
version in a marker retained by the entry point. Debug assertions disable
this marker. Rebuild unmarked binaries in release mode without `acceptance`
or `driver`. The packager scans for those features and hashes the same bytes
without running them. Each staged executable must match its input before
signing or packing.

The packager checks the checkout again after a Cargo build and before
writing the final record in either mode. A changed commit or worktree
fingerprint fails the run. In `package.json`,
`packagingSource` describes the checkout used to package the app. With
`--built`, `source` is explicitly `null`. Role and version markers detect
mix-ups but cannot authenticate a prebuilt file or prove its source revision.
Verify that revision independently before sharing a private test package.

On Windows use the Tauri NSIS distribution under `%LOCALAPPDATA%\tauri\NSIS`
or an equivalent Unicode NSIS installation with `Include\Win\COM.nsh`,
`Include\Win\Propkey.nsh`, `LogicLib.nsh` and the x86 Unicode System plug-in.
No extra plug-in download is needed.

## Output

The package outputs land under `artifacts/native-packages/<timestamp>/`.

- macOS: `ByteBite Code Native.app` and
  `ByteBite-Code-Native-Test-<version>-macos-arm64.app.tar.gz`
- Windows: `ByteBite-Code-Native-Test-<version>_x64-setup.exe` plus the
  generated `native-installer.nsi`
- Linux: `bytebite-code-native-test_<version>_amd64.deb` and/or
  `bytebite-code-native-test-<version>-1-x86_64.pkg.tar.zst`
- `SHA256SUMS` and `package.json` (source, version, checks, artifact hashes).
  The record's `inputs` lists the path, byte count and SHA-256 of the original
  `main`, plus `launcher` on Unix and `page` on Linux, before macOS signing.

## Test-channel guarantees

- Identity: bundle id `dev.bytebite.code.native`, display name
  `ByteBite Code Native`, package name `bytebite-code-native-test`.
- No automatic updates, no update feed, no update artifacts, no signing keys
  or publication. The script never calls the release update pipeline.
- Production app is not replaced: macOS has its own `.app` bundle, Windows uses
  its own `%LOCALAPPDATA%\ByteBite Code Native` directory, bundle id and
  uninstall key and refuses to install over `ByteBite Code.exe`, and Linux
  installs into `/usr/lib/bytebite-code-native` with a dedicated
  `/usr/bin/bytebite-code-native` symlink, desktop file, icon and docs. The
  Linux launcher and page helper live in the private lib directory so they
  cannot collide with production `/usr/bin/bytebite-code-launcher` or user
  paths. The helper is not exposed as `/usr/bin/bytebite-code-native-page`.
- Windows naming: the installed executable is
  `bytebite-code-native.exe`; no launcher or page helper is bundled, and the
  NSIS installer is per-user (`RequestExecutionLevel user`) with no WebView2
  bootstrapper or browser runtime bootstrap. It installs only the app
  executable, `LICENSE`, `THIRD_PARTY_NOTICES.md` and the uninstaller. Setup
  and removal reject alternate directories and redirected install folders.
  The current user's Start menu shortcut targets the installed executable
  and carries `dev.bytebite.code.native` as its AppUserModelID for toasts.
- macOS signing is ad-hoc only (`codesign --sign -`), with each nested
  executable signed separately and the bundle verified. No Developer ID,
  notary profile or keychain identity is used. `packaging/native/entitlements.plist`
  intentionally grants nothing: no App Sandbox, network, JIT, automation or
  library-validation entitlements are embedded. The packaged app, main
  executable and launcher are verified to carry only ad-hoc signatures.
- Linux packages include the app, the launcher, the required on-demand
  `bytebite-code-native-page` helper, the shared icon, the desktop entry with
  `X-ByteBite-Channel=test`, and LICENSE / THIRD_PARTY_NOTICES.md. Runtime
  dependencies are the curated GPUI/engine list, WebKitGTK 4.1/GTK3/libsoup3
  and isolation prerequisites plus mapped ELF `NEEDED` libraries. Packaging
  requires `readelf` and stops on unmapped libraries. Setting
  `NATIVE_PACKAGE_DEB_DEPENDS` or `NATIVE_PACKAGE_ARCH_DEPENDS` replaces the
  entire dependency list for that format. Arch packages request the OpenSSL
  sonames found in the executables so pacman can select a compatible provider.
  Use `--format arch` for an Arch build linked against OpenSSL 4.
  Arch compression needs `zstd` or a Node with `zstdCompressSync`; `--format deb`
  avoids it.

## Native runtime prerequisites

The packager never downloads, installs, or starts the app, the page helper,
`bwrap`, `Xvfb` or WebKit; it only declares dependencies and builds local
packages. Package installation is done later by the operator.

- **Linux x64:** glibc 2.39+, OpenSSL 3 (or 4 for an Arch build linked
  against it), D-Bus session, curl, git, xdg-utils.
  GPUI needs a Wayland or X11 session, xkbcommon/xkbcommon-x11, Vulkan plus
  EGL/GL, fontconfig/freetype and the bundled launcher. Gated isolated pages
  additionally require `bwrap` from `bubblewrap` (with unprivileged user
  namespaces available), `Xvfb` from `xvfb` / `xorg-server-xvfb`, and
  WebKitGTK 4.1 with GTK3 (`libwebkit2gtk-4.1-0` + `libgtk-3-0t64 | libgtk-3-0`
  - `libsoup-3.0-0` on Debian/Ubuntu, `webkit2gtk-4.1` + `gtk3` + `libsoup3` on
    Arch). `bytebite-code-native-page` is launched only on demand for a gated
    isolated page; it is not started with the main window. If these runtime
    prerequisites are missing, the gated page must fail closed without fetching
    or installing anything, and no user configuration, cache or home paths are
    modified by this packaging.
- **Windows x64:** main executable `bytebite-code-native.exe`; no page helper
  bundle, no launcher, no WebView2 bootstrap or automatic browser runtime
  download/install. Installer runs per-user and does not elevate.
- **macOS arm64:** `ByteBite Code Native.app` with a minimal Info.plist and
  empty entitlements, ad-hoc signed only; no automatic downloads or updates
  and no page helper bundle.

The script does not install or run installers, does not contact external
services, and keeps build and staging files under `target/`.
