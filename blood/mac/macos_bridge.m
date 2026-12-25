/* Minimal macOS bridge for headless macclean-core (Blood FFI).
 *
 * Provides:
 * 1. Move to Trash via NSFileManager.trashItemAtURL (preserving Finder Put Back).
 * 2. Disk free/total space via statvfs.
 * 3. APFS copy-on-write clone-aware directory sizing via stat st_blocks + inode dedup.
 * 4. Native notifications via UNUserNotificationCenter (with osascript fallback in Blood).
 * 5. Enclosing `.app` bundle path lookup and `libmac_app_updater.dylib` invocation.
 */
#import <Foundation/Foundation.h>
#import <UserNotifications/UserNotifications.h>
#include <dirent.h>
#include <dlfcn.h>
#include <stdbool.h>
#include <stdint.h>
#include <stdlib.h>
#include <string.h>
#include <sys/stat.h>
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

int32_t mc_mac_trash_path(
    const uint8_t *path_ptr, uint64_t path_len,
    uint8_t *err_ptr, uint64_t err_cap
) {
    @autoreleasepool {
        NSString *path = mc_str_from_slice(path_ptr, path_len);
        if (path.length == 0) {
            mc_write_string(@"Empty path", err_ptr, err_cap);
            return -1;
        }
        NSURL *url = [NSURL fileURLWithPath:path];
        NSError *error = nil;
        BOOL ok = [[NSFileManager defaultManager] trashItemAtURL:url resultingItemURL:nil error:&error];
        if (!ok) {
            NSString *msg = error.localizedDescription ?: @"Failed to move item to Trash";
            mc_write_string(msg, err_ptr, err_cap);
            return -1;
        }
        return 0;
    }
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

static bool mc_inode_set_insert(McInodeSet *s, uint64_t dev, uint64_t ino) {
    if (s->len * 10 >= s->cap * 7) {
        mc_inode_set_grow(s);
        if (s->cap == 0) return true;
    }
    size_t mask = s->cap - 1;
    size_t idx = (size_t)(mc_hash_inode(dev, ino) & mask);
    while (s->slots[idx].used) {
        if (s->slots[idx].dev == dev && s->slots[idx].ino == ino) {
            return false;
        }
        idx = (idx + 1) & mask;
    }
    s->slots[idx].dev = dev;
    s->slots[idx].ino = ino;
    s->slots[idx].used = 1;
    s->len++;
    return true;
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
        if (lstat(child, &st) == 0) {
            int64_t mt = (int64_t)st.st_mtimespec.tv_sec;
            if (mt > *newest_mtime_secs) {
                *newest_mtime_secs = mt;
            }
            if (S_ISDIR(st.st_mode)) {
                mc_walk_size(child, seen, unique_bytes, shared_clone_bytes, newest_mtime_secs);
            } else if (S_ISREG(st.st_mode)) {
                bool first = true;
                if (st.st_nlink > 1) {
                    first = mc_inode_set_insert(seen, (uint64_t)st.st_dev, (uint64_t)st.st_ino);
                }
                if (first) {
                    uint64_t alloc = (uint64_t)st.st_blocks * 512ULL;
                    uint64_t logical = (uint64_t)st.st_size;
                    uint64_t effective = alloc > 0 ? alloc : logical;
                    /* On APFS, cloned files share extents (smaller allocated vs logical or SF_DATALESS). */
                    if (logical > effective && alloc > 0 && (st.st_flags & SF_DATALESS) == 0) {
                        *unique_bytes += effective;
                        *shared_clone_bytes += (logical - effective);
                    } else {
                        *unique_bytes += effective;
                    }
                }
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
        } else if (S_ISREG(root_st.st_mode)) {
            unique_bytes = (uint64_t)root_st.st_blocks * 512ULL;
            if (unique_bytes == 0) unique_bytes = (uint64_t)root_st.st_size;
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

typedef intptr_t (*mac_app_updater_v1_fn)(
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
        NSString *dylibPath = [fwURL URLByAppendingPathComponent:@"libmac_app_updater.dylib"].path;
        if (dylibPath == nil || dylibPath.length == 0) {
            return mc_write_json_error("This build cannot load the app updater.", out_ptr, out_cap);
        }
        void *lib = dlopen(dylibPath.fileSystemRepresentation, RTLD_NOW | RTLD_LOCAL);
        if (lib == NULL) {
            return mc_write_json_error("This build cannot load the app updater.", out_ptr, out_cap);
        }
        mac_app_updater_v1_fn invoke = (mac_app_updater_v1_fn)dlsym(lib, "mac_app_updater_v1");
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
