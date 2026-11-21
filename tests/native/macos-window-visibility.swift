import AppKit
import ApplicationServices
import CoreGraphics
import Foundation

// Shows, hides or reports one acceptance host by its exact PID; never by application name.
// Prints one JSON object. Its state fields are read before this process acts.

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
    fail("Expected the acceptance host PID and a mode: state, hide or restore.")
}
let mode = CommandLine.arguments[2]
guard ["state", "hide", "restore"].contains(mode) else { fail("Unknown window visibility mode \(mode).") }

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
default:
    break
}
print(String(data: try! JSONSerialization.data(withJSONObject: report, options: [.sortedKeys]), encoding: .utf8)!)
