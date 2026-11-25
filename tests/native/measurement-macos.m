// Test-only counters from the pinned processes and the machine. Unavailable
// device counters are omitted. Device readings also include unrelated apps.
#import <CoreGraphics/CoreGraphics.h>
#import <Foundation/Foundation.h>
#import <IOKit/IOKitLib.h>
#import <libproc.h>
#import <mach/mach_time.h>
#import <string.h>
#import <sys/resource.h>

static double ticksToMs(uint64_t ticks) {
    static mach_timebase_info_data_t tb = {0, 0};
    if (tb.denom == 0) mach_timebase_info(&tb);
    return ((double)ticks * (double)tb.numer / (double)tb.denom) / 1e6;
}

static NSDictionary *properties(const char *serviceName) {
    io_service_t service = IOServiceGetMatchingService(kIOMainPortDefault, IOServiceMatching(serviceName));
    if (!service) return nil;
    CFMutableDictionaryRef values = NULL;
    IORegistryEntryCreateCFProperties(service, &values, kCFAllocatorDefault, 0);
    IOObjectRelease(service);
    return CFBridgingRelease(values);
}

static NSDictionary *samplePid(pid_t pid) {
    struct rusage_info_v6 usage = {0};
    if (pid <= 0 || proc_pid_rusage(pid, RUSAGE_INFO_V6, (rusage_info_t *)&usage) != 0) return nil;
    NSMutableDictionary *process = [@{
        @"pid": @(pid),
        @"footprintBytes": @(usage.ri_phys_footprint),
        @"cpuMs": @(ticksToMs(usage.ri_user_time + usage.ri_system_time)),
        @"idleWakeups": @(usage.ri_pkg_idle_wkups)
    } mutableCopy];
    // A zero counter throughout the run provides no energy measurement.
    if (usage.ri_energy_nj) process[@"energyNj"] = @(usage.ri_energy_nj);
    return process;
}

static pid_t findChildContaining(pid_t parent, const char *needle) {
    if (parent <= 0) return 0;
    pid_t children[128];
    int bytes = proc_listchildpids(parent, children, sizeof(children));
    int count = bytes > 0 ? bytes / (int)sizeof(pid_t) : 0;
    for (int i = 0; i < count; i++) {
        char name[128] = {0};
        proc_name(children[i], name, sizeof(name));
        if (strstr(name, needle) != NULL) return children[i];
    }
    return 0;
}

static pid_t findProcessNamed(const char *exactName) {
    int count = proc_listallpids(NULL, 0);
    if (count <= 0) return 0;
    size_t capacity = (size_t)count + 64;
    pid_t *pids = calloc(capacity, sizeof(pid_t));
    if (!pids) return 0;
    int actual = proc_listallpids(pids, (int)(capacity * sizeof(pid_t)));
    pid_t found = 0;
    for (int i = 0; i < actual; i++) {
        if (pids[i] <= 0) continue;
        char name[128] = {0};
        proc_name(pids[i], name, sizeof(name));
        if (strcmp(name, exactName) == 0) {
            found = pids[i];
            break;
        }
    }
    free(pids);
    return found;
}

int main(int argc, const char **argv) {
    @autoreleasepool {
        if (argc != 3) return 2;
        pid_t hostPid = atoi(argv[1]);
        pid_t webContentPid = atoi(argv[2]);
        NSMutableDictionary *result = [NSMutableDictionary dictionary];

        NSDictionary *host = samplePid(hostPid);
        if (host) result[@"host"] = host;
        NSDictionary *webContent = samplePid(webContentPid);
        if (webContent) result[@"webContent"] = webContent;

        // Discover WebKit's GPU child under the measured host process when running.
        pid_t gpuPid = findChildContaining(hostPid, "GPU");
        NSDictionary *webkitGpu = samplePid(gpuPid);
        if (webkitGpu) result[@"webkitGpu"] = webkitGpu;

        // Sample WindowServer when the OS permits rusage access for its PID.
        pid_t wsPid = findProcessNamed("WindowServer");
        NSDictionary *windowServer = samplePid(wsPid);
        if (windowServer) result[@"windowServer"] = windowServer;

        result[@"thermalState"] = @(NSProcessInfo.processInfo.thermalState);
        double hidIdle = CGEventSourceSecondsSinceLastEventType(
            kCGEventSourceStateHIDSystemState, kCGAnyInputEventType);
        if (hidIdle >= 0 && hidIdle < 1e9) result[@"hidIdleSeconds"] = @(hidIdle);

        NSNumber *gpu = properties("IOAccelerator")[@"PerformanceStatistics"][@"Device Utilization %"];
        if (gpu) result[@"deviceGpuPercent"] = gpu;
        NSDictionary *battery = properties("AppleSmartBattery");
        NSNumber *voltage = battery[@"Voltage"], *current = battery[@"InstantAmperage"];
        if (voltage && current && [battery[@"ExternalConnected"] isEqual:@NO])
            result[@"deviceBatteryWatts"] = @(-current.longLongValue * voltage.doubleValue / 1e6);

        NSData *json = [NSJSONSerialization dataWithJSONObject:result options:0 error:nil];
        if (!json) return 1;
        fwrite(json.bytes, 1, json.length, stdout);
    }
    return 0;
}
