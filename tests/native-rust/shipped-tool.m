// One small program for the shipped-app comparison: conditions, process
// counters, window geometry, system input and an ordinary Quit. It never reads
// or writes an accessibility element and never asks for a permission.
// shipped-host.mjs generates shipped-counters.m from the existing sampler, so
// both measurements read the same counters.
#include "shipped-counters.m"
#import <Carbon/Carbon.h>

static int print(id value) {
    NSData *json = [NSJSONSerialization dataWithJSONObject:value options:0 error:nil];
    if (!json) return 1;
    fwrite(json.bytes, 1, json.length, stdout);
    fputc('\n', stdout);
    fflush(stdout);
    return 0;
}

static long long now(void) { return (long long)(NSDate.date.timeIntervalSince1970 * 1000); }

static NSDictionary *place(NSRect r) {
    return @{@"x": @(r.origin.x), @"y": @(r.origin.y), @"width": @(r.size.width), @"height": @(r.size.height)};
}

// Ordinary windows from front to back. Bounds and owners need no permission.
static NSArray *windows(void) {
    NSArray *all = CFBridgingRelease(CGWindowListCopyWindowInfo(
        kCGWindowListOptionOnScreenOnly | kCGWindowListExcludeDesktopElements, kCGNullWindowID));
    NSMutableArray *found = [NSMutableArray array];
    for (NSDictionary *window in all) {
        // A window that is still transparent has not been shown to anyone.
        if ([window[(id)kCGWindowLayer] intValue] || [window[(id)kCGWindowAlpha] doubleValue] <= 0) continue;
        [found addObject:window];
    }
    return found;
}

static NSDictionary *mainWindow(pid_t pid) {
    for (NSDictionary *window in windows()) {
        if ([window[(id)kCGWindowOwnerPID] intValue] != pid) continue;
        CGRect r = CGRectZero;
        if (!CGRectMakeWithDictionaryRepresentation((__bridge CFDictionaryRef)window[(id)kCGWindowBounds], &r)) continue;
        if (r.size.width < 700 || r.size.height < 500) continue;
        NSMutableDictionary *result = [place(NSRectFromCGRect(r)) mutableCopy];
        result[@"id"] = window[(id)kCGWindowNumber];
        return result;
    }
    return nil;
}

static BOOL inFront(pid_t pid) {
    if (NSWorkspace.sharedWorkspace.frontmostApplication.processIdentifier != pid) return NO;
    NSArray *all = CFBridgingRelease(CGWindowListCopyWindowInfo(
        kCGWindowListOptionOnScreenOnly | kCGWindowListExcludeDesktopElements, kCGNullWindowID));
    NSDictionary *firstNormal = nil;
    CGRect targetBounds = CGRectZero;
    for (NSDictionary *window in all) {
        if ([window[(id)kCGWindowAlpha] doubleValue] <= 0) continue;
        if ([window[(id)kCGWindowLayer] intValue] != 0) continue;
        firstNormal = window;
        break;
    }
    if (!firstNormal || [firstNormal[(id)kCGWindowOwnerPID] intValue] != pid) return NO;
    if (!CGRectMakeWithDictionaryRepresentation(
            (__bridge CFDictionaryRef)firstNormal[(id)kCGWindowBounds], &targetBounds)) return NO;
    for (NSDictionary *window in all) {
        if ([window[(id)kCGWindowAlpha] doubleValue] <= 0) continue;
        const int layer = [window[(id)kCGWindowLayer] intValue];
        if (layer <= 0) continue;
        // Skip standard Dock (20) and menu/status bar (24, 25) layers.
        if (layer == 20 || layer == 24 || layer == 25) continue;
        if ([window[(id)kCGWindowOwnerPID] intValue] == pid) continue;
        CGRect bounds = CGRectZero;
        if (!CGRectMakeWithDictionaryRepresentation(
                (__bridge CFDictionaryRef)window[(id)kCGWindowBounds], &bounds)) continue;
        if (CGRectIntersectsRect(bounds, targetBounds)) return NO;
    }
    return YES;
}

static int conditions(void) {
    NSScreen *screen = NSScreen.screens.firstObject;
    NSWorkspace *workspace = NSWorkspace.sharedWorkspace;
    CFTypeRef info = IOPSCopyPowerSourcesInfo();
    NSString *power = info ? (__bridge NSString *)IOPSGetProvidingPowerSourceType(info) : @"unknown";
    CGDisplayModeRef mode = CGDisplayCopyDisplayMode(CGMainDisplayID());
    NSString *style = [NSUserDefaults.standardUserDefaults stringForKey:@"AppleInterfaceStyle"];
    NSDictionary *result = @{
        @"mayPostEvents": CGPreflightPostEventAccess() ? @YES : @NO,
        @"mayCaptureScreen": CGPreflightScreenCaptureAccess() ? @YES : @NO,
        @"unlocked": consoleAvailable() ? @YES : @NO,
        @"power": power,
        @"lowPower": NSProcessInfo.processInfo.lowPowerModeEnabled ? @YES : @NO,
        @"thermal": @(NSProcessInfo.processInfo.thermalState),
        @"displays": @(NSScreen.screens.count),
        @"display": @(CGMainDisplayID()),
        @"scale": @(screen.backingScaleFactor),
        @"refreshHz": @(mode ? CGDisplayModeGetRefreshRate(mode) : 0),
        @"screen": place(screen.frame),
        @"visible": place(screen.visibleFrame),
        @"dark": [style isEqual:@"Dark"] ? @YES : @NO,
        @"reduceMotion": workspace.accessibilityDisplayShouldReduceMotion ? @YES : @NO,
        @"reduceTransparency": workspace.accessibilityDisplayShouldReduceTransparency ? @YES : @NO,
        @"voiceOver": workspace.voiceOverEnabled ? @YES : @NO
    };
    if (mode) CGDisplayModeRelease(mode);
    if (info) CFRelease(info);
    return print(result);
}

static void addThreads(NSMutableDictionary *rows) {
    for (NSNumber *key in rows.allKeys) {
        struct proc_taskinfo task = {0};
        if (proc_pidinfo(key.intValue, PROC_PIDTASKINFO, 0, &task, sizeof(task)) != sizeof(task)) continue;
        NSMutableDictionary *row = [rows[key] mutableCopy];
        row[@"threads"] = @(task.pti_threadnum);
        rows[key] = row;
    }
}

// A shipped app starts its agent through launchd, outside its own process tree.
// The launcher and the agent both run from this trial's private folder, and
// launchd gives each job its own resource coalition. Count that whole coalition.
static int sampleApp(pid_t pid, const char *executable, NSString *folder) {
    char path[PROC_PIDPATHINFO_MAXSIZE] = {0};
    if (pid < 2 || !proc_pidpath(pid, path, sizeof(path)) || strcmp(path, executable)) return 3;
    BOOL unlocked = consoleAvailable();
    NSMutableDictionary *rows = [NSMutableDictionary dictionary];
    const uint64_t owner = resourceCoalition(pid);
    pid_t pids[8192];
    const int count = proc_listallpids(pids, sizeof(pids));
    const BOOL complete = owner && count > 0 && count < 8192;
    struct proc_bsdinfo host = {0};
    proc_pidinfo(pid, PROC_PIDTBSDINFO, 0, &host, sizeof(host));
    const uint64_t born = host.pbi_start_tvsec * 1000000ULL + host.pbi_start_tvusec;
    NSMutableSet *agents = [NSMutableSet set];
    for (int i = 0; complete && i < count; i++) {
        char candidate[PROC_PIDPATHINFO_MAXSIZE] = {0};
        if (pids[i] <= 0 || pids[i] == pid || proc_pidpath(pids[i], candidate, sizeof(candidate)) <= 0) continue;
        if (![@(candidate) hasPrefix:folder]) continue;
        const uint64_t coalition = resourceCoalition(pids[i]);
        if (coalition && coalition != owner) [agents addObject:@(coalition)];
    }
    for (int i = 0; complete && i < count; i++) {
        if (pids[i] <= 0 || pids[i] == pid) continue;
        const uint64_t coalition = resourceCoalition(pids[i]);
        if (coalition && [agents containsObject:@(coalition)]) {
            collect(rows, pids[i], @"provider");
            continue;
        }
        char name[128] = {0};
        if (coalition != owner || !proc_name(pids[i], name, sizeof(name)) ||
            strncmp(name, "com.apple.WebKit.", 17)) continue;
        // A terminal can share its coalition with the app it starts. Its own
        // WebKit helpers are older than this app.
        struct proc_bsdinfo helper = {0};
        if (proc_pidinfo(pids[i], PROC_PIDTBSDINFO, 0, &helper, sizeof(helper)) != sizeof(helper) ||
            helper.pbi_start_tvsec * 1000000ULL + helper.pbi_start_tvusec < born) continue;
        collect(rows, pids[i], @(name));
    }
    collect(rows, pid, @"host");
    addThreads(rows);
    NSDictionary *gpu = gpuTime();
    if (gpu) for (NSNumber *key in rows.allKeys) {
        NSMutableDictionary *row = [rows[key] mutableCopy];
        row[@"gpuNs"] = gpu[key] ?: @0;
        rows[key] = row;
    }
    NSMutableDictionary *device = [NSMutableDictionary dictionary];
    device[@"busyMs"] = machineBusyMs();
    device[@"lowPower"] = NSProcessInfo.processInfo.lowPowerModeEnabled ? @YES : @NO;
    device[@"systemWatts"] = systemPowerWatts();
    device[@"gpuPercent"] = properties("IOAccelerator")[@"PerformanceStatistics"][@"Device Utilization %"];
    const pid_t windowServer = [gpu[@"windowServer"] intValue];
    if (windowServer > 0) {
        device[@"windowServerCpuMs"] = windowServerCpuMs(windowServer);
        device[@"windowServerGpuNs"] = gpu[@(windowServer)];
    }
    CFTypeRef info = IOPSCopyPowerSourcesInfo();
    NSString *power = info ? (__bridge NSString *)IOPSGetProvidingPowerSourceType(info) : @"unknown";
    NSRunningApplication *shown = [NSRunningApplication runningApplicationWithProcessIdentifier:pid];
    NSDictionary *result = @{
        @"at": @(now()),
        @"hidden": shown.hidden ? @YES : @NO,
        @"active": NSWorkspace.sharedWorkspace.frontmostApplication.processIdentifier == pid ? @YES : @NO,
        @"unlocked": unlocked && consoleAvailable() ? @YES : @NO,
        @"power": power,
        @"thermal": @(NSProcessInfo.processInfo.thermalState),
        @"coalition": @(owner),
        @"complete": @(complete),
        @"device": device,
        @"rows": rows.allValues
    };
    const int status = print(result);
    if (info) CFRelease(info);
    return status;
}

// Started before the app, so its own start does not count as launch time.
static int awaitWindow(void) {
    (void)windows();
    printf("ready\n");
    fflush(stdout);
    int pid = 0;
    if (scanf("%d", &pid) != 1 || pid < 2) return 2;
    for (int i = 0; i < 6000; i++) {
        @autoreleasepool {
            NSDictionary *window = mainWindow(pid);
            if (window) return print(@{@"at": @(now()), @"window": window});
            if (kill(pid, 0)) return 3;
        }
        usleep(5000);
    }
    return 4;
}

// Characters are looked up in the active keyboard layout, and an unknown one
// stops the script before anything is sent.
static BOOL keyFor(NSString *text, CGKeyCode *code, BOOL *shift) {
    NSDictionary *named = @{@"return": @(kVK_Return), @"escape": @(kVK_Escape), @"delete": @(kVK_Delete),
                            @"down": @(kVK_DownArrow), @"up": @(kVK_UpArrow)};
    *shift = NO;
    if (named[text]) {
        *code = [named[text] unsignedShortValue];
        return YES;
    }
    TISInputSourceRef source = TISCopyCurrentKeyboardLayoutInputSource();
    CFDataRef data = source ? TISGetInputSourceProperty(source, kTISPropertyUnicodeKeyLayoutData) : NULL;
    BOOL found = NO;
    for (int state = 0; data && !found && state < 2; state++) {
        for (CGKeyCode key = 0; key < 51 && !found; key++) {
            UInt32 dead = 0;
            UniChar out[4] = {0};
            UniCharCount length = 0;
            if (UCKeyTranslate((const UCKeyboardLayout *)CFDataGetBytePtr(data), key, kUCKeyActionDown,
                               state ? (shiftKey >> 8) : 0, LMGetKbdType(), kUCKeyTranslateNoDeadKeysMask,
                               &dead, 4, &length, out) || length != 1) continue;
            if (![[NSString stringWithCharacters:out length:1] isEqualToString:text]) continue;
            *code = key;
            *shift = state;
            found = YES;
        }
    }
    if (source) CFRelease(source);
    return found;
}

static CGPoint pointer(void) {
    CGEventRef event = CGEventCreate(NULL);
    CGPoint at = event ? CGEventGetLocation(event) : CGPointZero;
    if (event) CFRelease(event);
    return at;
}

// Ordinary system input at fixed times. Before each event, confirm the
// measured app is frontmost, holds the top layer-0 window and has no
// overlapping higher-layer window from another process outside Dock/menu bar
// layers. Stop input otherwise.
static int play(pid_t pid, const char *executable) {
    char path[PROC_PIDPATHINFO_MAXSIZE] = {0};
    if (pid < 2 || !proc_pidpath(pid, path, sizeof(path)) || strcmp(path, executable)) return 3;
    if (!CGPreflightPostEventAccess()) return 5;
    NSArray *events = [NSJSONSerialization JSONObjectWithData:
        [NSFileHandle.fileHandleWithStandardInput readDataToEndOfFile] options:0 error:nil];
    if (![events isKindOfClass:NSArray.class]) return 2;
    NSMutableArray *codes = [NSMutableArray array];
    for (NSDictionary *event in events) {
        CGKeyCode code = 0;
        BOOL shift = NO;
        if (event[@"key"] && !keyFor(event[@"key"], &code, &shift))
            return print(@{@"sent": @0, @"stopped": @"a key is missing from this keyboard layout"}) || 6;
        [codes addObject:@[@(code), @(shift)]];
    }
    NSDictionary *window = mainWindow(pid);
    if (!window) return print(@{@"sent": @0, @"stopped": @"no window"}) || 6;
    const double left = [window[@"x"] doubleValue], top = [window[@"y"] doubleValue];
    CGEventSourceRef source = CGEventSourceCreate(kCGEventSourceStateHIDSystemState);
    const uint64_t start = clock_gettime_nsec_np(CLOCK_UPTIME_RAW);
    const long long startedAt = now();
    double late = 0;
    int sent = 0;
    NSString *stopped = nil;
    CGPoint placed = {0};
    BOOL moved = NO;
    for (NSUInteger i = 0; i < events.count && !stopped; i++) @autoreleasepool {
        NSDictionary *event = events[i];
        const double due = [event[@"at"] doubleValue];
        double wait = due - (clock_gettime_nsec_np(CLOCK_UPTIME_RAW) - start) / 1e6;
        if (wait > 0) usleep((useconds_t)(wait * 1000));
        late = MAX(late, (clock_gettime_nsec_np(CLOCK_UPTIME_RAW) - start) / 1e6 - due);
        if (!consoleAvailable()) stopped = @"screen locked";
        else if (!inFront(pid)) stopped = @"another window came to the front";
        CGPoint at = pointer();
        if (!stopped && moved && hypot(at.x - placed.x, at.y - placed.y) > 2) stopped = @"the pointer was moved by hand";
        if (stopped) break;
        if (event[@"key"]) {
            const CGKeyCode code = [codes[i][0] unsignedShortValue];
            CGEventFlags flags = [codes[i][1] boolValue] ? kCGEventFlagMaskShift : 0;
            if ([event[@"command"] boolValue]) flags |= kCGEventFlagMaskCommand;
            for (int down = 1; down >= 0; down--) {
                CGEventRef key = CGEventCreateKeyboardEvent(source, code, down);
                CGEventSetFlags(key, flags);
                CGEventPost(kCGHIDEventTap, key);
                CFRelease(key);
                if (down) usleep(8000);
            }
        } else if (event[@"wheel"]) {
            // Positive wheel values move towards earlier messages.
            CGEventRef wheel = CGEventCreateScrollWheelEvent(
                source, kCGScrollEventUnitPixel, 1, [event[@"wheel"] intValue]);
            CGEventPost(kCGHIDEventTap, wheel);
            CFRelease(wheel);
        } else {
            placed = CGPointMake(left + [event[@"x"] doubleValue], top + [event[@"y"] doubleValue]);
            moved = YES;
            CGEventRef move = CGEventCreateMouseEvent(source, kCGEventMouseMoved, placed, kCGMouseButtonLeft);
            CGEventPost(kCGHIDEventTap, move);
            CFRelease(move);
        }
        sent++;
    }
    if (source) CFRelease(source);
    NSMutableDictionary *result = [@{@"sent": @(sent), @"expected": @(events.count), @"latestMs": @(late),
                                    @"startedAt": @(startedAt), @"endedAt": @(now())} mutableCopy];
    result[@"stopped"] = stopped;
    return print(result);
}

int main(int argc, char **argv) {
    @autoreleasepool {
        if (argc < 2) return 2;
        const char *mode = argv[1];
        if (!strcmp(mode, "conditions")) return conditions();
        if (!strcmp(mode, "await-window")) return awaitWindow();
        if (argc < 4) return 2;
        const pid_t pid = atoi(argv[2]);
        if (!strcmp(mode, "sample") && argc == 5) return sampleApp(pid, argv[3], @(argv[4]));
        if (!strcmp(mode, "play")) return play(pid, argv[3]);
        if (!strcmp(mode, "window")) return print(mainWindow(pid) ?: @{});
        if (!strcmp(mode, "quit") && argc == 5) {
            // The ordinary Quit request, bound to this exact process.
            NSRunningApplication *app = pinnedHost(pid, argv[3], argv[4]);
            return app && [app terminate] ? 0 : 4;
        }
        return 2;
    }
}
