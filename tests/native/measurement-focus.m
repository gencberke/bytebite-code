// macOS may deny activation by a background terminal. Launch this temporary
// app outside the sampling interval and yield its foreground activation to the exact
// measurement executable. Never reclaim focus during the workload.
#import <AppKit/AppKit.h>
#import <libproc.h>

static BOOL matchesLaunch(NSRunningApplication *host, const char *birth) {
    if (!host || host.terminated) return NO;
    if (!birth) return YES;
    char *end = NULL;
    unsigned long long start = strtoull(birth, &end, 10);
    struct proc_bsdinfo info = {0};
    NSDictionary *session = CFBridgingRelease(CGSessionCopyCurrentDictionary());
    return session && [session[(__bridge NSString *)kCGSessionOnConsoleKey] boolValue] &&
        ![session[@"CGSSessionScreenIsLocked"] boolValue] && !CGDisplayIsAsleep(CGMainDisplayID()) &&
        start && end && !*end &&
        proc_pidinfo(host.processIdentifier, PROC_PIDTBSDINFO, 0, &info, sizeof(info)) == sizeof(info) &&
        info.pbi_start_tvsec * 1000000ULL + info.pbi_start_tvusec == start;
}

int main(int argc, char **argv) {
    @autoreleasepool {
        if (argc != 3 && argc != 4) return 1;
        const char *birth = argc == 4 ? argv[3] : NULL;
        NSRunningApplication *host =
            [NSRunningApplication runningApplicationWithProcessIdentifier:atoi(argv[1])];
        if (![host.executableURL.path isEqualToString:@(argv[2])] || !matchesLaunch(host, birth))
            return 2;
        [NSApplication sharedApplication];
        [NSApp setActivationPolicy:NSApplicationActivationPolicyRegular];
        [NSApp finishLaunching];
        [NSApp activate];
        for (int i = 0; i < 15 && !NSApp.isActive; i++)
            [NSRunLoop.currentRunLoop runUntilDate:[NSDate dateWithTimeIntervalSinceNow:0.05]];
        if (!matchesLaunch(host, birth)) return 3;
        [NSApp yieldActivationToApplication:host];
        [host activateFromApplication:NSRunningApplication.currentApplication
                              options:NSApplicationActivateAllWindows];
        [NSRunLoop.currentRunLoop runUntilDate:[NSDate dateWithTimeIntervalSinceNow:0.35]];
    }
    return 0;
}
