/* Minimal macOS bridge for headless macclean-core (Blood FFI).
 *
 * Provides:
 * 1. Disk free/total space via statvfs.
 * 2. APFS copy-on-write clone-aware directory sizing via stat st_blocks + inode dedup.
 * 3. Native notifications via UNUserNotificationCenter (with osascript fallback in Blood).
 * 4. Enclosing `.app` bundle path lookup and `libapp_updater.dylib` invocation.
 */
#import <AppKit/AppKit.h>
#import <Foundation/Foundation.h>
#import <UserNotifications/UserNotifications.h>
#include <dirent.h>
#include <dispatch/dispatch.h>
#include <dlfcn.h>
#include <errno.h>
#include <fcntl.h>
#include <fnmatch.h>
#include <math.h>
#include <stdbool.h>
#include <stdint.h>
#include <stdlib.h>
#include <string.h>
#include <sys/attr.h>
#include <sys/file.h>
#include <sys/stat.h>
#include <unistd.h>
#include <sys/statvfs.h>

static NSString *mc_str_from_slice(const uint8_t *ptr, uint64_t len) {
    if (ptr == NULL || len == 0) return @"";
    NSString *s = [[NSString alloc] initWithBytes:ptr length:(NSUInteger)len encoding:NSUTF8StringEncoding];
    return s ?: @"";
}

static int64_t mc_write_string(NSString *s, uint8_t *out_ptr, uint64_t out_cap) {
    if (s == nil || out_ptr == NULL || out_cap == 0) return 0;
    NSData *utf8 = [s dataUsingEncoding:NSUTF8StringEncoding];
    if (utf8 == nil || utf8.length == 0) return 0;
    uint64_t n = (uint64_t)utf8.length;
    if (n > out_cap) n = out_cap;
    memcpy(out_ptr, utf8.bytes, (size_t)n);
    return (int64_t)n;
}

int32_t mc_mac_disk_space(
    const uint8_t *path_ptr, uint64_t path_len,
    uint8_t *out_ptr, uint64_t out_cap
) {
    @autoreleasepool {
        NSString *path = mc_str_from_slice(path_ptr, path_len);
        if (path.length == 0) return -1;
        struct statvfs st;
        if (statvfs(path.fileSystemRepresentation, &st) != 0) {
            return -1;
        }
        uint64_t bsize = (uint64_t)(st.f_frsize != 0 ? st.f_frsize : st.f_bsize);
        uint64_t avail = (uint64_t)st.f_bavail * bsize;
        uint64_t total = (uint64_t)st.f_blocks * bsize;
        NSString *json = [NSString stringWithFormat:@"{\"availableBytes\":%llu,\"totalBytes\":%llu}",
                          (unsigned long long)avail, (unsigned long long)total];
        int64_t written = mc_write_string(json, out_ptr, out_cap);
        return written > 0 ? (int32_t)written : -1;
    }
}

/* Open-addressed hash set of (dev, ino) pairs for hardlink deduplication. */
typedef struct {
    uint64_t dev;
    uint64_t ino;
    uint32_t remaining;
    uint8_t used;
} McInodeSlot;

typedef struct {
    McInodeSlot *slots;
    size_t cap;
    size_t len;
} McInodeSet;

static uint64_t mc_hash_inode(uint64_t dev, uint64_t ino) {
    uint64_t h = dev * 0x9E3779B97F4A7C15ULL ^ (ino * 0xBF58476D1CE4E5B9ULL);
    h ^= h >> 30;
    h *= 0x94D049BB133111EBULL;
    h ^= h >> 31;
    return h;
}

static void mc_inode_set_grow(McInodeSet *s) {
    size_t new_cap = s->cap == 0 ? 1024 : s->cap * 2;
    McInodeSlot *ns = (McInodeSlot *)calloc(new_cap, sizeof(McInodeSlot));
    if (!ns) return;
    size_t mask = new_cap - 1;
    for (size_t i = 0; i < s->cap; i++) {
        if (!s->slots[i].used) continue;
        size_t idx = (size_t)(mc_hash_inode(s->slots[i].dev, s->slots[i].ino) & mask);
        while (ns[idx].used) idx = (idx + 1) & mask;
        ns[idx] = s->slots[i];
    }
    free(s->slots);
    s->slots = ns;
    s->cap = new_cap;
}

/* Only the last link frees space. Count it if every link is inside the selection. */
static bool mc_last_link(McInodeSet *s, const struct stat *st) {
    if (st->st_nlink <= 1) return true;
    uint64_t dev = st->st_dev, ino = st->st_ino;
    if (s->len * 10 >= s->cap * 7) {
        mc_inode_set_grow(s);
        if (s->len * 10 >= s->cap * 7) return false;
    }
    size_t mask = s->cap - 1;
    size_t idx = (size_t)(mc_hash_inode(dev, ino) & mask);
    while (s->slots[idx].used) {
        if (s->slots[idx].dev == dev && s->slots[idx].ino == ino) {
            return --s->slots[idx].remaining == 0;
        }
        idx = (idx + 1) & mask;
    }
    s->slots[idx].dev = dev;
    s->slots[idx].ino = ino;
    s->slots[idx].used = 1;
    s->slots[idx].remaining = st->st_nlink - 1;
    s->len++;
    return false;
}

/* st_blocks includes extents shared by APFS clones. */
static uint64_t mc_private_bytes(int parent, const char *name, uint64_t allocated) {
    struct attrlist attrs = {
        .bitmapcount = ATTR_BIT_MAP_COUNT,
        .commonattr = ATTR_CMN_RETURNED_ATTRS,
        .forkattr = ATTR_CMNEXT_PRIVATESIZE
    };
    struct {
        uint32_t length;
        attribute_set_t returned;
        uint64_t bytes;
    } result = {0};
    if (getattrlistat(parent, name, &attrs, &result, sizeof(result),
                      FSOPT_ATTR_CMN_EXTENDED | FSOPT_NOFOLLOW) == 0 &&
        (result.returned.forkattr & ATTR_CMNEXT_PRIVATESIZE) && result.bytes <= allocated) {
        return result.bytes;
    }
    return allocated;
}

static void mc_walk_size(
    const char *dir_path,
    McInodeSet *seen,
    uint64_t *unique_bytes,
    uint64_t *shared_clone_bytes,
    int64_t *newest_mtime_secs
) {
    DIR *d = opendir(dir_path);
    if (!d) return;
    struct dirent *ent;
    size_t base_len = strlen(dir_path);
    while ((ent = readdir(d)) != NULL) {
        const char *name = ent->d_name;
        if (name[0] == '.' && (name[1] == '\0' || (name[1] == '.' && name[2] == '\0'))) {
            continue;
        }
        size_t name_len = strlen(name);
        size_t full_len = base_len + 1 + name_len + 1;
        char *child = (char *)malloc(full_len);
        if (!child) continue;
        memcpy(child, dir_path, base_len);
        child[base_len] = '/';
        memcpy(child + base_len + 1, name, name_len + 1);

        struct stat st;
        if (fstatat(dirfd(d), name, &st, AT_SYMLINK_NOFOLLOW) == 0) {
            int64_t mt = (int64_t)st.st_mtimespec.tv_sec;
            if (mt > *newest_mtime_secs) {
                *newest_mtime_secs = mt;
            }
            if (S_ISDIR(st.st_mode)) {
                mc_walk_size(child, seen, unique_bytes, shared_clone_bytes, newest_mtime_secs);
            } else if (S_ISREG(st.st_mode) && mc_last_link(seen, &st)) {
                uint64_t allocated = (uint64_t)st.st_blocks * 512ULL;
                uint64_t bytes = mc_private_bytes(dirfd(d), name, allocated);
                *unique_bytes += bytes;
                *shared_clone_bytes += allocated - bytes;
            }
        }
        free(child);
    }
    closedir(d);
}

int32_t mc_mac_dir_size(
    const uint8_t *path_ptr, uint64_t path_len,
    uint8_t *out_ptr, uint64_t out_cap
) {
    @autoreleasepool {
        NSString *path = mc_str_from_slice(path_ptr, path_len);
        if (path.length == 0) return -1;
        const char *cpath = path.fileSystemRepresentation;
        struct stat root_st;
        if (lstat(cpath, &root_st) != 0) return -1;

        uint64_t unique_bytes = 0;
        uint64_t shared_clone_bytes = 0;
        int64_t newest_mtime = (int64_t)root_st.st_mtimespec.tv_sec;
        McInodeSet seen = { NULL, 0, 0 };

        if (S_ISDIR(root_st.st_mode)) {
            mc_walk_size(cpath, &seen, &unique_bytes, &shared_clone_bytes, &newest_mtime);
        } else if (S_ISREG(root_st.st_mode) && root_st.st_nlink == 1) {
            uint64_t allocated = (uint64_t)root_st.st_blocks * 512ULL;
            unique_bytes = mc_private_bytes(AT_FDCWD, cpath, allocated);
            shared_clone_bytes = allocated - unique_bytes;
        }
        free(seen.slots);

        NSString *json = [NSString stringWithFormat:
            @"{\"sizeBytes\":%llu,\"sharedCloneBytes\":%llu,\"newestMtimeSecs\":%lld}",
            (unsigned long long)unique_bytes,
            (unsigned long long)shared_clone_bytes,
            (long long)newest_mtime];
        int64_t written = mc_write_string(json, out_ptr, out_cap);
        return written > 0 ? (int32_t)written : -1;
    }
}

/* Store roots are independent. Bound concurrency and omit links into the live store. */
uint64_t mc_mac_nix_size(const uint8_t *paths_ptr, uint64_t paths_len) {
    @autoreleasepool {
        NSArray<NSString *> *paths = [mc_str_from_slice(paths_ptr, paths_len) componentsSeparatedByString:@"\n"];
        enum { workers = 4 };
        __block struct { uint64_t total[workers]; } sums = {0};
        dispatch_apply(workers, dispatch_get_global_queue(QOS_CLASS_UTILITY, 0), ^(size_t worker) {
            for (size_t i = worker; i < paths.count; i += workers) {
                @autoreleasepool {
                    const char *path = paths[i].fileSystemRepresentation;
                    struct stat st;
                    if (lstat(path, &st) != 0) continue;
                    if (S_ISDIR(st.st_mode)) {
                        McInodeSet seen = {0};
                        uint64_t shared = 0;
                        int64_t newest = 0;
                        mc_walk_size(path, &seen, &sums.total[worker], &shared, &newest);
                        free(seen.slots);
                    } else if (S_ISREG(st.st_mode) && st.st_nlink == 1) {
                        sums.total[worker] += mc_private_bytes(AT_FDCWD, path, (uint64_t)st.st_blocks * 512ULL);
                    }
                }
            }
        });
        uint64_t total = 0;
        for (size_t i = 0; i < workers; ++i) total += sums.total[i];
        return total;
    }
}

int32_t mc_mac_notify(
    const uint8_t *title_ptr, uint64_t title_len,
    const uint8_t *body_ptr, uint64_t body_len
) {
    @autoreleasepool {
        NSString *bid = NSBundle.mainBundle.bundleIdentifier;
        if (bid == nil || bid.length == 0) return -1;
        NSString *title = mc_str_from_slice(title_ptr, title_len);
        NSString *body = mc_str_from_slice(body_ptr, body_len);
        if (title.length == 0) title = @"MacClean";

        dispatch_semaphore_t sem = dispatch_semaphore_create(0);
        @try {
            UNUserNotificationCenter *center = [UNUserNotificationCenter currentNotificationCenter];
            UNMutableNotificationContent *content = [[UNMutableNotificationContent alloc] init];
            content.title = title;
            content.body = body;
            content.sound = [UNNotificationSound defaultSound];
            NSString *reqId = [NSString stringWithFormat:@"com.osbyrne.MacClean.%@", [NSUUID UUID].UUIDString];
            UNNotificationRequest *req = [UNNotificationRequest requestWithIdentifier:reqId content:content trigger:nil];
            [center addNotificationRequest:req withCompletionHandler:^(__unused NSError *error) {
                dispatch_semaphore_signal(sem);
            }];
            dispatch_semaphore_wait(sem, dispatch_time(DISPATCH_TIME_NOW, (int64_t)(2 * NSEC_PER_SEC)));
        } @catch (__unused NSException *ex) {
            return -1;
        }
        return 0;
    }
}

int64_t mc_mac_bundle_path(uint8_t *out_ptr, uint64_t out_cap) {
    @autoreleasepool {
        NSString *path = NSBundle.mainBundle.bundlePath;
        if (path == nil || ![path hasSuffix:@".app"]) return 0;
        return mc_write_string(path, out_ptr, out_cap);
    }
}

static int64_t mc_write_json_error(const char *msg, uint8_t *out_ptr, uint64_t out_cap) {
    NSString *nsMsg = [NSString stringWithUTF8String:(msg != NULL ? msg : "Updater error")];
    NSDictionary *dict = @{ @"error": nsMsg ?: @"Updater error" };
    NSData *data = [NSJSONSerialization dataWithJSONObject:dict options:0 error:nil];
    if (data == nil || data.length == 0) return -1;
    uint64_t n = (uint64_t)data.length;
    if (n > out_cap) n = out_cap;
    memcpy(out_ptr, data.bytes, (size_t)n);
    return (int64_t)n;
}

typedef intptr_t (*app_updater_v1_fn)(
    const uint8_t *in_ptr, size_t in_len,
    uint8_t *out_ptr, size_t out_cap
);

int64_t mc_mac_updater_call(
    const uint8_t *req_ptr, uint64_t req_len,
    uint8_t *out_ptr, uint64_t out_cap
) {
    @autoreleasepool {
        if (req_ptr == NULL || req_len == 0 || out_ptr == NULL || out_cap == 0) {
            return mc_write_json_error("Invalid updater request.", out_ptr, out_cap);
        }
        NSURL *fwURL = NSBundle.mainBundle.privateFrameworksURL;
        if (fwURL == nil) {
            return mc_write_json_error("This build cannot load the app updater.", out_ptr, out_cap);
        }
        NSString *dylibPath = [fwURL URLByAppendingPathComponent:@"libapp_updater.dylib"].path;
        if (dylibPath == nil || dylibPath.length == 0) {
            return mc_write_json_error("This build cannot load the app updater.", out_ptr, out_cap);
        }
        void *lib = dlopen(dylibPath.fileSystemRepresentation, RTLD_NOW | RTLD_LOCAL);
        if (lib == NULL) {
            return mc_write_json_error("This build cannot load the app updater.", out_ptr, out_cap);
        }
        app_updater_v1_fn invoke = (app_updater_v1_fn)dlsym(lib, "app_updater_v1");
        if (invoke == NULL) {
            dlclose(lib);
            return mc_write_json_error("Incompatible app updater version.", out_ptr, out_cap);
        }
        intptr_t written = invoke(req_ptr, (size_t)req_len, out_ptr, (size_t)out_cap);
        dlclose(lib);
        if (written <= 0 || (uint64_t)written > out_cap) {
            return mc_write_json_error("Invalid updater reply.", out_ptr, out_cap);
        }
        return (int64_t)written;
    }
}


/* =========================================================================
 * Mac Cleanup native macOS bridge extensions
 * ========================================================================= */

static int64_t mc_write_data(NSData *data, uint8_t *out_ptr, uint64_t out_cap) {
    if (data == nil || out_ptr == NULL || out_cap == 0) return -1;
    uint64_t n = (uint64_t)data.length;
    if (n == 0) return 0;
    if (n > out_cap) return -2;
    memcpy(out_ptr, data.bytes, (size_t)n);
    return (int64_t)n;
}

int64_t mc_mac_running_apps(uint8_t *out_ptr, uint64_t out_cap) {
    @autoreleasepool {
        NSArray<NSRunningApplication *> *apps = NSWorkspace.sharedWorkspace.runningApplications;
        NSMutableArray<NSDictionary *> *arr = [NSMutableArray arrayWithCapacity:apps.count];
        for (NSRunningApplication *app in apps) {
            NSString *bid = app.bundleIdentifier ?: @"";
            NSString *name = app.localizedName ?: @"";
            NSString *bundlePath = app.bundleURL.path ?: @"";
            BOOL isRegular = (app.activationPolicy == NSApplicationActivationPolicyRegular);
            [arr addObject:@{
                @"bundleId": bid,
                @"name": name,
                @"bundlePath": bundlePath,
                @"pid": @((int32_t)app.processIdentifier),
                @"isRegular": @(isRegular),
            }];
        }
        NSData *data = [NSJSONSerialization dataWithJSONObject:arr options:0 error:nil];
        return mc_write_data(data, out_ptr, out_cap);
    }
}

int32_t mc_mac_app_installed(const uint8_t *id_ptr, uint64_t id_len) {
    @autoreleasepool {
        NSString *bid = mc_str_from_slice(id_ptr, id_len);
        if (bid.length == 0) return 0;
        NSURL *url = [[NSWorkspace sharedWorkspace] URLForApplicationWithBundleIdentifier:bid];
        return url != nil ? 1 : 0;
    }
}

int32_t mc_mac_quit_app(int32_t pid, int32_t force) {
    @autoreleasepool {
        NSRunningApplication *target = nil;
        for (NSRunningApplication *app in NSWorkspace.sharedWorkspace.runningApplications) {
            if ((int32_t)app.processIdentifier == pid) {
                target = app;
                break;
            }
        }
        if (target == nil) return 0;
        if (target.isTerminated) return 1;
        if (force != 0) {
            [target forceTerminate];
        } else {
            [target terminate];
        }
        for (int i = 0; i < 80; i++) {
            if (target.isTerminated) return 1;
            usleep(125000);
        }
        return target.isTerminated ? 1 : 0;
    }
}

int32_t mc_mac_reopen_app(const uint8_t *path_ptr, uint64_t path_len) {
    @autoreleasepool {
        NSString *path = mc_str_from_slice(path_ptr, path_len);
        if (path.length == 0) return 0;
        NSURL *url = [NSURL fileURLWithPath:path];
        NSWorkspaceOpenConfiguration *config = [NSWorkspaceOpenConfiguration configuration];
        config.activates = NO;
        [[NSWorkspace sharedWorkspace] openApplicationAtURL:url
                                              configuration:config
                                          completionHandler:^(__unused NSRunningApplication *app, __unused NSError *error) {}];
        return 1;
    }
}

int32_t mc_mac_stat_meta(
    const uint8_t *path_ptr, uint64_t path_len,
    uint8_t *out_ptr, uint64_t out_cap
) {
    @autoreleasepool {
        NSString *path = mc_str_from_slice(path_ptr, path_len);
        if (path.length == 0) return -1;
        const char *cpath = path.fileSystemRepresentation;
        struct stat st;
        if (lstat(cpath, &st) != 0) return -1;

        NSString *typeStr = @"other";
        bool isSymlink = false;
        if (S_ISDIR(st.st_mode)) {
            typeStr = @"dir";
        } else if (S_ISREG(st.st_mode)) {
            typeStr = @"file";
        } else if (S_ISLNK(st.st_mode)) {
            typeStr = @"symlink";
            isSymlink = true;
        }

        NSURL *url = [NSURL fileURLWithPath:path];
        NSString *resolved = url.URLByResolvingSymlinksInPath.path ?: @"";

        NSNumber *ubiqVal = nil;
        [url getResourceValue:&ubiqVal forKey:NSURLIsUbiquitousItemKey error:nil];
        BOOL isUbiquitous = [ubiqVal boolValue];

        NSNumber *pkgVal = nil;
        [url getResourceValue:&pkgVal forKey:NSURLIsPackageKey error:nil];
        BOOL isPackage = [pkgVal boolValue];

        BOOL isExecutable = [[NSFileManager defaultManager] isExecutableFileAtPath:path];

        int64_t mtime = (int64_t)st.st_mtimespec.tv_sec;
        int64_t ctime = st.st_birthtimespec.tv_sec != 0
            ? (int64_t)st.st_birthtimespec.tv_sec
            : mtime;
        int64_t atime = (int64_t)st.st_atimespec.tv_sec;
        uint64_t allocated = (uint64_t)st.st_blocks * 512ULL;

        NSDictionary *dict = @{
            @"type": typeStr,
            @"inode": @((unsigned long long)st.st_ino),
            @"device": @((int32_t)st.st_dev),
            @"mtime": @((long long)mtime),
            @"ctime": @((long long)ctime),
            @"atime": @((long long)atime),
            @"uid": @((unsigned int)st.st_uid),
            @"nlink": @((unsigned long long)st.st_nlink),
            @"size": @((unsigned long long)st.st_size),
            @"allocated": @((unsigned long long)allocated),
            @"isSymlink": @(isSymlink),
            @"isUbiquitous": @(isUbiquitous),
            @"isPackage": @(isPackage),
            @"isExecutable": @(isExecutable),
            @"realpath": resolved,
        };
        NSData *data = [NSJSONSerialization dataWithJSONObject:dict options:0 error:nil];
        int64_t written = mc_write_data(data, out_ptr, out_cap);
        return written > 0 ? (int32_t)written : -1;
    }
}

static uint64_t mc_fnv1a_bytes(uint64_t h, const void *ptr, size_t len) {
    const uint8_t *p = (const uint8_t *)ptr;
    for (size_t i = 0; i < len; i++) {
        h ^= (uint64_t)p[i];
        h *= 1099511628211ULL;
    }
    return h;
}

static uint64_t mc_fnv1a_u64(uint64_t h, uint64_t v) {
    return mc_fnv1a_bytes(h, &v, sizeof(v));
}

static bool mc_patterns_cover(NSArray<NSString *> *patterns, NSString *path) {
    if (patterns.count == 0) return false;
    for (NSString *rule in patterns) {
        const char *crule = rule.fileSystemRepresentation;
        NSString *part = path;
        while (part.length > 1) {
            if (fnmatch(crule, part.fileSystemRepresentation, FNM_PATHNAME) == 0) {
                return true;
            }
            NSString *next = [part stringByDeletingLastPathComponent];
            if ([next isEqualToString:part] || next.length == 0) break;
            part = next;
        }
    }
    return false;
}

int32_t mc_mac_measure_dir(
    const uint8_t *path_ptr, uint64_t path_len,
    const uint8_t *excl_ptr, uint64_t excl_len,
    uint8_t *out_ptr, uint64_t out_cap
) {
    @autoreleasepool {
        static NSSet<NSString *> *protectedNames = nil;
        static NSSet<NSString *> *protectedExts = nil;
        static dispatch_once_t onceToken;
        dispatch_once(&onceToken, ^{
            protectedNames = [NSSet setWithArray:@[
                @".noclean", @".git", @"cookies", @"cookies-journal", @"login data",
                @"history", @"bookmarks", @"local storage", @"indexeddb", @"sessions",
                @"session storage", @"org.sparkle-project.sparkle", @"keychains",
                @"passwords", @"logins.json", @"key4.db", @"cookies.sqlite",
                @"places.sqlite", @"extensions", @"local extension settings",
                @"sync extension settings", @"web data", @"wallets", @"credentials",
                @"auth.json", @"conversations", @"projects", @"backups", @"models"
            ]];
            protectedExts = [NSSet setWithArray:@[
                @"keychain-db", @"kdbx", @"pem", @"p12", @"app"
            ]];
        });

        NSString *path = mc_str_from_slice(path_ptr, path_len);
        if (path.length == 0) return -2;
        NSURL *dirURL = [NSURL fileURLWithPath:path isDirectory:YES];

        id rootVol = nil;
        NSError *volErr = nil;
        if (![dirURL getResourceValue:&rootVol forKey:NSURLVolumeIdentifierKey error:&volErr] || rootVol == nil) {
            return -2;
        }

        NSMutableArray<NSString *> *patterns = [NSMutableArray array];
        if (excl_ptr != NULL && excl_len > 0) {
            NSString *exclStr = mc_str_from_slice(excl_ptr, excl_len);
            for (NSString *line in [exclStr componentsSeparatedByString:@"\n"]) {
                if (line.length > 0 && ([line containsString:@"*"] || [line containsString:@"?"])) {
                    [patterns addObject:line];
                }
            }
        }

        NSArray<NSURLResourceKey> *keys = @[
            NSURLFileAllocatedSizeKey,
            NSURLFileResourceTypeKey,
            NSURLIsMountTriggerKey,
            NSURLContentModificationDateKey,
            NSURLFileResourceIdentifierKey,
            NSURLVolumeIdentifierKey,
            NSURLLinkCountKey,
        ];

        __block NSError *failure = nil;
        NSDirectoryEnumerator<NSURL *> *files = [[NSFileManager defaultManager]
            enumeratorAtURL:dirURL
            includingPropertiesForKeys:keys
            options:0
            errorHandler:^BOOL(__unused NSURL *url, NSError *error) {
                failure = error;
                return NO;
            }];
        if (files == nil) return -2;

        uint64_t totalBytes = 0;
        uint64_t fingerprint = 0;
        NSMutableSet *hardLinks = [NSMutableSet set];

        for (NSURL *file in files) {
            @autoreleasepool {
                NSError *itemErr = nil;
                NSDictionary<NSURLResourceKey, id> *info = [file resourceValuesForKeys:keys error:&itemErr];
                if (info == nil || itemErr != nil) {
                    return -2;
                }
                if ([info[NSURLIsMountTriggerKey] boolValue]) return 0;
                id vol = info[NSURLVolumeIdentifierKey];
                if (vol == nil || ![vol isEqual:rootVol]) return 0;

                NSString *lastComp = file.lastPathComponent.lowercaseString ?: @"";
                if ([protectedNames containsObject:lastComp]) return 0;

                NSString *ext = file.pathExtension.lowercaseString ?: @"";
                if ([protectedExts containsObject:ext]) return 0;

                NSString *filePath = file.path ?: @"";
                if (mc_patterns_cover(patterns, filePath)) return 0;

                NSURLFileResourceType resType = info[NSURLFileResourceTypeKey];
                if ([resType isEqualToString:NSURLFileResourceTypeDirectory] ||
                    [resType isEqualToString:NSURLFileResourceTypeSymbolicLink]) {
                    // Directories and symlinks contribute 0 bytes.
                } else if ([resType isEqualToString:NSURLFileResourceTypeRegular]) {
                    NSInteger linkCount = [info[NSURLLinkCountKey] integerValue];
                    uint64_t allocSize = [info[NSURLFileAllocatedSizeKey] unsignedLongLongValue];
                    id fileId = info[NSURLFileResourceIdentifierKey];
                    if (linkCount > 1 && fileId != nil) {
                        if (![hardLinks containsObject:fileId]) {
                            [hardLinks addObject:fileId];
                            totalBytes += allocSize;
                        }
                    } else {
                        totalBytes += allocSize;
                    }
                } else {
                    return 0;
                }

                struct stat st;
                uint64_t h = 14695981039346656037ULL;
                const char *cfile = filePath.UTF8String;
                if (cfile != NULL) {
                    h = mc_fnv1a_bytes(h, cfile, strlen(cfile));
                }
                if (lstat(file.fileSystemRepresentation, &st) == 0) {
                    h = mc_fnv1a_u64(h, (uint64_t)st.st_mtimespec.tv_sec);
                    h = mc_fnv1a_u64(h, (uint64_t)st.st_mtimespec.tv_nsec);
                    h = mc_fnv1a_u64(h, (uint64_t)st.st_dev);
                    h = mc_fnv1a_u64(h, (uint64_t)st.st_ino);
                    h = mc_fnv1a_u64(h, (uint64_t)st.st_size);
                } else {
                    NSDate *modDate = info[NSURLContentModificationDateKey];
                    double ts = modDate ? modDate.timeIntervalSince1970 : 0.0;
                    uint64_t tsBits = 0;
                    memcpy(&tsBits, &ts, sizeof(tsBits));
                    h = mc_fnv1a_u64(h, tsBits);
                }
                h ^= h >> 30;
                h *= 0xbf58476d1ce4e5b9ULL;
                h ^= h >> 27;
                h *= 0x94d049bb133111ebULL;
                h ^= h >> 31;
                fingerprint ^= h;
            }
        }

        if (failure != nil) return -2;

        NSString *json = [NSString stringWithFormat:@"{\"bytes\":%llu,\"fingerprint\":%llu}",
                          (unsigned long long)totalBytes,
                          (unsigned long long)fingerprint];
        int64_t written = mc_write_string(json, out_ptr, out_cap);
        return written > 0 ? (int32_t)written : -1;
    }
}

static id mc_plist_to_json_obj(id obj, int depth) {
    if (obj == nil || depth >= 30) return [NSNull null];
    if ([obj isKindOfClass:[NSDictionary class]]) {
        NSDictionary *dict = (NSDictionary *)obj;
        NSMutableDictionary *out = [NSMutableDictionary dictionaryWithCapacity:dict.count];
        for (id key in dict) {
            NSString *k = [key isKindOfClass:[NSString class]] ? (NSString *)key : [key description];
            if (k != nil) {
                out[k] = mc_plist_to_json_obj(dict[key], depth + 1);
            }
        }
        return out;
    }
    if ([obj isKindOfClass:[NSArray class]]) {
        NSArray *arr = (NSArray *)obj;
        NSMutableArray *out = [NSMutableArray arrayWithCapacity:arr.count];
        for (id item in arr) {
            [out addObject:mc_plist_to_json_obj(item, depth + 1)];
        }
        return out;
    }
    if ([obj isKindOfClass:[NSString class]]) {
        return obj;
    }
    if ([obj isKindOfClass:[NSNumber class]]) {
        double d = [(NSNumber *)obj doubleValue];
        if (!isfinite(d)) return @0;
        return obj;
    }
    if ([obj isKindOfClass:[NSDate class]]) {
        return @([(NSDate *)obj timeIntervalSince1970]);
    }
    if ([obj isKindOfClass:[NSData class]]) {
        NSData *data = (NSData *)obj;
        id inner = [NSPropertyListSerialization propertyListWithData:data
                                                             options:NSPropertyListImmutable
                                                              format:NULL
                                                               error:nil];
        if (inner != nil) {
            return mc_plist_to_json_obj(inner, depth + 1);
        }
        NSString *utf8 = [[NSString alloc] initWithData:data encoding:NSUTF8StringEncoding];
        if (utf8 != nil) return utf8;
        NSString *latin1 = [[NSString alloc] initWithData:data encoding:NSISOLatin1StringEncoding];
        return latin1 ?: @"";
    }
    return [obj description] ?: @"";
}

int32_t mc_mac_plist_json(
    const uint8_t *path_ptr, uint64_t path_len,
    uint8_t *out_ptr, uint64_t out_cap
) {
    @autoreleasepool {
        NSString *path = mc_str_from_slice(path_ptr, path_len);
        if (path.length == 0) return -1;
        NSURL *url = [NSURL fileURLWithPath:path];
        if (![url.URLByResolvingSymlinksInPath.path isEqualToString:url.path]) return -1;

        struct stat st;
        if (lstat(path.fileSystemRepresentation, &st) != 0) return -1;
        if (!S_ISREG(st.st_mode) || st.st_size >= 4000000LL) return -1;

        NSData *raw = [NSData dataWithContentsOfURL:url];
        if (raw == nil) return -1;
        id plist = [NSPropertyListSerialization propertyListWithData:raw
                                                             options:NSPropertyListImmutable
                                                              format:NULL
                                                               error:nil];
        if (plist == nil) return -1;
        id converted = mc_plist_to_json_obj(plist, 0);
        if (![NSJSONSerialization isValidJSONObject:converted]) return -1;
        NSData *jsonData = [NSJSONSerialization dataWithJSONObject:converted options:0 error:nil];
        int64_t written = mc_write_data(jsonData, out_ptr, out_cap);
        if (written == -2) return -2;
        return written > 0 ? (int32_t)written : -1;
    }
}

/// Returns 1 when the system appearance is dark, 0 when light. Uses the app's effective
/// appearance (resolves to the current system setting when the app does not override it).
int32_t mc_mac_system_dark(void) {
    @autoreleasepool {
        NSAppearance *eff = [[NSApplication sharedApplication] effectiveAppearance];
        NSString *best = [eff bestMatchFromAppearancesWithNames:@[ NSAppearanceNameAqua, NSAppearanceNameDarkAqua ]];
        return [best isEqualToString:NSAppearanceNameDarkAqua] ? 1 : 0;
    }
}

int32_t mc_mac_can_read_tcc(void) {
    int fd = open("/Library/Application Support/com.apple.TCC/TCC.db", O_RDONLY | O_CLOEXEC | O_NOFOLLOW);
    if (fd >= 0) {
        close(fd);
        return 1;
    }
    if (errno == EPERM || errno == EACCES) {
        return 0;
    }
    return -1;
}

int32_t mc_mac_fnmatch(
    const uint8_t *pat_ptr, uint64_t pat_len,
    const uint8_t *str_ptr, uint64_t str_len
) {
    if (pat_ptr == NULL || str_ptr == NULL) return 0;
    char *pat = (char *)malloc((size_t)pat_len + 1);
    char *text = (char *)malloc((size_t)str_len + 1);
    if (pat == NULL || text == NULL) {
        free(pat);
        free(text);
        return 0;
    }
    memcpy(pat, pat_ptr, (size_t)pat_len);
    pat[pat_len] = '\0';
    memcpy(text, str_ptr, (size_t)str_len);
    text[str_len] = '\0';
    int matched = (fnmatch(pat, text, FNM_PATHNAME) == 0) ? 1 : 0;
    free(pat);
    free(text);
    return matched;
}

int32_t mc_mac_can_evict_icloud(const uint8_t *path_ptr, uint64_t path_len) {
    @autoreleasepool {
        NSString *path = mc_str_from_slice(path_ptr, path_len);
        if (path.length == 0) return 0;
        NSURL *url = [NSURL fileURLWithPath:path];
        NSArray<NSURLResourceKey> *keys = @[
            NSURLIsUbiquitousItemKey,
            NSURLUbiquitousItemIsUploadedKey,
            NSURLUbiquitousItemIsUploadingKey,
            NSURLUbiquitousItemIsDownloadingKey,
            NSURLUbiquitousItemDownloadingStatusKey,
            NSURLUbiquitousItemHasUnresolvedConflictsKey,
            NSURLIsRegularFileKey,
            NSURLIsSymbolicLinkKey,
        ];
        NSDictionary<NSURLResourceKey, id> *vals = [url resourceValuesForKeys:keys error:nil];
        if (vals == nil) return 0;
        BOOL isRegular = [vals[NSURLIsRegularFileKey] boolValue];
        BOOL isSymlink = [vals[NSURLIsSymbolicLinkKey] boolValue];
        BOOL isUbiq = [vals[NSURLIsUbiquitousItemKey] boolValue];
        BOOL isUploaded = [vals[NSURLUbiquitousItemIsUploadedKey] boolValue];
        NSNumber *uploading = vals[NSURLUbiquitousItemIsUploadingKey];
        NSNumber *downloading = vals[NSURLUbiquitousItemIsDownloadingKey];
        NSNumber *conflicts = vals[NSURLUbiquitousItemHasUnresolvedConflictsKey];
        id dlStatus = vals[NSURLUbiquitousItemDownloadingStatusKey];
        BOOL ok = isRegular
            && !isSymlink
            && isUbiq
            && isUploaded
            && (uploading != nil && ![uploading boolValue])
            && (downloading != nil && ![downloading boolValue])
            && (conflicts != nil && ![conflicts boolValue])
            && [dlStatus isEqual:NSURLUbiquitousItemDownloadingStatusCurrent];
        return ok ? 1 : 0;
    }
}

int32_t mc_mac_evict_icloud(const uint8_t *path_ptr, uint64_t path_len) {
    @autoreleasepool {
        NSString *path = mc_str_from_slice(path_ptr, path_len);
        if (path.length == 0) return 0;
        NSURL *url = [NSURL fileURLWithPath:path];
        NSError *err = nil;
        BOOL ok = [[NSFileManager defaultManager] evictUbiquitousItemAtURL:url error:&err];
        return ok ? 1 : 0;
    }
}

int32_t mc_mac_truncate_log(
    const uint8_t *path_ptr, uint64_t path_len,
    uint64_t inode, int32_t device, uint64_t expected_size
) {
    @autoreleasepool {
        NSString *path = mc_str_from_slice(path_ptr, path_len);
        if (path.length == 0) return -1;
        int fd = open(path.fileSystemRepresentation, O_WRONLY | O_NOFOLLOW | O_NONBLOCK);
        if (fd < 0) return -1;
        struct stat st;
        int32_t rc = 0;
        if (fstat(fd, &st) == 0 &&
            (uint64_t)st.st_ino == inode &&
            (int32_t)st.st_dev == device &&
            st.st_nlink == 1 &&
            st.st_uid == getuid() &&
            (uint64_t)st.st_size == expected_size &&
            S_ISREG(st.st_mode) &&
            st.st_size >= 100LL * 1024LL * 1024LL) {
            if (ftruncate(fd, 0) == 0) {
                rc = 1;
            } else {
                rc = -1;
            }
        }
        close(fd);
        return rc;
    }
}

int32_t mc_mac_flock_open(const uint8_t *path_ptr, uint64_t path_len) {
    @autoreleasepool {
        NSString *path = mc_str_from_slice(path_ptr, path_len);
        if (path.length == 0) return -1;
        int fd = open(path.fileSystemRepresentation, O_RDWR | O_NOFOLLOW | O_NONBLOCK);
        if (fd < 0) return -1;
        if (flock(fd, LOCK_EX | LOCK_NB) != 0) {
            close(fd);
            return -1;
        }
        return (int32_t)fd;
    }
}

int32_t mc_mac_flock_close(int32_t fd) {
    if (fd < 0) return -1;
    return close(fd) == 0 ? 0 : -1;
}

int32_t mc_mac_temp_dir(uint8_t *out_ptr, uint64_t out_cap) {
    @autoreleasepool {
        NSString *raw = NSTemporaryDirectory();
        if (raw == nil || raw.length == 0) return -1;
        NSString *resolved = [NSURL fileURLWithPath:raw].URLByResolvingSymlinksInPath.path;
        if (resolved == nil || resolved.length == 0) return -1;
        int64_t written = mc_write_string(resolved, out_ptr, out_cap);
        return written > 0 ? (int32_t)written : -1;
    }
}

uint32_t mc_mac_uid(void) {
    return (uint32_t)getuid();
}

int32_t mc_mac_is_writable(const uint8_t *path_ptr, uint64_t path_len) {
    @autoreleasepool {
        NSString *path = mc_str_from_slice(path_ptr, path_len);
        if (path.length == 0) return 0;
        return [[NSFileManager defaultManager] isWritableFileAtPath:path] ? 1 : 0;
    }
}

/* Native macOS context menu bridge for right-click / Control-click on rows. */
static NSString *g_ctx_spec = @"";
static NSString *g_ctx_action = nil;

@interface McCtxMenuTarget : NSObject
- (void)onPick:(NSMenuItem *)item;
@end

@implementation McCtxMenuTarget
- (void)onPick:(NSMenuItem *)item {
    if ([item.representedObject isKindOfClass:[NSString class]]) {
        @synchronized ([McCtxMenuTarget class]) {
            g_ctx_action = (NSString *)item.representedObject;
        }
    }
}
@end

static McCtxMenuTarget *g_ctx_target = nil;
static id g_ctx_monitor = nil;

static void mc_add_ctx_item(NSMenu *menu, NSString *title, NSString *action) {
    NSMenuItem *item = [[NSMenuItem alloc] initWithTitle:title action:@selector(onPick:) keyEquivalent:@""];
    item.target = g_ctx_target;
    item.representedObject = action;
    [menu addItem:item];
}

static void mc_ensure_ctx_monitor(void) {
    if (g_ctx_monitor != nil || NSApp == nil || ![NSThread isMainThread]) return;
    g_ctx_target = [[McCtxMenuTarget alloc] init];
    g_ctx_monitor = [NSEvent addLocalMonitorForEventsMatchingMask:(NSEventMaskRightMouseDown | NSEventMaskLeftMouseDown)
                                                          handler:^NSEvent *(NSEvent *event) {
        if (event.type == NSEventTypeLeftMouseDown && (event.modifierFlags & NSEventModifierFlagControl) == 0) {
            return event;
        }
        NSString *spec = nil;
        @synchronized ([McCtxMenuTarget class]) {
            spec = g_ctx_spec;
        }
        if (spec == nil || spec.length == 0 || event.window == nil || event.window.contentView == nil) {
            return event;
        }
        NSArray<NSString *> *parts = [spec componentsSeparatedByString:@"\n"];
        if (parts.count < 2) return event;
        NSString *kind = parts[0];
        NSMenu *menu = [[NSMenu alloc] initWithTitle:@""];
        if ([kind isEqualToString:@"repo"] && parts.count >= 3) {
            NSString *repoId = parts[1];
            BOOL isPinned = [parts[2] isEqualToString:@"1"];
            mc_add_ctx_item(menu, isPinned ? @"Unpin" : @"Pin", [@"pin\n" stringByAppendingString:repoId]);
            mc_add_ctx_item(menu, @"Hide (add .noclean)", [@"hide_repo\n" stringByAppendingString:repoId]);
        } else if ([kind isEqualToString:@"mac"]) {
            NSString *path = parts[1];
            mc_add_ctx_item(menu, @"Hide from Mac Cleanup", [@"hide_mac\n" stringByAppendingString:path]);
            mc_add_ctx_item(menu, @"Reveal in Finder", [@"reveal\n" stringByAppendingString:path]);
        } else if ([kind isEqualToString:@"art"]) {
            NSString *path = parts[1];
            mc_add_ctx_item(menu, @"Reveal in Finder", [@"reveal\n" stringByAppendingString:path]);
        }
        if (menu.numberOfItems == 0) return event;
        [NSMenu popUpContextMenu:menu withEvent:event forView:event.window.contentView];
        return nil;
    }];
}

int32_t mc_mac_set_ctx_menu(const uint8_t *spec_ptr, uint64_t spec_len) {
    @autoreleasepool {
        if (![NSThread isMainThread]) return 0;
        mc_ensure_ctx_monitor();
        NSString *spec = mc_str_from_slice(spec_ptr, spec_len);
        @synchronized ([McCtxMenuTarget class]) {
            g_ctx_spec = spec ?: @"";
        }
        return 1;
    }
}

int32_t mc_mac_take_ctx_action(uint8_t *out_ptr, uint64_t out_cap) {
    @autoreleasepool {
        NSString *action = nil;
        @synchronized ([McCtxMenuTarget class]) {
            action = g_ctx_action;
            g_ctx_action = nil;
        }
        if (action == nil || action.length == 0) return 0;
        int64_t written = mc_write_string(action, out_ptr, out_cap);
        return written > 0 ? (int32_t)written : 0;
    }
}
