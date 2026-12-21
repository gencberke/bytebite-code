import AppKit
import ApplicationServices
import Foundation

func fail(_ message: String) -> Never {
    FileHandle.standardError.write(Data((message + "\n").utf8))
    exit(1)
}

func attribute(_ element: AXUIElement, _ name: String) -> CFTypeRef? {
    var value: CFTypeRef?
    return AXUIElementCopyAttributeValue(element, name as CFString, &value) == .success ? value : nil
}

func children(_ element: AXUIElement) -> [AXUIElement] {
    attribute(element, kAXChildrenAttribute) as? [AXUIElement] ?? []
}

func quitItem(in element: AXUIElement) -> AXUIElement? {
    if attribute(element, kAXTitleAttribute) as? String == "Quit ByteBite Code" {
        return element
    }
    for child in children(element) {
        if let item = quitItem(in: child) { return item }
    }
    return nil
}

guard CommandLine.arguments.count == 3, let pid = pid_t(CommandLine.arguments[1]), pid > 1 else {
    fail("Expected the acceptance host PID and a Quit input mode.")
}

switch CommandLine.arguments[2] {
case "shortcut", "close-shortcut":
    // Command-Q, or Command-W, which the page may take before the window menu does.
    let key: CGKeyCode = CommandLine.arguments[2] == "shortcut" ? 12 : 13
    guard CGPreflightPostEventAccess() else {
        fail("The native runner needs macOS permission to send keyboard events.")
    }
    for down in [true, false] {
        guard let event = CGEvent(keyboardEventSource: nil, virtualKey: key, keyDown: down) else {
            fail("Could not create a native key event.")
        }
        event.flags = .maskCommand
        event.postToPid(pid)
    }
case "app-menu":
    guard AXIsProcessTrusted() else {
        fail("The native runner needs macOS Accessibility access to press Quit ByteBite Code.")
    }
    let app = AXUIElementCreateApplication(pid)
    guard let bar = attribute(app, kAXMenuBarAttribute), CFGetTypeID(bar) == AXUIElementGetTypeID(),
          let item = quitItem(in: unsafeDowncast(bar, to: AXUIElement.self)) else {
        fail("Quit ByteBite Code was absent from the acceptance host's native menu.")
    }
    // The host may disconnect from Accessibility before returning the action response.
    let pressed = AXUIElementPerformAction(item, kAXPressAction as CFString)
    guard pressed == .success || pressed == .cannotComplete else {
        fail("Could not press Quit ByteBite Code in the native menu (AX error \(pressed.rawValue)).")
    }
case "terminate":
    // The quit Apple event the Dock's Quit sends, through AppKit's terminate path.
    guard let app = NSRunningApplication(processIdentifier: pid), app.terminate() else {
        fail("Could not ask the acceptance host to quit.")
    }
default:
    fail("Unknown native Quit input mode.")
}
