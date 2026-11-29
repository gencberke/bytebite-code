import AppKit
import ApplicationServices
import CoreGraphics
import Foundation

// Shows, hides, closes or reports one acceptance host by its exact PID; never by application name.
// Prints one JSON object. Its state fields are read before this process acts.
// `close` presses the window's own close button and `reopen` clicks the host's Dock tile, as a person
// would (GEN-76); both need Accessibility access, as the native Quit cases do.

func fail(_ message: String) -> Never {
    FileHandle.standardError.write(Data((message + "\n").utf8))
    exit(1)
}

func attribute(_ element: AXUIElement, _ name: String) -> CFTypeRef? {
    var value: CFTypeRef?
    return AXUIElementCopyAttributeValue(element, name as CFString, &value) == .success ? value : nil
}

/// The login session's lock state. A locked screen stops every window's frames.
func screenLocked() -> Bool {
    let session = CGSessionCopyCurrentDictionary() as? [String: Any] ?? [:]
    return session["CGSSessionScreenIsLocked"] as? Bool ?? false
}

guard CommandLine.arguments.count == 3, let pid = pid_t(CommandLine.arguments[1]), pid > 1 else {
    fail("Expected the acceptance host PID and a mode: state, hide, restore, close or reopen.")
}
let mode = CommandLine.arguments[2]
guard ["state", "hide", "restore", "close", "reopen"].contains(mode) else {
    fail("Unknown window visibility mode \(mode).")
}

/// Presses an element's AXPress action; a host may answer before its reply arrives.
func press(_ element: AXUIElement) -> Bool {
    let result = AXUIElementPerformAction(element, kAXPressAction as CFString)
    return result == .success || result == .cannotComplete
}

/// The host's own tile in the Dock, found by its running application's name or location.
func dockTile(for app: NSRunningApplication) -> AXUIElement? {
    guard let dock = NSRunningApplication.runningApplications(withBundleIdentifier: "com.apple.dock").first else {
        return nil
    }
    let locations = [app.bundleURL, app.executableURL].compactMap { $0?.standardizedFileURL }
    func search(_ element: AXUIElement) -> AXUIElement? {
        if attribute(element, kAXRoleAttribute) as? String == "AXDockItem" {
            let url = (attribute(element, kAXURLAttribute) as? URL)?.standardizedFileURL
            if url.map(locations.contains) == true || attribute(element, kAXTitleAttribute) as? String == app.localizedName {
                return element
            }
        }
        for child in attribute(element, kAXChildrenAttribute) as? [AXUIElement] ?? [] {
            if let tile = search(child) { return tile }
        }
        return nil
    }
    return search(AXUIElementCreateApplication(dock.processIdentifier))
}

var report: [String: Any] = ["pid": Int(pid), "mode": mode, "screenLocked": screenLocked()]
guard let app = NSRunningApplication(processIdentifier: pid) else {
    report["running"] = false
    print(String(data: try! JSONSerialization.data(withJSONObject: report, options: [.sortedKeys]), encoding: .utf8)!)
    exit(0)
}
report["running"] = true
report["hidden"] = app.isHidden
report["active"] = app.isActive
report["accessibility"] = AXIsProcessTrusted()
// Windows Accessibility can reach: a closed (ordered-out) window is not one of them.
report["windows"] = (attribute(AXUIElementCreateApplication(pid), kAXWindowsAttribute) as? [AXUIElement])?.count ?? 0

switch mode {
case "hide":
    report["requested"] = ["hide": app.hide()]
case "restore":
    var requested: [String: Any] = ["unhide": app.unhide(), "activate": app.activate(options: [.activateAllWindows])]
    // Cooperative activation may refuse a background requester. With Accessibility already
    // granted (the native Quit cases need it), raise and unminimize this PID's own windows.
    if AXIsProcessTrusted() {
        let element = AXUIElementCreateApplication(pid)
        requested["frontmost"] =
            AXUIElementSetAttributeValue(element, kAXFrontmostAttribute as CFString, kCFBooleanTrue) == .success
        var unminimized = 0
        for window in attribute(element, kAXWindowsAttribute) as? [AXUIElement] ?? [] {
            if attribute(window, kAXMinimizedAttribute) as? Bool == true,
               AXUIElementSetAttributeValue(window, kAXMinimizedAttribute as CFString, kCFBooleanFalse) == .success {
                unminimized += 1
            }
        }
        requested["unminimized"] = unminimized
    }
    report["requested"] = requested
case "close":
    guard AXIsProcessTrusted() else { fail("The native runner needs macOS Accessibility access to close the window.") }
    guard let window = (attribute(AXUIElementCreateApplication(pid), kAXWindowsAttribute) as? [AXUIElement])?.first,
          let button = attribute(window, kAXCloseButtonAttribute), CFGetTypeID(button) == AXUIElementGetTypeID() else {
        fail("The acceptance host \(pid) has no window with a close button.")
    }
    report["requested"] = ["close": press(unsafeDowncast(button, to: AXUIElement.self))]
case "reopen":
    guard AXIsProcessTrusted() else { fail("The native runner needs macOS Accessibility access to click the Dock.") }
    guard let tile = dockTile(for: app) else { fail("The acceptance host \(pid) has no Dock tile.") }
    report["requested"] = ["dock": press(tile)]
default:
    break
}
print(String(data: try! JSONSerialization.data(withJSONObject: report, options: [.sortedKeys]), encoding: .utf8)!)
