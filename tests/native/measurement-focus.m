// macOS may deny activation by a background terminal. Launch this temporary
// app once before sampling and yield its foreground activation to the exact
// measurement executable. Never reclaim focus during the workload.
#import <AppKit/AppKit.h>

int main(int argc, char **argv) {
    @autoreleasepool {
        if (argc != 3) return 1;
        NSRunningApplication *host =
            [NSRunningApplication runningApplicationWithProcessIdentifier:atoi(argv[1])];
        if (![host.executableURL.path isEqualToString:@(argv[2])]) return 2;
        [NSApplication sharedApplication];
        [NSApp setActivationPolicy:NSApplicationActivationPolicyRegular];
        [NSApp finishLaunching];
        [NSApp activate];
        for (int i = 0; i < 15 && !NSApp.isActive; i++)
            [NSRunLoop.currentRunLoop runUntilDate:[NSDate dateWithTimeIntervalSinceNow:0.05]];
        [NSApp yieldActivationToApplication:host];
        [host activateFromApplication:NSRunningApplication.currentApplication
                              options:NSApplicationActivateAllWindows];
        [NSRunLoop.currentRunLoop runUntilDate:[NSDate dateWithTimeIntervalSinceNow:0.35]];
    }
    return 0;
}
