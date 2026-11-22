// Test-only counters from the pinned processes and the machine. Unavailable
// device counters are omitted. Device readings also include unrelated apps.
#import <Foundation/Foundation.h>
#import <IOKit/IOKitLib.h>
#import <libproc.h>
#import <sys/resource.h>

static NSDictionary *properties(const char *serviceName) {
    io_service_t service = IOServiceGetMatchingService(kIOMainPortDefault, IOServiceMatching(serviceName));
    if (!service) return nil;
    CFMutableDictionaryRef values = NULL;
    IORegistryEntryCreateCFProperties(service, &values, kCFAllocatorDefault, 0);
    IOObjectRelease(service);
    return CFBridgingRelease(values);
}

int main(int argc, const char **argv) {
    @autoreleasepool {
        if (argc != 3) return 2;
        NSMutableDictionary *result = [NSMutableDictionary dictionary];
        NSArray *roles = @[@"host", @"webContent"];
        for (int i = 0; i < 2; i++) {
            struct rusage_info_v6 usage = {0};
            pid_t pid = atoi(argv[i + 1]);
            if (pid > 0 && proc_pid_rusage(pid, RUSAGE_INFO_V6, (rusage_info_t *)&usage) == 0) {
                NSMutableDictionary *process = [@{@"footprintBytes": @(usage.ri_phys_footprint)} mutableCopy];
                // A zero counter throughout the run provides no energy measurement.
                if (usage.ri_energy_nj) process[@"energyNj"] = @(usage.ri_energy_nj);
                result[roles[i]] = process;
            }
        }
        result[@"thermalState"] = @(NSProcessInfo.processInfo.thermalState);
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
