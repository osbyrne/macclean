import AppKit
import SwiftUI

struct MacCandidate: Identifiable, Equatable, Sendable {
    let url: URL
    let group: String
    let owner: String?
    let review: Bool
    let inode: UInt64
    let device: Int32
    let modified: Date
    let bytes: Int
    let fingerprint: Int
    var id: String { url.path }

    func busy(_ apps: Set<String>) -> Bool {
        guard let owner else { return false }
        return apps.contains { $0 == owner || $0.hasPrefix(owner + ".") }
    }
}

enum CodexRelease {
    static let group = "Previous Codex versions"

    private struct Manifest: Decodable {
        let version, target, variant, entrypoint: String
        let layoutVersion: Int
    }

    private static func manifest(_ directory: URL) -> Manifest? {
        let file = directory.appendingPathComponent("codex-package.json")
        let binary = directory.appendingPathComponent("bin/codex")
        guard file.resolvingSymlinksInPath().path == file.path,
              binary.resolvingSymlinksInPath().path == binary.path,
              FileManager.default.isExecutableFile(atPath: binary.path),
              let data = try? Data(contentsOf: file),
              let info = try? JSONDecoder().decode(Manifest.self, from: data),
              info.layoutVersion == 1, info.variant == "codex", info.entrypoint == "bin/codex",
              ["aarch64-apple-darwin", "x86_64-apple-darwin"].contains(info.target),
              info.version.range(of: #"^[0-9]+\.[0-9]+\.[0-9]+$"#, options: .regularExpression) != nil,
              directory.lastPathComponent == info.version + "-" + info.target else { return nil }
        return info
    }

    static func eligible(_ directory: URL) -> Bool {
        let releases = directory.deletingLastPathComponent()
        let package = releases.deletingLastPathComponent()
        let current = package.appendingPathComponent("current").resolvingSymlinksInPath()
        guard current.deletingLastPathComponent().path == releases.path,
              let active = manifest(current), let candidate = manifest(directory),
              candidate.target == active.target,
              candidate.version.compare(active.version, options: .numeric) == .orderedAscending,
              let update = try? String(contentsOf: package.appendingPathComponent("auto-update-version"), encoding: .utf8),
              update.trimmingCharacters(in: .whitespacesAndNewlines) == current.lastPathComponent else { return false }
        let check = Process()
        check.executableURL = URL(fileURLWithPath: "/usr/sbin/lsof")
        check.arguments = ["-nP", "-t", "+D", directory.path]
        let pipe = Pipe()
        check.standardOutput = pipe
        check.standardError = pipe
        do {
            try check.run()
            let output = pipe.fileHandleForReading.readDataToEndOfFile()
            check.waitUntilExit()
            return check.terminationStatus == 1 && output.isEmpty
        } catch { return false }
    }

    static func lock(_ directory: URL) -> Int32 {
        let package = directory.deletingLastPathComponent().deletingLastPathComponent()
        let fd = open(package.appendingPathComponent("install.lock").path, O_RDWR | O_NOFOLLOW | O_NONBLOCK)
        guard fd >= 0 else { return -1 }
        guard flock(fd, LOCK_EX | LOCK_NB) == 0 else { close(fd); return -1 }
        return fd
    }
}

struct MacInventory: Sendable {
    var items = [MacCandidate]()
    var denied = Set<String>()

    static func scan(home: URL, system: Bool = true, now: Date = Date()) -> Self {
        var result = Self()
        var seen = Set<String>()
        let fm = FileManager.default
        let library = home.appendingPathComponent("Library")
        let caches = library.appendingPathComponent("Caches")
        let support = library.appendingPathComponent("Application Support")
        let cutoff = now.addingTimeInterval(-14 * 86400)
        func valid(_ url: URL) -> Bool {
            url.resolvingSymlinksInPath().path == url.path
        }
        func children(_ url: URL) -> [URL] {
            guard valid(url) else { return [] }
            do { return try fm.contentsOfDirectory(at: url, includingPropertiesForKeys: nil, options: .skipsHiddenFiles).map { url.appendingPathComponent($0.lastPathComponent, isDirectory: $0.hasDirectoryPath) } }
            catch {
                if (error as NSError).code != NSFileReadNoSuchFileError { result.denied.insert(url.path) }
                return []
            }
        }
        func add(_ url: URL, _ group: String, _ owner: String? = nil, review: Bool = false, oldFile: Bool = false) {
            guard valid(url), let attr = try? fm.attributesOfItem(atPath: url.path),
                  attr[.type] as? FileAttributeType == (oldFile ? .typeRegular : .typeDirectory),
                  let modified = attr[.modificationDate] as? Date,
                  let inode = attr[.systemFileNumber] as? NSNumber,
                  let device = attr[.systemNumber] as? NSNumber else { return }
            if oldFile && max(modified, attr[.creationDate] as? Date ?? modified) >= cutoff { return }
            guard seen.insert(url.path).inserted, !fm.fileExists(atPath: url.deletingLastPathComponent().appendingPathComponent(".noclean").path) else { return }
            var fingerprint = 0
            var size = 0
            if oldFile {
                size = (attr[.size] as? NSNumber)?.intValue ?? 0
            } else {
                var failed = false
                guard let files = fm.enumerator(at: url, includingPropertiesForKeys: [.fileAllocatedSizeKey, .isRegularFileKey, .isSymbolicLinkKey, .isMountTriggerKey, .contentModificationDateKey, .fileResourceIdentifierKey], errorHandler: { _, _ in failed = true; return false }) else { return }
                for case let file as URL in files {
                    guard let info = try? file.resourceValues(forKeys: [.fileAllocatedSizeKey, .isRegularFileKey, .isSymbolicLinkKey, .isMountTriggerKey, .contentModificationDateKey, .fileResourceIdentifierKey]),
                          info.isMountTrigger != true else { failed = true; break }
                    if [".noclean", "Cookies", "Login Data", "History", "Local Storage", "IndexedDB", "Sessions", "org.sparkle-project.Sparkle"].contains(file.lastPathComponent) { return }
                    if info.isSymbolicLink != true && info.isRegularFile == true {
                        var hash = Hasher()
                        hash.combine(file.path)
                        hash.combine(info.contentModificationDate)
                        hash.combine(info.fileResourceIdentifier?.hash)
                        fingerprint ^= hash.finalize()
                        size += info.fileAllocatedSize ?? 0
                    }
                }
                if failed { result.denied.insert(url.path); return }
            }
            guard size > 0 else { return }
            result.items.append(MacCandidate(url: url, group: group, owner: owner, review: review,
                inode: inode.uint64Value, device: device.int32Value, modified: modified, bytes: size, fingerprint: fingerprint))
        }
        let browsers = ["Google/Chrome":"com.google.Chrome", "BraveSoftware/Brave-Browser":"com.brave.Browser",
                        "Microsoft Edge":"com.microsoft.edgemac", "Arc":"company.thebrowser.Browser",
                        "Google/Chrome Beta":"com.google.Chrome.beta", "Google/Chrome Canary":"com.google.Chrome.canary",
                        "Microsoft Edge Beta":"com.microsoft.edgemac.Beta", "BraveSoftware/Brave-Browser-Beta":"com.brave.Browser.beta",
                        "Opera Software/com.operasoftware.Opera":"com.operasoftware.Opera",
                        "Chromium":"org.chromium.Chromium", "Vivaldi":"com.vivaldi.Vivaldi"]
        for (folder, owner) in browsers {
            for root in [caches, support] {
                for leaf in ["ShaderCache", "GrShaderCache", "GraphiteDawnCache", "component_crx_cache", "DawnGraphiteCache"] {
                    add(root.appendingPathComponent(folder + "/" + leaf), "Browsers", owner)
                }
                for profile in children(root.appendingPathComponent(folder)) where profile.lastPathComponent == "Default" || profile.lastPathComponent.hasPrefix("Profile ") {
                    for leaf in ["Cache", "Code Cache", "GPUCache", "DawnCache", "image_cache", "GrShaderCache", "GraphiteDawnCache", "DawnGraphiteCache"] {
                        add(profile.appendingPathComponent(leaf), "Browsers", owner)
                    }
                }
            }
        }
        for (folder, owner) in [("Firefox", "org.mozilla.firefox"), ("zen", "app.zen-browser.zen"), ("Waterfox", "net.waterfox.waterfox")] {
            for root in [caches, support] {
                for profile in children(root.appendingPathComponent(folder + "/Profiles")) {
                    for leaf in ["cache2", "startupCache", "shader-cache"] {
                        add(profile.appendingPathComponent(leaf), "Browsers", owner)
                    }
                }
            }
        }
        add(caches.appendingPathComponent("com.apple.Safari"), "Browsers", "com.apple.Safari")
        add(library.appendingPathComponent("Containers/com.apple.Safari/Data/Library/Caches/com.apple.Safari"), "Browsers", "com.apple.Safari")
        let apps = [
            ("iDingTalk", "com.alibaba.DingTalkMac", "Messaging"),
            ("WeChat", "com.tencent.xinWeChat", "Messaging"),
            ("Signal", "org.whispersystems.signal-desktop", "Messaging"),
            ("WhatsApp", "net.whatsapp.WhatsApp", "Messaging"),
            ("Telegram", "ru.keepcoder.Telegram", "Messaging"),
            ("zoom.us", "us.zoom.xos", "Messaging"),
            ("Sketch", "com.bohemiancoding.sketch3", "Design"),
            ("Canva", "com.canva.CanvaDesktop", "Design"),
            ("Postman", "com.postmanlabs.mac", "Developer tools"),
            ("Antigravity", "com.google.antigravity", "AI tools"),
            ("Windsurf", "com.exafunction.windsurf", "AI tools"),
            ("Obsidian", "md.obsidian", "Applications"),
            ("Slack", "com.tinyspeck.slackmacgap", "Messaging"),
            ("discord", "com.hnc.Discord", "Messaging"),
            ("Microsoft Teams", "com.microsoft.teams2", "Messaging"),
            ("Figma", "com.figma.Desktop", "Design"),
            ("Claude", "com.anthropic.claudefordesktop", "AI tools"),
            ("Codex", "com.openai.codex", "AI tools"),
            ("ChatGPT", "com.openai.chat", "AI tools"),
            ("Cursor", "com.todesktop.230313mzl4w4u92", "AI tools"),
            ("Code", "com.microsoft.VSCode", "Developer tools"),
            ("Notion", "notion.id", "Applications"),
            ("Spotify", "com.spotify.client", "Applications"),
            ("Dropbox", "com.getdropbox.dropbox", "Cloud storage"),
            ("Google Drive", "com.google.drivefs", "Cloud storage"),
            ("OneDrive", "com.microsoft.OneDrive", "Cloud storage")
        ]
        for (folder, owner, group) in apps {
            let review = ["Messaging", "Cloud storage", "Applications"].contains(group)
            add(caches.appendingPathComponent(owner), group, owner, review: review)
            for leaf in ["Cache", "Code Cache", "GPUCache", "CachedData", "DawnCache"] {
                add(support.appendingPathComponent(folder + "/" + leaf), group, owner, review: review)
            }
        }
        for leaf in ["StickerCache", "Caches/Previews/Attachments", "Caches/Previews/StickerCache"] {
            add(library.appendingPathComponent("Messages/" + leaf), "Message previews", "com.apple.MobileSMS", review: true)
        }
        for container in children(library.appendingPathComponent("Containers")) {
            let id = container.lastPathComponent
            let apple = ["com.apple.mediaanalysisd", "com.apple.AppStore", "com.apple.stocks", "com.apple.AvatarUI.AvatarPickerMemojiPicker", "com.apple.AMPArtworkAgent", "com.apple.CoreDevice.CoreDeviceService", "com.apple.wallpaper.agent"]
            guard apple.contains(id) || apps.contains(where: { $0.1 == id }) else { continue }
            let root = container.appendingPathComponent("Data/Library/Caches")
            for dir in children(root) {
                add(dir, "Sandboxed app caches", id, review: true)
            }
        }
        for (folder, owner) in [("GeoServices", "com.apple.Maps"), ("Quick Look", "com.apple.quicklook"), ("com.apple.photoanalysisd", "com.apple.Photos"), ("com.apple.AppleMediaServices", "com.apple.Music"), ("com.apple.bird", "com.apple.bird"), ("com.apple.cloudd", "com.apple.cloudd")] {
            add(caches.appendingPathComponent(folder), "System caches", owner, review: true)
        }
        for package in ["standalone", "app-server-daemon"] {
            let releases = home.appendingPathComponent(".codex/packages/\(package)/releases")
            for directory in children(releases) where valid(directory) && directory.hasDirectoryPath {
                let fd = CodexRelease.lock(directory)
                guard fd >= 0 else { continue }
                defer { close(fd) }
                if CodexRelease.eligible(directory) {
                    add(directory, CodexRelease.group, review: true)
                }
            }
        }
        let claude = home.appendingPathComponent(".local/bin/claude")
        let versions = home.appendingPathComponent(".local/share/claude/versions")
        let active = claude.resolvingSymlinksInPath()
        if active.deletingLastPathComponent().path == versions.path && fm.isExecutableFile(atPath: active.path) {
            let builds = children(versions).filter {
                $0.lastPathComponent.range(of: #"^[0-9]+\.[0-9]+\.[0-9]+$"#, options: .regularExpression) != nil
            }.sorted { $0.lastPathComponent.compare($1.lastPathComponent, options: .numeric) == .orderedDescending }
            for build in builds.dropFirst(2) where build.path != active.path {
                add(build, "Old Claude Code versions", "com.anthropic.claudefordesktop", review: true, oldFile: true)
            }
        }
        let avds = home.appendingPathComponent(".android/avd")
        let devices = children(avds).filter { $0.pathExtension == "avd" }
        var references = Set<String>()
        var canCheckImages = !devices.isEmpty && ProcessInfo.processInfo.environment["ANDROID_AVD_HOME"] == nil
        for device in devices {
            let config = device.appendingPathComponent("config.ini")
            if valid(config), let text = try? String(contentsOf: config, encoding: .utf8),
               let line = text.components(separatedBy: .newlines).first(where: { $0.hasPrefix("image.sysdir.1=") }) {
                references.insert(String(line.dropFirst("image.sysdir.1=".count)).trimmingCharacters(in: CharacterSet(charactersIn: "/ ")))
            } else { canCheckImages = false }
            let entries = children(device)
            guard !entries.isEmpty, !entries.contains(where: { $0.lastPathComponent.contains(".lock") }) else { continue }
            add(device.appendingPathComponent("snapshots/default_boot"), "Android Quick Boot snapshots", "com.google.android.studio", review: true)
        }
        if canCheckImages && children(avds).filter({ $0.pathExtension == "ini" }).count == devices.count {
            let sdk = library.appendingPathComponent("Android/sdk")
            for platform in children(sdk.appendingPathComponent("system-images")) where platform.lastPathComponent.hasPrefix("android-") {
                for variant in children(platform) {
                    for arch in children(variant) {
                        let relative = String(arch.path.dropFirst(sdk.path.count + 1))
                        guard !references.contains(where: { $0 == relative || $0.hasSuffix("/" + relative) }),
                              fm.fileExists(atPath: arch.appendingPathComponent("system.img").path),
                              fm.fileExists(atPath: arch.appendingPathComponent("package.xml").path) else { continue }
                        add(arch, "Android images outside known devices", "com.google.android.studio", review: true)
                    }
                }
            }
        }
        for build in children(library.appendingPathComponent("Developer/Xcode/DerivedData")) {
            let info = build.appendingPathComponent("info.plist")
            guard valid(info), let data = try? Data(contentsOf: info),
                  let plist = try? PropertyListSerialization.propertyList(from: data, format: nil) as? [String: Any],
                  let path = plist["WorkspacePath"] as? String, path.hasPrefix(home.path + "/"),
                  !fm.fileExists(atPath: path), let date = try? build.resourceValues(forKeys: [.contentModificationDateKey]).contentModificationDate,
                  date < cutoff else { continue }
            add(build, "Xcode builds for missing workspaces", "com.apple.dt.Xcode", review: true)
        }
        for state in children(library.appendingPathComponent("Saved Application State")) where state.pathExtension == "savedState" {
            let id = state.deletingPathExtension().lastPathComponent
            guard id.contains("."), !id.hasPrefix("com.apple."),
                  let date = try? state.resourceValues(forKeys: [.contentModificationDateKey]).contentModificationDate,
                  date < cutoff, NSWorkspace.shared.urlForApplication(withBundleIdentifier: id) == nil else { continue }
            add(state, "Possible leftover window states", id, review: true)
        }
        for app in children(caches) where app.lastPathComponent.hasSuffix(".ShipIt") {
            let id = String(app.lastPathComponent.dropLast(7))
            for file in children(app) where ["zip", "dmg", "pkg"].contains(file.pathExtension.lowercased()) {
                add(file, "Old updater downloads", id, review: true, oldFile: true)
            }
        }
        let known = Set(apps.map { $0.1 } + Array(browsers.values) + ["org.mozilla.firefox", "org.cocoapods.CocoaPods"])
        for dir in children(caches) where dir.lastPathComponent != "org.swift.swiftpm" && !dir.lastPathComponent.hasSuffix(".ShipIt") {
            let id = dir.lastPathComponent
            guard id.range(of: #"^(com|org|io|net|app)\.[\w-]+\.[\w.-]+$"#, options: .regularExpression) != nil,
                  !id.lowercased().hasPrefix("com.apple."), !known.contains(id) else { continue }
            let installed = NSWorkspace.shared.urlForApplication(withBundleIdentifier: id) != nil
            if !installed && !id.hasSuffix(".ShipIt") && !id.hasPrefix("com.microsoft.") && !id.hasPrefix("com.google.") {
                let preferences = library.appendingPathComponent("Preferences/\(id).plist")
                add(preferences, "Possible leftover settings", id, review: true, oldFile: true)
                for leaf in ["Cache", "Code Cache", "GPUCache", "Logs"] {
                    add(support.appendingPathComponent(id + "/" + leaf), "Possible leftover app data", id, review: true)
                }
            }
            add(dir, installed ? "Application caches" : "Possible leftovers", id, review: true)
        }
        for path in ["org.swift.swiftpm", "com.apple.dt.Xcode", "com.apple.dt.Xcode.SourceControl.Git"] {
            add(caches.appendingPathComponent(path), "Developer tools", "com.apple.dt.Xcode", review: true)
        }
        for path in ["com.apple.helpd", "com.apple.iconservices.store", "com.apple.QuickLook.thumbnailcache", "com.apple.MediaAnalysis"] {
            add(caches.appendingPathComponent(path), "System caches", path, review: true)
        }
        for folder in ["Desktop", "Downloads"] {
            for file in children(home.appendingPathComponent(folder)) where ["dmg","pkg","mpkg"].contains(file.pathExtension.lowercased()) {
                add(file, "Installers older than 14 days", review: true, oldFile: true)
            }
        }
        var logs = [library.appendingPathComponent("Logs"), library.appendingPathComponent("Developer/CoreSimulator/Logs")]
        logs.append(library.appendingPathComponent("Logs/Homebrew"))
        if system {
            logs += ["/Library/Logs", "/private/var/log", "/Library/Logs/DiagnosticReports", "/private/var/db/DiagnosticPipeline", "/private/var/db/powerlog", "/private/var/db/reportmemoryexception/MemoryLimitViolations"].map { URL(fileURLWithPath: $0) }
            func inspectCaches(_ root: URL, depth: Int) {
                for entry in children(root) {
                    if entry.hasDirectoryPath {
                        if depth > 1 { inspectCaches(entry, depth: depth - 1) }
                    } else if ["cache", "log"].contains(entry.pathExtension.lowercased()) {
                        add(entry, "Old system cache files", review: true, oldFile: true)
                    }
                }
            }
            inspectCaches(URL(fileURLWithPath: "/Library/Caches"), depth: 5)
        }
        for root in logs {
            let entries = children(root)
            for file in entries + entries.filter({ $0.hasDirectoryPath }).flatMap(children) where ["log","ips","crash","spin","diag","hang","panic"].contains(file.pathExtension.lowercased()) {
                add(file, "Old logs and diagnostics", review: true, oldFile: true)
            }
        }
        result.items.sort { $0.bytes > $1.bytes }
        return result
    }
}

struct MacCleanupView: View {
    @Environment(\.dismiss) private var dismiss
    @State private var inventory = MacInventory()
    @State private var selected = Set<String>()
    @State private var excluded = Set(UserDefaults.standard.stringArray(forKey: "macCleanupExcluded") ?? [])
    @State private var history = UserDefaults.standard.stringArray(forKey: "macCleanupHistory") ?? []
    @State private var busy = false
    @State private var confirming = false
    @State private var page = 0
    @State private var running = Set<String>()
    @State private var status = "Scanning…"

    @State private var snapshots = [String]()
    @State private var action: String?
    @State private var systemMessage = ""

    @AppStorage("macCleanupPermanent") private var permanent = false

    private var systemActions: some View {
        List {
            Section("Removal method") {
                Toggle("Permanently delete selected user files", isOn: $permanent)
                Text("By default, items move to Trash. System files always use Trash. Developer cleanup in the main window has its own removal policy.")
            }
            Section("Manage separately") {
                Button("Open macOS storage settings") {
                    NSWorkspace.shared.open(URL(string: "x-apple.systempreferences:com.apple.settings.Storage")!)
                }
                Text("Manage device backups, iCloud documents, Mail and system updates in their apps. MacClean leaves them in place.")
            }
            Section("Trash") {
                Text("Emptying Finder’s Trash permanently deletes all trashed files, including those on connected volumes.")
                Button("Empty Trash…", role: .destructive) { action = "Empty Trash" }
            }
            Section("Local Time Machine snapshots") {
                Text("Removing a snapshot permanently removes that local restore point. Backup disks are unaffected.")
                ForEach(snapshots, id: \.self) { date in
                    HStack {
                        Text(date)
                        Spacer()
                        Button("Remove…", role: .destructive) { action = date }
                    }
                }
                Button("List snapshots") {
                    Task {
                        busy = true
                        let output = await Task.detached { Self.command("/usr/bin/tmutil", ["listlocalsnapshots", "/"]) }.value
                        snapshots = output.components(separatedBy: .newlines).compactMap(Self.snapshotDate)
                        systemMessage = output
                        busy = false
                    }
                }
            }
            Text(systemMessage).textSelection(.enabled)
        }
        .alert("Permanently remove this data?", isPresented: Binding(get: { action != nil }, set: { if !$0 { action = nil } }), presenting: action) { value in
            Button("Cancel", role: .cancel) {}
            Button("Remove permanently", role: .destructive) {
                Task {
                    busy = true
                    let result = await Task.detached { Self.perform(value) }.value
                    systemMessage = result
                    snapshots = []
                    history.insert("\(Date().formatted()) · \(value) · \(result)", at: 0)
                    UserDefaults.standard.set(Array(history.prefix(500)), forKey: "macCleanupHistory")
                    busy = false
                }
            }
        } message: { value in
            Text(value == "Empty Trash" ? "All items in Finder’s Trash will be lost. This cannot be undone." : "Delete the local Time Machine restore point dated \(value)? This cannot be undone.")
        }
    }

    nonisolated static func snapshotDate(_ line: String) -> String? {
        guard line.range(of: #"^com\.apple\.TimeMachine\.[0-9]{4}-[0-9]{2}-[0-9]{2}-[0-9]{6}\.local$"#, options: .regularExpression) != nil else { return nil }
        return String(line.dropLast(6).suffix(17))
    }

    nonisolated private static func perform(_ value: String) -> String {
        if value == "Empty Trash" {
            return command("/usr/bin/osascript", ["-e", "tell application id \"com.apple.finder\" to empty trash"])
        }
        guard snapshotDate("com.apple.TimeMachine.\(value).local") == value else { return "Invalid snapshot" }
        return command("/usr/bin/osascript", ["-e", "do shell script \"/usr/bin/tmutil deletelocalsnapshots \(value)\" with administrator privileges"])
    }

    nonisolated private static func command(_ path: String, _ arguments: [String]) -> String {
        let task = Process()
        task.executableURL = URL(fileURLWithPath: path)
        task.arguments = arguments
        let pipe = Pipe()
        task.standardOutput = pipe
        task.standardError = pipe
        do {
            try task.run()
            let output = String(decoding: pipe.fileHandleForReading.readDataToEndOfFile(), as: UTF8.self)
            task.waitUntilExit()
            if task.terminationStatus != 0 { return "Failed · " + output }
            return output.isEmpty ? "Completed" : output
        } catch { return error.localizedDescription }
    }

    nonisolated static func remove(_ item: MacCandidate, home: URL, permanent: Bool) throws -> String {
        let fm = FileManager.default
        let path = item.id
        guard item.url.resolvingSymlinksInPath().path == path,
              let attrs = try? fm.attributesOfItem(atPath: path),
              (attrs[.systemFileNumber] as? NSNumber)?.uint64Value == item.inode,
              (attrs[.systemNumber] as? NSNumber)?.int32Value == item.device,
              attrs[.modificationDate] as? Date == item.modified else { return "Skipped · changed" }
        let codex = item.group == CodexRelease.group
        let fd = codex ? CodexRelease.lock(item.url) : -1
        defer { if fd >= 0 { close(fd) } }
        if codex && (fd < 0 || !CodexRelease.eligible(item.url)) {
            return "Skipped · Codex version active, updating or in use"
        }
        if path.hasPrefix(home.path + "/") {
            if permanent {
                try fm.removeItem(at: item.url)
                return "Deleted permanently"
            }
        } else {
            guard ["/Library/Caches/", "/Library/Logs/", "/private/var/log/", "/private/var/db/"].contains(where: path.hasPrefix),
                  attrs[.type] as? FileAttributeType == .typeRegular else { return "Skipped · protected" }
            if !fm.isWritableFile(atPath: item.url.deletingLastPathComponent().path) {
                let script = """
                on run argv
                    set targetFile to POSIX file (item 1 of argv) as alias
                    tell application id "com.apple.finder" to delete targetFile
                end run
                """
                let result = command("/usr/bin/osascript", ["-e", script, "--", path])
                guard !fm.fileExists(atPath: path) else { return "Skipped · " + result }
                return "Moved to Trash"
            }
        }
        try fm.trashItem(at: item.url, resultingItemURL: nil)
        return "Moved to Trash"
    }

    private var chosen: [MacCandidate] {
        inventory.items.filter { selected.contains($0.id) && !excluded.contains($0.id) && !$0.busy(running) }
    }

    private func liveApps() -> Set<String> {
        Set(NSWorkspace.shared.runningApplications.compactMap(\.bundleIdentifier))
    }

    private func scan(_ pending: [MacCandidate] = []) async {
        busy = true
        status = pending.isEmpty ? "Scanning…" : "Checking selected items again…"
        let home = FileManager.default.homeDirectoryForCurrentUser.resolvingSymlinksInPath()
        var fresh = await Task.detached { MacInventory.scan(home: home) }.value
        var moved = Set<String>()
        let byPath = Dictionary(uniqueKeysWithValues: fresh.items.map { ($0.id, $0) })
        for item in pending {
            var outcome = "Skipped · changed, excluded or in use"
            if byPath[item.id] == item, !excluded.contains(item.id), !item.busy(liveApps()) {
                do {
                    let direct = permanent
                    outcome = try await Task.detached {
                        try Self.remove(item, home: home, permanent: direct)
                    }.value
                    if outcome == "Moved to Trash" || outcome == "Deleted permanently" { moved.insert(item.id) }
                } catch { outcome = error.localizedDescription }
            }
            history.insert("\(Date().formatted()) · \(outcome)\n\(item.id)", at: 0)
        }
        history = Array(history.prefix(500))
        UserDefaults.standard.set(history, forKey: "macCleanupHistory")
        fresh.items.removeAll { moved.contains($0.id) }
        inventory = fresh
        running = liveApps()
        selected = Set(fresh.items.filter { pending.isEmpty && !$0.review && !$0.busy(running) }.map(\.id)).subtracting(excluded)
        status = pending.isEmpty ? "\(fresh.items.count) items found" : "\(moved.count) removed · \(pending.count - moved.count) skipped or failed"
        busy = false
    }

    var body: some View {
        VStack(alignment: .leading, spacing: 12) {
            HStack {
                Text("Mac cleanup").font(.title2.bold())
                Spacer()
                Picker("", selection: $page) {
                    Text("Review").tag(0)
                    Text("Exclusions").tag(1)
                    Text("History").tag(2)
                    Text("System").tag(3)
                }.pickerStyle(.segmented).fixedSize()
            }
            Text(status).foregroundStyle(.secondary)
            if page == 0 {
                if permanent { Text("Permanent deletion is enabled for user files. Change this in System.").foregroundStyle(.red) }
                Text("Quit running apps to select their caches. Review possible leftovers carefully. An app may still be installed.")
                List {
                    ForEach(Array(Set(inventory.items.map(\.group))).sorted(), id: \.self) { group in
                        Section(group) {
                            ForEach(inventory.items.filter { $0.group == group && !excluded.contains($0.id) }) { item in
                                row(item)
                            }
                        }
                    }
                }
                HStack {
                    Button("Rescan") { Task { await scan() } }
                    Button("Clear selection") { selected.removeAll() }
                    Spacer()
                    Text("\(chosen.count) selected · \(chosen.reduce(0) { $0 + $1.bytes }.formatted(.byteCount(style: .file)))")
                    Button("Review selection…") { confirming = true }.disabled(chosen.isEmpty)
                }
            } else if page == 3 {
                systemActions
            } else if page == 1 {
                List(excluded.sorted(), id: \.self) { path in
                    HStack {
                        Text(path)
                        Spacer()
                        Button("Include") { exclude(path, false) }
                    }
                }
            } else {
                List(history.indices, id: \.self) { Text(history[$0]).textSelection(.enabled) }
                Button("Clear history") {
                    history.removeAll()
                    UserDefaults.standard.removeObject(forKey: "macCleanupHistory")
                }
            }
            HStack {
                if busy { ProgressView().controlSize(.small) }
                if !inventory.denied.isEmpty {
                    Text("\(inventory.denied.count) locations inaccessible").help(inventory.denied.sorted().joined(separator: "\n"))
                    Button("Full Disk Access…") {
                        NSWorkspace.shared.open(URL(string: "x-apple.systempreferences:com.apple.preference.security?Privacy_AllFiles")!)
                    }
                }
                Spacer()
                Button("Done") { dismiss() }.keyboardShortcut(.cancelAction)
            }
        }
        .padding(20).frame(width: 780, height: 580)
        .disabled(busy).interactiveDismissDisabled(busy)
        .task { await scan() }
        .sheet(isPresented: $confirming) {
            VStack(alignment: .leading) {
                Text(permanent ? "Permanently delete selected user files?" : "Move \(chosen.count) items to Trash?").font(.headline)
                Text(permanent ? "User files cannot be recovered. System files go to Trash and may require Finder authorization." : "Apps may need to download data again. System files may require Finder authorization.")
                List(chosen) { Text($0.id).textSelection(.enabled) }
                HStack {
                    Spacer()
                    Button("Cancel") { confirming = false }.keyboardShortcut(.cancelAction)
                    Button(permanent ? "Delete user files permanently" : "Move to Trash", role: .destructive) {
                        let pending = chosen
                        confirming = false
                        Task { await scan(pending) }
                    }
                }
            }.padding().frame(width: 650, height: 420)
        }
    }

    private func exclude(_ path: String, _ value: Bool) {
        selected.remove(path)
        if value { excluded.insert(path) } else { excluded.remove(path) }
        UserDefaults.standard.set(Array(excluded), forKey: "macCleanupExcluded")
    }

    private func row(_ item: MacCandidate) -> some View {
        HStack {
            Toggle(isOn: Binding(get: { selected.contains(item.id) }, set: { on in
                if on { selected.insert(item.id) } else { selected.remove(item.id) }
            })) {
                VStack(alignment: .leading) {
                    if item.group == CodexRelease.group {
                        Text(item.url.deletingLastPathComponent().deletingLastPathComponent().lastPathComponent + " · " + item.url.lastPathComponent)
                        Text("Removing this copy may prevent rollback.").font(.caption)
                    } else {
                        Text(item.url.lastPathComponent)
                    }
                    Text(item.id).font(.caption).foregroundStyle(.secondary).lineLimit(1).truncationMode(.middle)
                }
            }.disabled(item.busy(running)).help(item.id)
            Spacer()
            Text(item.busy(running) ? "Running" : item.review ? "Review" : "Cache").foregroundStyle(.secondary)
            Text(item.bytes.formatted(.byteCount(style: .file))).monospacedDigit()
            Button("Reveal") { NSWorkspace.shared.activateFileViewerSelecting([item.url]) }
            Button("Exclude") { exclude(item.id, true) }
        }.buttonStyle(.borderless)
    }
}
