// Extend the existing macOS counter executable in scratch. It reads counters
// synchronously for one sample, with no server, screenshots or system changes.
import { execFile } from 'node:child_process'
import { writeFile } from 'node:fs/promises'
import { join } from 'node:path'
import { fileURLToPath } from 'node:url'
import { setTimeout as sleep } from 'node:timers/promises'
import { promisify } from 'node:util'
import { buildFocusApp, holdMeasurementFocus, yieldMeasurementFocus } from '../native/measurement-window-phases.mjs'

const run = promisify(execFile)
const source = String.raw`
#define main originalMeasurementMain
#include "measurement-macos.m"
#undef main
#import <AppKit/AppKit.h>
#import <IOKit/ps/IOPowerSources.h>
#import <mach/mach_host.h>
#import <mach/processor_info.h>
#import <stdio.h>
#import <unistd.h>

// GPU time by process from the registry entries of Metal clients, readable
// without privileges. The keys are private, so an unknown layout leaves the
// value out. One process can own several clients, each with several queues.
static NSDictionary *gpuTime(void) {
    NSMutableDictionary *times = [NSMutableDictionary dictionary];
    io_iterator_t services = IO_OBJECT_NULL;
    if (IOServiceGetMatchingServices(kIOMainPortDefault, IOServiceMatching("IOAccelerator"), &services)) return nil;
    BOOL known = NO;
    for (io_service_t gpu; (gpu = IOIteratorNext(services)); IOObjectRelease(gpu)) {
        io_iterator_t clients = IO_OBJECT_NULL;
        if (IORegistryEntryGetChildIterator(gpu, kIOServicePlane, &clients)) continue;
        for (io_registry_entry_t client; (client = IOIteratorNext(clients)); IOObjectRelease(client)) {
            id creator = CFBridgingRelease(
                IORegistryEntryCreateCFProperty(client, CFSTR("IOUserClientCreator"), kCFAllocatorDefault, 0));
            id usage = CFBridgingRelease(
                IORegistryEntryCreateCFProperty(client, CFSTR("AppUsage"), kCFAllocatorDefault, 0));
            int pid = 0;
            if (![creator isKindOfClass:NSString.class] || sscanf([creator UTF8String], "pid %d", &pid) != 1 ||
                ![usage isKindOfClass:NSArray.class]) continue;
            unsigned long long total = [times[@(pid)] unsignedLongLongValue];
            for (id queue in usage) {
                id spent = [queue isKindOfClass:NSDictionary.class] ? queue[@"accumulatedGPUTime"] : nil;
                if (![spent isKindOfClass:NSNumber.class]) continue;
                total += [spent unsignedLongLongValue];
                known = YES;
            }
            times[@(pid)] = @(total);
            // Names of another user's processes are not readable, except here.
            if ([creator hasSuffix:@", WindowServer"]) times[@"windowServer"] = @(pid);
        }
        IOObjectRelease(clients);
    }
    IOObjectRelease(services);
    return known ? times : nil;
}

// Busy time of every core since boot, for the load outside the measured app.
static NSNumber *machineBusyMs(void) {
    natural_t cores = 0;
    processor_info_array_t info = NULL;
    mach_msg_type_number_t size = 0;
    if (host_processor_info(mach_host_self(), PROCESSOR_CPU_LOAD_INFO, &cores, &info, &size)) return nil;
    unsigned long long ticks = 0;
    for (natural_t i = 0; i < cores; i++) {
        unsigned int *load = (unsigned int *)info + i * CPU_STATE_MAX;
        ticks += (unsigned long long)load[CPU_STATE_USER] + load[CPU_STATE_SYSTEM] + load[CPU_STATE_NICE];
    }
    vm_deallocate(mach_task_self(), (vm_address_t)info, size * sizeof(integer_t));
    return @(ticks * 1000 / (unsigned long long)sysconf(_SC_CLK_TCK));
}

// WindowServer runs as another user, so its counters are not readable here.
// ps is privileged and reports its CPU time in hundredths of a second.
static NSNumber *windowServerCpuMs(pid_t pid) {
    char command[64];
    snprintf(command, sizeof(command), "/bin/ps -o time= -p %d", pid);
    FILE *ps = popen(command, "r");
    if (!ps) return nil;
    long minutes = 0;
    double seconds = 0;
    const int read = fscanf(ps, "%ld:%lf", &minutes, &seconds);
    pclose(ps);
    return read == 2 ? @(llround(minutes * 60000 + seconds * 1000)) : nil;
}

static void collect(NSMutableDictionary *rows, pid_t pid, NSString *role) {
    if (rows[@(pid)]) return;
    NSMutableDictionary *row = [samplePid(pid) mutableCopy];
    struct proc_bsdinfo info = {0};
    if (!row || proc_pidinfo(pid, PROC_PIDTBSDINFO, 0, &info, sizeof(info)) != sizeof(info)) {
        rows[@(pid)] = @{@"pid": @(pid), @"missing": @YES, @"role": role};
        return;
    }
    row[@"startUs"] = @(info.pbi_start_tvsec * 1000000ULL + info.pbi_start_tvusec);
    row[@"role"] = role;
    rows[@(pid)] = row;
    pid_t children[256];
    // libproc's dedicated child query already returns a count of PIDs.
    const int capacity = (int)(sizeof(children) / sizeof(children[0]));
    int count = proc_listchildpids(pid, children, sizeof(children));
    if (count < 0 || count >= capacity) row[@"incomplete"] = @YES;
    for (int i = 0; i < count && i < capacity; i++) {
        pid_t child = children[i];
        if (child <= 0) continue;
        char path[PROC_PIDPATHINFO_MAXSIZE] = {0};
        proc_pidpath(child, path, sizeof(path));
        NSString *name = [NSString stringWithUTF8String:path].lastPathComponent;
        BOOL provider = [role isEqual:@"provider"] || [name isEqual:@"bytebite-code-scripted-codex"] ||
                        [name isEqual:@"bytebite-code-launcher"];
        NSString *childRole = provider ? @"provider" : @"helper";
        const BOOL known = rows[@(child)] != nil;
        collect(rows, child, childRole);
        // Name the helper even when it exits before its counters are read.
        if (!known && [childRole isEqual:@"helper"]) {
            NSMutableDictionary *named = [rows[@(child)] mutableCopy];
            named[@"name"] = name ?: @"";
            named[@"parent"] = @(pid);
            rows[@(child)] = named;
        }
    }
}

// Optional actions are only for the runner's own freshly staged acceptance host.
// Bind the AppKit handle before validating its executable and process birth.
static NSRunningApplication *pinnedHost(pid_t pid, const char *path, const char *birth) {
    NSRunningApplication *app = [NSRunningApplication runningApplicationWithProcessIdentifier:pid];
    if (!app || app.terminated || ![app.executableURL.path isEqualToString:@(path)]) return nil;
    struct proc_bsdinfo info = {0};
    char *end = NULL;
    unsigned long long start = strtoull(birth, &end, 10);
    if (!start || !end || *end ||
        proc_pidinfo(pid, PROC_PIDTBSDINFO, 0, &info, sizeof(info)) != sizeof(info) ||
        info.pbi_start_tvsec * 1000000ULL + info.pbi_start_tvusec != start) return nil;
    return app;
}

static BOOL consoleAvailable(void) {
    NSDictionary *session = CFBridgingRelease(CGSessionCopyCurrentDictionary());
    return session && [session[(__bridge NSString *)kCGSessionOnConsoleKey] boolValue] &&
        ![session[@"CGSSessionScreenIsLocked"] boolValue] && !CGDisplayIsAsleep(CGMainDisplayID());
}

int main(int argc, char **argv) {
    @autoreleasepool {
        if (argc != 3 && argc != 5) return 2;
        pid_t pid = atoi(argv[1]);
        char path[PROC_PIDPATHINFO_MAXSIZE] = {0};
        if (pid < 2 || !proc_pidpath(pid, path, sizeof(path)) || strcmp(path, argv[2])) return 3;
        NSRunningApplication *target = nil;
        BOOL unlocked = consoleAvailable();
        if (argc == 5) {
            target = pinnedHost(pid, path, argv[3]);
            if (!target) return 4;
            if (!strcmp(argv[4], "hide")) {
                if (!unlocked || !target.active || target.hidden) return 5;
                [target hide];
            } else if (!strcmp(argv[4], "restore")) {
                if (target.hidden) [target unhide];
                if (unlocked && !target.active) [target activateWithOptions:NSApplicationActivateAllWindows];
            } else if (strcmp(argv[4], "sample") && strcmp(argv[4], "observe")) return 6;
        }
        NSMutableDictionary *rows = [NSMutableDictionary dictionary];
        uint64_t owner = resourceCoalition(pid);
        pid_t pids[8192];
        int count = proc_listallpids(pids, sizeof(pids));
        BOOL complete = owner && count > 0 && count < 8192;
        // The runtime also starts the benchmark peer via launchd (ppid 1).
        // Bind it to the unique disposable staging directory. The result
        // validator separately requires the peer's recorded PID while streaming.
        NSString *staging = [NSString stringWithUTF8String:path].stringByDeletingLastPathComponent;
        NSString *scripted = [staging stringByAppendingPathComponent:@"bytebite-code-scripted-codex"];
        // WebKit XPC services belong to this host's resource coalition.
        if (complete) for (int i = 0; i < count; i++) {
            char name[128] = {0};
            if (pids[i] <= 0 || !proc_name(pids[i], name, sizeof(name))) continue;
            if (!strncmp(name, "bytebite-code-", 14)) {
                char candidate[PROC_PIDPATHINFO_MAXSIZE] = {0};
                if (proc_pidpath(pids[i], candidate, sizeof(candidate)) &&
                    !strcmp(candidate, scripted.fileSystemRepresentation)) {
                    collect(rows, pids[i], @"provider");
                }
                continue;
            }
            if (strncmp(name, "com.apple.WebKit.", 17) || resourceCoalition(pids[i]) != owner) continue;
            collect(rows, pids[i], [NSString stringWithUTF8String:name]);
        }
        collect(rows, pid, @"host");
        CFTypeRef info = IOPSCopyPowerSourcesInfo();
        NSString *power = info ? (__bridge NSString *)IOPSGetProvidingPowerSourceType(info) : nil;
        unlocked = unlocked && consoleAvailable();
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
        const double hidIdle = CGEventSourceSecondsSinceLastEventType(
            kCGEventSourceStateHIDSystemState, kCGAnyInputEventType);
        if (hidIdle >= 0 && hidIdle < 1e9) device[@"hidIdleSeconds"] = @(hidIdle);
        const pid_t windowServer = [gpu[@"windowServer"] intValue];
        if (windowServer > 0) {
            device[@"windowServerCpuMs"] = windowServerCpuMs(windowServer);
            device[@"windowServerGpuNs"] = gpu[@(windowServer)];
        }
        NSRunningApplication *shown = [NSRunningApplication runningApplicationWithProcessIdentifier:pid];
        NSDictionary *result = @{
            @"hidden": shown.hidden ? @YES : @NO,
            @"device": device,
            @"at": @((long long)(NSDate.date.timeIntervalSince1970 * 1000)),
            @"active": (NSWorkspace.sharedWorkspace.frontmostApplication.processIdentifier == pid) ? @YES : @NO,
            @"unlocked": unlocked ? @YES : @NO,
            @"power": power ?: @"unknown",
            @"thermal": @(NSProcessInfo.processInfo.thermalState),
            @"coalition": @(owner), @"complete": @(complete), @"rows": rows.allValues
        };
        if (target) {
            if (target.terminated) return 7;
            target = pinnedHost(pid, path, argv[3]);
            if (!target) return 7;
            NSMutableDictionary *state = [result mutableCopy];
            state[@"hidden"] = target.hidden ? @YES : @NO;
            result = state;
        }
        NSData *json = [NSJSONSerialization dataWithJSONObject:result options:0 error:nil];
        if (info) CFRelease(info);
        if (!json) return 1;
        fwrite(json.bytes, 1, json.length, stdout);
    }
    return 0;
}
`

export async function compileCounters(root) {
  const input = join(root, 'counters.m')
  const binary = join(root, 'counters')
  await writeFile(input, source, { flag: 'wx' })
  await run(
    '/usr/bin/xcrun',
    [
      'clang',
      '-fobjc-arc',
      '-I',
      fileURLToPath(new URL('../native/', import.meta.url)),
      '-framework',
      'CoreGraphics',
      '-framework',
      'AppKit',
      '-framework',
      'IOKit',
      '-framework',
      'Foundation',
      input,
      '-o',
      binary
    ],
    { timeout: 60000 }
  )
  const counter = async (pid, host) => JSON.parse((await run(binary, [String(pid), host], { timeout: 4000 })).stdout)
  counter.visibility = async (pid, host, startUs, mode) => {
    const reading = JSON.parse(
      (
        await run(binary, [String(pid), host, String(startUs), mode], {
          timeout: 1500,
          killSignal: 'SIGKILL'
        })
      ).stdout
    )
    if (mode === 'restore' && reading.unlocked && !reading.active) {
      await yieldMeasurementFocus(root, pid, host, startUs)
    }
    return reading
  }
  // Compile ahead of a route, never beside a sampled phase.
  counter.prepareHold = () => buildFocusApp(root)
  counter.hold = (pid, host, startUs, ms) => holdMeasurementFocus(root, pid, host, startUs, ms)
  return counter
}

/** A sample and the attempts it replaced, oldest first. */
export const attempts = (sample) => [...(sample.retriedAfterExit ? attempts(sample.retriedAfterExit) : []), sample]

// Every process the app started, including those that ended before their
// counters could be read. Each start is work of the app.
export function helperLaunches(samples) {
  const seen = new Map()
  for (const sample of samples.flatMap(attempts)) {
    for (const row of sample.rows.filter((r) => r.role === 'helper')) {
      const id = row.pid + '/' + (row.startUs ?? 'ended')
      if (!row.startUs && [...seen.values()].some((h) => h.pid === row.pid)) continue
      if (!seen.has(id)) seen.set(id, { pid: row.pid, name: row.name, parent: row.parent, at: sample.at })
    }
  }
  return [...seen.values()]
}

const endedHelper = (sample) =>
  sample.complete &&
  sample.rows.some((r) => r.role === 'helper' && r.missing) &&
  sample.rows.every((r) => !r.incomplete && (!r.missing || r.role === 'helper'))

export function monitor(record, counter, pid, host) {
  let pending
  let timer
  const tick = () => {
    if (pending) return
    pending = counter(pid, host)
      .then(async (sample) => {
        // A short-lived launchctl may exit between enumeration and rusage.
        // Retain the failed attempts and resample the whole snapshot twice.
        // Never compose totals from different instants or relax coverage.
        for (let retry = 0; retry < 2 && endedHelper(sample); retry++) {
          if (retry) await sleep(40)
          const next = await counter(pid, host)
          if (
            sample.rows.some(
              (r) =>
                r.role.startsWith('com.apple.WebKit.') &&
                !next.rows.some((x) => x.pid === r.pid && x.startUs === r.startUs)
            )
          ) {
            record.samples.push(sample)
            return
          }
          next.retriedAfterExit = sample
          sample = next
        }
        record.samples.push(sample)
      })
      .catch((error) => record.sampleErrors.push({ at: Date.now(), message: error.message }))
      .finally(() => {
        pending = undefined
      })
  }
  tick()
  timer = setInterval(tick, 500)
  return async () => {
    clearInterval(timer)
    await pending
  }
}
