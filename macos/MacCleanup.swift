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
    var removal: MacRemoval = .standard
    var id: String { url.path }

    func actionTitle(permanent: Bool) -> String {
        switch removal {
        case .evict: return "Remove download only · Keep in iCloud"
        case .truncate: return "Permanently empty log · Keep the file"
        case .trashOnly: return "Move to Trash"
        case .standard:
            return permanent && id.hasPrefix(FileManager.default.homeDirectoryForCurrentUser.path + "/") ? "Delete permanently" : "Move to Trash"
        }
    }

    func busy(_ apps: Set<String>) -> Bool {
        guard let owner else { return false }
        return apps.contains { $0 == owner || $0.hasPrefix(owner + ".") || owner.hasPrefix($0 + ".") }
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
    var protectedAccess: Bool?
    var managed = [String: Int]()

    static func scan(home: URL, system: Bool = true, now: Date = Date(), excluded: Set<String> = [], includeCloud: Bool = false) -> Self {
        var result = Self()
        if system { result.protectedAccess = MacSafety.canReadProtectedData() }
        let exclusions = MacExclusions(paths: excluded)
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
            guard valid(url), !excluded.contains(url.path) else { return [] }
            do { return try fm.contentsOfDirectory(at: url, includingPropertiesForKeys: nil, options: .skipsHiddenFiles).map { url.appendingPathComponent($0.lastPathComponent, isDirectory: $0.hasDirectoryPath) } }
            catch {
                if (error as NSError).code != NSFileReadNoSuchFileError { result.denied.insert(url.path) }
                return []
            }
        }
        func add(_ url: URL, _ group: String, _ owner: String? = nil, review: Bool = false, oldFile: Bool = false, removal: MacRemoval = .standard, recentFile: Bool = false) {
            guard !exclusions.covers(url.path), !MacSafety.protectedBundle(owner ?? ""),
                  valid(url), let attr = try? fm.attributesOfItem(atPath: url.path),
                  attr[.type] as? FileAttributeType == (oldFile || recentFile ? .typeRegular : .typeDirectory),
                  let modified = attr[.modificationDate] as? Date,
                  let inode = attr[.systemFileNumber] as? NSNumber,
                  let device = attr[.systemNumber] as? NSNumber else { return }
            if oldFile && max(modified, attr[.creationDate] as? Date ?? modified) >= cutoff { return }
            if group == "Installers older than 14 days",
               let lastUse = try? url.resourceValues(forKeys: [.contentAccessDateKey]).contentAccessDate, lastUse >= cutoff { return }
            if removal != .evict, (try? url.resourceValues(forKeys: [.isUbiquitousItemKey]).isUbiquitousItem) == true { return }
            guard seen.insert(url.path).inserted, MacSafety.permitted(url, home: home) else { return }
            var fingerprint = 0
            var size = 0
            if oldFile || recentFile {
                size = (attr[.size] as? NSNumber)?.intValue ?? 0
            } else {
                do {
                    guard let contents = try MacSafety.measure(url, exclusions: exclusions) else { return }
                    size = contents.bytes
                    fingerprint = contents.fingerprint
                } catch { result.denied.insert(url.path); return }
            }
            guard size > 0 else { return }
            result.items.append(MacCandidate(url: url, group: group, owner: owner, review: review,
                inode: inode.uint64Value, device: device.int32Value, modified: modified, bytes: size, fingerprint: fingerprint, removal: removal))
        }
        let rules = MacRules(home: home, system: system, now: now)
        func offer(_ url: URL, _ group: String, _ owner: String?, _ file: Bool, _ action: MacRemoval) {
            add(url, group, owner, review: true, removal: action, recentFile: file)
        }
        let services = rules.services(children, offer)
        let browsers = ["BrowserOS":"org.browseros.browseros", "Helium":"net.imput.helium",
                        "Dia":"company.thebrowser.dia", "Google/Chrome Dev":"com.google.Chrome.dev",
                        "Microsoft Edge Canary":"com.microsoft.edgemac.Canary", "Microsoft Edge Dev":"com.microsoft.edgemac.Dev",
                        "BraveSoftware/Brave-Browser-Nightly":"com.brave.Browser.nightly",
                        "Opera Software/com.operasoftware.OperaGX":"com.operasoftware.OperaGX","Google/Chrome":"com.google.Chrome", "BraveSoftware/Brave-Browser":"com.brave.Browser",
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
                    offer(profile.appendingPathComponent("Service Worker/CacheStorage"), "Offline website data", owner, false, .trashOnly)
                    for leaf in ["Cache", "Code Cache", "GPUCache", "DawnCache", "DawnWebGPUCache", "GPUPersistentCache", "image_cache", "GrShaderCache", "GraphiteDawnCache", "DawnGraphiteCache"] {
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
            ("t3code-v2", "com.t3tools.t3code", "Developer tools"),
            ("T3 Code", "com.t3tools.t3code", "Developer tools"),
            ("Code - Insiders", "com.microsoft.VSCodeInsiders", "Developer tools"),
            ("Zed", "dev.zed.Zed", "Developer tools"),
            ("OpenCode", "ai.opencode.desktop", "AI tools"),
            ("Linear", "com.linear", "Applications"),
            ("Raycast", "com.raycast.macos", "Applications"),
            ("VSCodium", "com.vscodium", "Developer tools"),
            ("Teams", "com.microsoft.teams", "Messaging"),
            ("Viber", "com.viber.osx", "Messaging"),
            ("DiscordCanary", "com.hnc.DiscordCanary", "Messaging"),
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
            for dir in children(root) where dir.lastPathComponent != "com.apple.wallpaper.caches" {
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
            guard !services.contains(where: { $0 == id || $0.hasPrefix(id + ".") }) else { continue }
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
            let installed = NSWorkspace.shared.urlForApplication(withBundleIdentifier: id) != nil ||
                services.contains { $0 == id || $0.hasPrefix(id + ".") }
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
        rules.installersAndAttachments(children, offer)
        for folder in ["Desktop", "Downloads"] {
            for file in children(home.appendingPathComponent(folder)) where ["dmg","pkg","mpkg"].contains(file.pathExtension.lowercased()) {
                add(file, "Installers older than 14 days", review: true, oldFile: true)
            }
        }
        rules.applications(children, offer)
        rules.developer(children, offer)
        rules.wallpapers(children, offer)
        rules.logsAndTemp(children, offer)
        if includeCloud { rules.cloud(children, offer) }
        let allPaths = Set(result.items.map(\.id))
        result.items.removeAll { item in
            var ancestor = item.url.deletingLastPathComponent()
            while ancestor.path.count > 1 {
                if allPaths.contains(ancestor.path) { return true }
                ancestor.deleteLastPathComponent()
            }
            return false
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
    @State private var action: MacMaintenance.Operation?
    @State private var includeCloud = false
    @State private var query = ""
    @State private var pattern = ""
    @State private var reopen = Set<URL>()
    @State private var quitting: NSRunningApplication?
    @State private var force = false
    @State private var accessDetails = false
    @State private var systemMessage = ""

    @AppStorage("macCleanupPermanent") private var permanent = false

    private var systemActions: some View {
        List {
            Section("Removal method") {
                Toggle("Permanently delete selected user files", isOn: $permanent)
                Text("System files and sensitive selections always go to Trash. The confirmation shows each action. Developer cleanup in the main window deletes directly.")
            }
            Section("Manage separately") {
                Button("Open macOS storage settings") {
                    NSWorkspace.shared.open(URL(string: "x-apple.systempreferences:com.apple.settings.Storage")!)
                }
                Text("Active installation data and backups stay with macOS. These estimates are excluded from cleanup totals.")
                Button("Measure managed storage") {
                    Task {
                        busy = true
                        inventory.managed = await Task.detached {
                            MacMaintenance.managedSizes(home: FileManager.default.homeDirectoryForCurrentUser)
                        }.value
                        busy = false
                    }
                }
                ForEach(inventory.managed.keys.sorted(), id: \.self) { key in
                    LabeledContent(key, value: (inventory.managed[key] ?? 0).formatted(.byteCount(style: .file)))
                }
            }
            Section("iCloud Drive") {
                Text("Review downloaded files that have finished syncing. Removing a local download keeps the iCloud copy.")
                Button(includeCloud ? "Stop scanning iCloud Drive" : "Scan iCloud Drive downloads") {
                    includeCloud.toggle()
                    page = 0
                    Task { await scan() }
                }
            }
            Section("Xcode simulators") {
                Button("Review runtimes unused for 60 days…") { simulatorPreview(true) }
                Button("Review unavailable simulators…") { simulatorPreview(false) }

            }
            Section("Unified logs") {
                Text("Erases stored diagnostic history for all users. Requires administrator authorization.")
                Button("Erase unified logs…", role: .destructive) { action = .unifiedLogs }
            }
            Section("Trash") {
                Text("Emptying Finder’s Trash permanently deletes all trashed files, including those on connected volumes.")
                Button("Empty Trash…", role: .destructive) { action = .emptyTrash }
            }
            Section("Local Time Machine snapshots") {
                Text("Removing a snapshot permanently removes that local restore point. Backup disks are unaffected.")
                ForEach(snapshots, id: \.self) { date in
                    HStack {
                        Text(date)
                        Spacer()
                        Button("Remove…", role: .destructive) { action = .snapshot(date) }
                    }
                }
                Button("List snapshots") {
                    Task {
                        busy = true
                        let output = await Task.detached { MacMaintenance.command("/usr/bin/tmutil", ["listlocalsnapshots", "/"]) }.value
                        snapshots = output.components(separatedBy: .newlines).compactMap(Self.snapshotDate)
                        systemMessage = output
                        busy = false
                    }
                }
            }
            Text(systemMessage).textSelection(.enabled)
        }
        .buttonStyle(.borderless)
        .alert(item: $action) { operation in
            Alert(title: Text(operation.title + "?"), message: Text(operation.warning),
                  primaryButton: .destructive(Text("Remove permanently")) {
                Task {
                    busy = true
                    let result = await Task.detached { MacMaintenance.perform(operation) }.value
                    systemMessage = result
                    snapshots = []
                    history.insert("\(Date().formatted()) · \(operation.title) · \(result)", at: 0)
                    saveHistory()
                    busy = false
                }
            }, secondaryButton: .cancel())
        }
    }

    private func simulatorPreview(_ runtimes: Bool) {
        Task {
            busy = true
            let preview = await Task.detached { MacMaintenance.simulatorPreview(runtimes: runtimes) }.value
            systemMessage = preview
            if MacMaintenance.canRemove(preview) {
                action = runtimes ? .runtimes(preview) : .unavailable(preview)
            }
            busy = false
        }
    }

    private func saveHistory() {
        history = Array(history.prefix(500))
        UserDefaults.standard.set(history, forKey: "macCleanupHistory")
    }

    nonisolated static func snapshotDate(_ line: String) -> String? {
        guard line.range(of: #"^com\.apple\.TimeMachine\.[0-9]{4}-[0-9]{2}-[0-9]{2}-[0-9]{6}\.local$"#, options: .regularExpression) != nil else { return nil }
        return String(line.dropLast(6).suffix(17))
    }

    nonisolated static func remove(_ item: MacCandidate, home: URL, permanent: Bool, excluded: Set<String> = []) throws -> String {
        let fm = FileManager.default
        let path = item.id
        let exclusions = MacExclusions(paths: excluded)
        guard !exclusions.covers(path), MacSafety.permitted(item.url, home: home),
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
        if attrs[.type] as? FileAttributeType == .typeDirectory {
            guard let contents = try MacSafety.measure(item.url, exclusions: exclusions),
                  contents.bytes == item.bytes, contents.fingerprint == item.fingerprint else { return "Skipped · contents changed" }
        }
        if let owner = item.owner, item.busy(Set(NSWorkspace.shared.runningApplications.compactMap(\.bundleIdentifier))) {
            return "Skipped · " + owner + " is running"
        }
        if item.removal == .evict {
            guard path.hasPrefix(home.path + "/Library/Mobile Documents/com~apple~CloudDocs/"),
                  MacRules.canEvict(item.url) else { return "Skipped · iCloud sync changed" }
            try fm.evictUbiquitousItem(at: item.url)
            return "Removed local download"
        }
        if item.removal == .truncate {
            guard path.hasPrefix(home.path + "/Library/Logs/"), item.url.pathExtension.lowercased() == "log" else { return "Skipped · protected" }
            let handle = open(path, O_WRONLY | O_NOFOLLOW | O_NONBLOCK)
            guard handle >= 0 else { throw POSIXError(.EACCES) }
            defer { close(handle) }
            var st = stat()
            guard fstat(handle, &st) == 0, st.st_ino == item.inode, st.st_dev == item.device,
                  st.st_nlink == 1, st.st_uid == getuid(), st.st_size == item.bytes,
                  st.st_mode & S_IFMT == S_IFREG, st.st_size >= 100 * 1024 * 1024 else { return "Skipped · log changed" }
            guard ftruncate(handle, 0) == 0 else { throw POSIXError(.EIO) }
            return "Emptied log"
        }
        if path.hasPrefix(home.path + "/") {
            guard !path.hasPrefix(home.path + "/Library/Mobile Documents/"),
                  !path.hasPrefix(home.path + "/Library/CloudStorage/") else { return "Skipped · cloud file" }
            if permanent && item.removal == .standard {
                try fm.removeItem(at: item.url)
                return "Deleted permanently"
            }
        } else {
            let systemRoots = ["/Library/Caches/", "/Library/Logs/", "/var/log/",
                "/var/db/DiagnosticPipeline/", "/var/db/powerlog/", "/var/db/reportmemoryexception/",
                "/Library/LaunchAgents/", "/Library/LaunchDaemons/", "/Library/Application Support/com.apple.idleassetsd/Customer/",
                "/tmp/", "/var/tmp/", fm.temporaryDirectory.resolvingSymlinksInPath().path + "/"]
            let simulator = path.hasPrefix("/Library/Developer/CoreSimulator/Caches/dyld/") && item.removal == .trashOnly
            let installer = path.hasPrefix("/Applications/") && item.url.deletingLastPathComponent().path == "/Applications" &&
                ["app", "pkg"].contains(item.url.pathExtension) && item.removal == .trashOnly
            let xcodeTemp = item.group == "Xcode temporary files" && item.removal == .trashOnly &&
                ["/tmp/", "/var/tmp/", fm.temporaryDirectory.resolvingSymlinksInPath().path + "/"].contains(where: path.hasPrefix)
            guard installer || simulator || xcodeTemp || (systemRoots.contains(where: path.hasPrefix) &&
                  attrs[.type] as? FileAttributeType == .typeRegular) else { return "Skipped · protected" }
            if installer || !fm.isWritableFile(atPath: item.url.deletingLastPathComponent().path) ||
                (attrs[.ownerAccountID] as? NSNumber)?.uint32Value != getuid() {
                let script = """
                on run argv
                    set targetFile to POSIX file (item 1 of argv) as alias
                    tell application id "com.apple.finder" to delete targetFile
                end run
                """
                let result = MacMaintenance.command("/usr/bin/osascript", ["-e", script, "--", path])
                guard !result.hasPrefix("Failed"), !fm.fileExists(atPath: path) else { return "Skipped · " + result }
                return "Moved to Trash"
            }
        }
        try fm.trashItem(at: item.url, resultingItemURL: nil)
        return "Moved to Trash"
    }

    private func app(for item: MacCandidate) -> NSRunningApplication? {
        NSWorkspace.shared.runningApplications.first {
            guard let id = $0.bundleIdentifier, $0.activationPolicy == .regular,
                  $0.processIdentifier != getpid(), id != "com.apple.finder", $0.bundleURL != nil else { return false }
            guard item.busy([id]) else { return false }
            return !id.hasPrefix("com.apple.") || ["com.apple.Safari", "com.apple.mail", "com.apple.dt.Xcode",
                "com.apple.iphonesimulator", "com.apple.MobileSMS", "com.apple.Maps", "com.apple.Music",
                "com.apple.Photos", "com.apple.AppStore", "com.apple.dt.Instruments"].contains(id)
        }
    }

    private func quit(_ app: NSRunningApplication, forceQuit: Bool) async {
        guard let url = app.bundleURL, !app.isTerminated else { return }
        busy = true
        status = "Waiting for " + (app.localizedName ?? "app") + " to quit…"
        if forceQuit { app.forceTerminate() } else { app.terminate() }
        for _ in 0..<80 {
            if app.isTerminated { break }
            try? await Task.sleep(for: .milliseconds(125))
        }
        guard app.isTerminated else {
            busy = false
            status = "App still running. Save your changes and try again."
            if !forceQuit { quitting = app; force = true }
            return
        }
        reopen.insert(url)
        await scan()
    }

    private func reopenApps() {
        for url in reopen {
            let config = NSWorkspace.OpenConfiguration()
            config.activates = false
            NSWorkspace.shared.openApplication(at: url, configuration: config) { _, error in
                if let error { Task { @MainActor in status = error.localizedDescription } }
            }
        }
        reopen.removeAll()
    }

    private var visible: [MacCandidate] {
        inventory.items.filter { item in
            !excluded.contains(item.id) && (query.isEmpty || item.id.localizedCaseInsensitiveContains(query) ||
                item.group.localizedCaseInsensitiveContains(query))
        }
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
        let rules = excluded
        let cloud = includeCloud
        var fresh = await Task.detached {
            MacInventory.scan(home: home, excluded: rules, includeCloud: cloud)
        }.value
        var openPaths = pending.isEmpty ? nil : await Task.detached { MacSafety.openFiles() }.value
        var lastCheck = ContinuousClock.now
        let before = try? home.resourceValues(forKeys: [.volumeAvailableCapacityKey]).volumeAvailableCapacity
        var moved = Set<String>()
        let byPath = Dictionary(uniqueKeysWithValues: fresh.items.map { ($0.id, $0) })
        for item in pending {
            if lastCheck.duration(to: .now) > .seconds(3) {
                openPaths = await Task.detached { MacSafety.openFiles() }.value
                lastCheck = .now
            }
            var outcome = "Skipped · changed, excluded or in use"
            let projectInUse = item.group == "Old project output" && (openPaths.map {
                MacSafety.inUse(item.url.deletingLastPathComponent().path, paths: $0)
            } ?? true)
            if !projectInUse, byPath[item.id] == item, !excluded.contains(item.id), !item.busy(liveApps()),
               let openPaths, item.removal == .truncate || !MacSafety.inUse(item.id, paths: openPaths) {
                do {
                    let direct = permanent
                    outcome = try await Task.detached {
                        try Self.remove(item, home: home, permanent: direct, excluded: rules)
                    }.value
                    if ["Moved to Trash", "Deleted permanently", "Emptied log", "Removed local download"].contains(outcome) { moved.insert(item.id) }
                } catch { outcome = error.localizedDescription }
            }
            history.insert("\(Date().formatted()) · \(outcome)\n\(item.id)", at: 0)
        }
        saveHistory()
        fresh.items.removeAll { moved.contains($0.id) }
        inventory = fresh
        running = liveApps()
        selected = Set(fresh.items.filter { pending.isEmpty && !$0.review && !$0.busy(running) }.map(\.id)).subtracting(excluded)
        status = pending.isEmpty ? "\(fresh.items.count) items found" : "\(moved.count) removed · \(pending.count - moved.count) skipped or failed"
        if pending.isEmpty {
            let held = fresh.items.filter { $0.busy(running) }
            if !held.isEmpty {
                status += " · " + held.reduce(0) { $0 + $1.bytes }.formatted(.byteCount(style: .file)) + " in use"
            }
        } else {
            if openPaths == nil { status = "Skipped cleanup because open files couldn’t be checked." }
            if let before, let after = try? home.resourceValues(forKeys: [.volumeAvailableCapacityKey]).volumeAvailableCapacity, after > before {
                status += " · Free space increased by " + (after - before).formatted(.byteCount(style: .file))
            }
            reopenApps()
            if moved.count != pending.count { page = 2 }
        }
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
                HStack {
                    TextField("Filter by path or category", text: $query).textFieldStyle(.roundedBorder)
                    Button("Select visible caches") {
                        selected.formUnion(visible.filter { !$0.review && !$0.busy(running) }.map(\.id))
                    }
                }
                Text("Review items start unchecked. Apps you quit here reopen after cleanup or when you close this sheet.").font(.callout)
                List {
                    let groups = Dictionary(grouping: visible, by: \.group)
                    if groups.isEmpty && !busy { Text(query.isEmpty ? "No cleanup items found" : "No matching items").foregroundStyle(.secondary) }
                    ForEach(groups.keys.sorted(), id: \.self) { group in
                        let items = groups[group] ?? []
                        Section {
                            ForEach(items) { item in
                                row(item)
                            }
                        } header: {
                            HStack {
                                Text(group).textCase(nil)
                                if let note = Self.reviewNotes[group] {
                                    Image(systemName: "info.circle").help(note).accessibilityLabel(note)
                                }
                                Spacer()
                                Text(items.reduce(0) { $0 + $1.bytes }.formatted(.byteCount(style: .file)))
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
                HStack {
                    Button("Add file or folder…") {
                        let panel = NSOpenPanel()
                        panel.canChooseDirectories = true
                        panel.allowsMultipleSelection = true
                        panel.showsHiddenFiles = true
                        if panel.runModal() == .OK {
                            for url in panel.urls { exclude(url.resolvingSymlinksInPath().path, true) }
                            Task { await scan() }
                        }
                    }
                    TextField("Absolute path or pattern, e.g. ~/Library/Caches/com.example.*", text: $pattern)
                    Button("Add") {
                        exclude(((pattern as NSString).expandingTildeInPath as NSString).standardizingPath, true)
                        pattern = ""
                        Task { await scan() }
                    }.disabled(!pattern.hasPrefix("/") && !pattern.hasPrefix("~/"))
                }
                List(excluded.sorted(), id: \.self) { path in
                    HStack {
                        Text(path)
                        Spacer()
                        Button("Include") { exclude(path, false); Task { await scan() } }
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
                if !inventory.denied.isEmpty || inventory.protectedAccess == false {
                    Button("\(inventory.denied.count) inaccessible · Details") { accessDetails = true }
                        .popover(isPresented: $accessDetails) {
                            VStack(alignment: .leading) {
                                Text(inventory.protectedAccess == true ? "Protected data probe succeeded" : "Full Disk Access could not be verified")
                                Text("Rescan after changing permissions. Some locations may still require an administrator.")
                                ScrollView { Text(inventory.denied.sorted().joined(separator: "\n")).textSelection(.enabled) }
                            }.padding().frame(width: 440, height: 240)
                        }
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
        .onDisappear { reopenApps() }
        .onReceive(NSWorkspace.shared.notificationCenter.publisher(for: NSWorkspace.didLaunchApplicationNotification)) { _ in
            running = liveApps()
            selected.subtract(inventory.items.filter { $0.busy(running) }.map(\.id))
        }
        .onReceive(NSWorkspace.shared.notificationCenter.publisher(for: NSWorkspace.didTerminateApplicationNotification)) { _ in running = liveApps() }
        .alert(force ? "Force quit this app?" : "Quit this app and rescan?", isPresented: Binding(
            get: { quitting != nil }, set: { if !$0 { quitting = nil } }), presenting: quitting) { app in
            Button("Cancel", role: .cancel) {}
            Button(force ? "Force quit" : "Quit and rescan", role: .destructive) {
                let forced = force
                Task { await quit(app, forceQuit: forced) }
            }
        } message: { app in
            Text((app.localizedName ?? "This app") + (force ? " may lose unsaved changes." : " will reopen after cleanup. Save your work first."))
        }
        .sheet(isPresented: $confirming) {
            VStack(alignment: .leading) {
                Text("Review \(chosen.count) selected items").font(.headline)
                Text("Apps may need to download data again. Finder may request permission for system files.")
                List(chosen) { item in
                    VStack(alignment: .leading) {
                        Text(item.actionTitle(permanent: permanent)).font(.headline)
                        Text(item.id).textSelection(.enabled)
                    }
                }
                HStack {
                    Spacer()
                    Button("Cancel") { confirming = false }.keyboardShortcut(.cancelAction)
                    Button(chosen.contains { $0.removal == .truncate || (permanent && $0.removal == .standard) } ? "Confirm permanent changes" : "Confirm cleanup", role: .destructive) {
                        let pending = chosen
                        confirming = false
                        Task { await scan(pending) }
                    }
                }
            }.padding().frame(width: 650, height: 420)
        }
    }

    private static let reviewNotes = [
        "Old project output": "Check for published or hand-edited files. These folders go to Trash.",
        "Offline website data": "Websites may stop working offline until you download their data again.",
        "Services for missing apps": "Only unloaded launch items pointing to a missing local app are shown.",
        "Opened Mail attachment copies": "Check for edits you made after opening attachments.",
        "Old Instruments recordings": "Save a copy before removing recordings you still need.",
        "Possible leftovers": "An unregistered app or an app on another drive may still need these files.",
        "Possible leftover settings": "Removing preferences can reset an app’s settings.",
        "Android images outside known devices": "Only default local Android device configurations were checked.",
        "Unused aerial videos": "macOS can download these videos again.",
        "iCloud Drive downloads": "Only local downloads are removed. Synced files stay in iCloud.",
        "Large recent logs": "This permanently clears the log contents, including recent diagnostics."
    ]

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
                        if let owner = item.owner, item.url.lastPathComponent != owner {
                            Text(owner + " · " + item.url.lastPathComponent).lineLimit(1).truncationMode(.middle)
                        } else { Text(item.url.lastPathComponent).lineLimit(1).truncationMode(.middle) }
                    }
                    if item.removal == .truncate || item.removal == .evict || (permanent && item.removal == .trashOnly) {
                        Text(item.actionTitle(permanent: permanent)).foregroundStyle(.orange).font(.caption)
                    }
                    Text(item.id).font(.caption).foregroundStyle(.secondary).lineLimit(1).truncationMode(.middle)
                }
            }.disabled(item.busy(running)).help(item.id)
            Spacer()
            if item.busy(running), let owner = app(for: item) {
                Button("Quit " + (owner.localizedName ?? "app") + "…") { force = false; quitting = owner }
            } else {
                Text(item.busy(running) ? "Running" : item.review ? "Review" : "Cache").foregroundStyle(.secondary)
            }
            Text(item.bytes.formatted(.byteCount(style: .file))).monospacedDigit()
            Button("Reveal") { NSWorkspace.shared.activateFileViewerSelecting([item.url]) }
            Button("Exclude") { exclude(item.id, true) }
        }.buttonStyle(.borderless)
    }
}
