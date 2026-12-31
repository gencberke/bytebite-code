// Test-only counters from the pinned processes and the machine. Unavailable
// device counters are omitted. Device readings also include unrelated apps.
#import <CoreGraphics/CoreGraphics.h>
#import <Foundation/Foundation.h>
#import <IOKit/IOKitLib.h>
#import <libproc.h>
#import <mach/mach_time.h>
#import <math.h>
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

// Read-only AppleSMC key request layout. PSTR reports whole-system power in
// watts, including unrelated activity, and is available while on AC power.
typedef struct {
    uint32_t key;
    uint8_t versionAndLimits[24];
    uint32_t valueSize;
    uint32_t valueType;
    uint8_t attributes;
    uint8_t padding[3];
    uint8_t result;
    uint8_t status;
    uint8_t command;
    uint8_t reserved[5];
    uint8_t value[32];
} SmcRequest;

_Static_assert(sizeof(SmcRequest) == 80, "AppleSMC request layout");

static BOOL readSmcKey(io_connect_t connection, SmcRequest request, SmcRequest *response) {
    const uint32_t keyMethod = 2;
    size_t size = sizeof(*response);
    kern_return_t status = IOConnectCallStructMethod(
        connection, keyMethod, &request, sizeof(request), response, &size);
    return status == KERN_SUCCESS && size == sizeof(*response) && response->result == 0;
}

static NSNumber *systemPowerWatts(void) {
    io_service_t service = IOServiceGetMatchingService(
        kIOMainPortDefault, IOServiceMatching("AppleSMCKeysEndpoint"));
    if (!service) return nil;
    io_connect_t connection = IO_OBJECT_NULL;
    kern_return_t status = IOServiceOpen(service, mach_task_self(), 0, &connection);
    IOObjectRelease(service);
    if (status != KERN_SUCCESS) return nil;

    const uint8_t readKeyInfo = 9, readKeyValue = 5;
    SmcRequest request = { .key = 'PSTR', .command = readKeyInfo };
    SmcRequest response = {0};
    float watts = 0;
    if (readSmcKey(connection, request, &response) &&
        response.valueType == 'flt ' && response.valueSize == sizeof(watts)) {
        request.valueSize = response.valueSize;
        request.valueType = response.valueType;
        request.attributes = response.attributes;
        request.command = readKeyValue;
        if (readSmcKey(connection, request, &response))
            memcpy(&watts, response.value, sizeof(watts));
    }
    IOServiceClose(connection);
    return isfinite(watts) && watts > 0 ? @(watts) : nil;
}

static NSDictionary *samplePid(pid_t pid) {
    struct rusage_info_v6 usage = {0};
    if (pid <= 0 || proc_pid_rusage(pid, RUSAGE_INFO_V6, (rusage_info_t *)&usage) != 0) return nil;
    NSMutableDictionary *process = [@{
        @"pid": @(pid),
        @"rssBytes": @(usage.ri_resident_size),
        @"footprintBytes": @(usage.ri_phys_footprint),
        @"cpuMs": @(ticksToMs(usage.ri_user_time + usage.ri_system_time)),
        @"idleWakeups": @(usage.ri_pkg_idle_wkups),
        @"interruptWakeups": @(usage.ri_interrupt_wkups),
        // CPU time depends on clock speed and core type. These depend on the work.
        @"instructions": @(usage.ri_instructions),
        @"cycles": @(usage.ri_cycles),
        @"diskReadBytes": @(usage.ri_diskio_bytesread),
        @"diskWriteBytes": @(usage.ri_diskio_byteswritten),
        @"logicalWriteBytes": @(usage.ri_logical_writes)
    } mutableCopy];
    // A zero counter throughout the run provides no energy measurement.
    if (usage.ri_energy_nj) process[@"energyNj"] = @(usage.ri_energy_nj);
    return process;
}

static pid_t findChildContaining(pid_t parent, const char *needle) {
    if (parent <= 0) return 0;
    pid_t children[128];
    // proc_listchildpids returns the number of elements, unlike proc_listpids.
    int count = proc_listchildpids(parent, children, sizeof(children));
    for (int i = 0; i < count && i < (int)(sizeof(children) / sizeof(children[0])); i++) {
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

// WebKit helpers are launched by launchd. Restrict the sidebar sample to
// the measured host's resource coalition and reject ambiguous ownership.
// PROC_PIDCOALITIONINFO (20) is unavailable in some SDK headers. An
// unsupported response size leaves coverage missing rather than guessing.
static uint64_t resourceCoalition(pid_t pid) {
    uint64_t ids[5] = {0};
    return proc_pidinfo(pid, 20, 0, ids, sizeof(ids)) == sizeof(ids) ? ids[0] : 0;
}

static void sidebarProcesses(NSMutableDictionary *result, pid_t host, pid_t web) {
    uint64_t owner = resourceCoalition(host);
    if (!owner || owner != resourceCoalition(web)) return;
    pid_t pids[8192];
    int count = proc_listallpids(pids, sizeof(pids));
    if (count <= 0 || count >= 8192) return;
    for (int i = 0; i < count; i++) {
        char name[128] = {0};
        if (pids[i] <= 0 || !proc_name(pids[i], name, sizeof(name))) continue;
        NSString *role = nil;
        if (!strcmp(name, "com.apple.WebKit.GPU")) role = @"webkitGpu";
        if (!strcmp(name, "com.apple.WebKit.Networking")) role = @"network";
        if (!role || resourceCoalition(pids[i]) != owner) continue;
        if (result[role]) {
            result[@"ambiguous"] = @YES;
            return;
        }
        result[role] = samplePid(pids[i]);
    }
}

int main(int argc, const char **argv) {
    @autoreleasepool {
        if (argc != 3 && argc != 4) return 2;
        pid_t hostPid = atoi(argv[1]);
        pid_t webContentPid = atoi(argv[2]);
        NSMutableDictionary *result = [NSMutableDictionary dictionary];

        NSDictionary *host = samplePid(hostPid);
        if (host) result[@"host"] = host;
        NSDictionary *webContent = samplePid(webContentPid);
        if (webContent) result[@"webContent"] = webContent;

        if (argc == 4) {
            sidebarProcesses(result, hostPid, webContentPid);
        } else {
            // Discover WebKit's GPU child under the measured host process when running.
            pid_t gpuPid = findChildContaining(hostPid, "GPU");
            NSDictionary *webkitGpu = samplePid(gpuPid);
            if (webkitGpu) result[@"webkitGpu"] = webkitGpu;
        }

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
        NSNumber *systemWatts = systemPowerWatts();
        if (systemWatts) result[@"deviceSystemWatts"] = systemWatts;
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
