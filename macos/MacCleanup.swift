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
    var id: String { url.path }

    func busy(_ apps: Set<String>) -> Bool {
        guard let owner else { return false }
        return apps.contains { $0 == owner || $0.hasPrefix(owner + ".") }
    }
}

struct MacInventory: Sendable {
    var items = [MacCandidate]()
    var denied = Set<String>()

    static func scan(home: URL, system: Bool = true) -> Self {
        var result = Self()
        let fm = FileManager.default
        let library = home.appendingPathComponent("Library")
        let caches = library.appendingPathComponent("Caches")
        let support = library.appendingPathComponent("Application Support")
        let cutoff = Date().addingTimeInterval(-14 * 86400)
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
            var size = 0
            if oldFile {
                size = (attr[.size] as? NSNumber)?.intValue ?? 0
            } else {
                var failed = false
                guard let files = fm.enumerator(at: url, includingPropertiesForKeys: [.fileAllocatedSizeKey, .isRegularFileKey, .isSymbolicLinkKey, .isMountTriggerKey], errorHandler: { _, _ in failed = true; return false }) else { return }
                for case let file as URL in files {
                    guard let info = try? file.resourceValues(forKeys: [.fileAllocatedSizeKey, .isRegularFileKey, .isSymbolicLinkKey, .isMountTriggerKey]),
                          info.isMountTrigger != true else { failed = true; break }
                    if info.isSymbolicLink != true && info.isRegularFile == true { size += info.fileAllocatedSize ?? 0 }
                }
                if failed { result.denied.insert(url.path); return }
            }
            guard size > 0 else { return }
            result.items.append(MacCandidate(url: url, group: group, owner: owner, review: review,
                inode: inode.uint64Value, device: device.int32Value, modified: modified, bytes: size))
        }
        let browsers = ["Google/Chrome":"com.google.Chrome", "BraveSoftware/Brave-Browser":"com.brave.Browser",
                        "Microsoft Edge":"com.microsoft.edgemac", "Arc":"company.thebrowser.Browser",
                        "Chromium":"org.chromium.Chromium", "Vivaldi":"com.vivaldi.Vivaldi"]
        for (folder, owner) in browsers {
            for root in [caches, support] {
                for profile in children(root.appendingPathComponent(folder)) where profile.lastPathComponent == "Default" || profile.lastPathComponent.hasPrefix("Profile ") {
                    for leaf in ["Cache", "Code Cache", "GPUCache", "DawnCache", "image_cache"] {
                        add(profile.appendingPathComponent(leaf), "Browsers", owner)
                    }
                }
            }
        }
        for profile in children(caches.appendingPathComponent("Firefox/Profiles")) {
            add(profile.appendingPathComponent("cache2"), "Browsers", "org.mozilla.firefox")
        }
        add(library.appendingPathComponent("Containers/com.apple.Safari/Data/Library/Caches/com.apple.Safari"), "Browsers", "com.apple.Safari")
        let apps = [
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
        let known = Set(apps.map { $0.1 } + Array(browsers.values) + ["org.mozilla.firefox", "org.cocoapods.CocoaPods"])
        for dir in children(caches) where dir.lastPathComponent != "org.swift.swiftpm" {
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
        if system { logs.append(URL(fileURLWithPath: "/Library/Logs")) }
        for root in logs {
            let entries = children(root)
            for file in entries + entries.filter({ $0.hasDirectoryPath }).flatMap(children) where ["log","ips","crash","spin"].contains(file.pathExtension.lowercased()) {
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

    private var systemActions: some View {
        List {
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
        for item in pending {
            var outcome = "Skipped · changed, excluded or in use"
            if fresh.items.contains(item), !excluded.contains(item.id), !item.busy(liveApps()),
               item.url.resolvingSymlinksInPath().path == item.id,
               let attrs = try? FileManager.default.attributesOfItem(atPath: item.id),
               (attrs[.systemFileNumber] as? NSNumber)?.uint64Value == item.inode,
               (attrs[.systemNumber] as? NSNumber)?.int32Value == item.device,
               attrs[.modificationDate] as? Date == item.modified {
                do {
                    try FileManager.default.trashItem(at: item.url, resultingItemURL: nil)
                    moved.insert(item.id)
                    outcome = "Moved to Trash"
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
        status = pending.isEmpty ? "\(fresh.items.count) items found" : "\(moved.count) moved to Trash · \(pending.count - moved.count) skipped or failed"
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
                Text("Move \(chosen.count) items to Trash?").font(.headline)
                Text("Apps may need to download data again. Space is freed when you empty the Trash.")
                List(chosen) { Text($0.id).textSelection(.enabled) }
                HStack {
                    Spacer()
                    Button("Cancel") { confirming = false }.keyboardShortcut(.cancelAction)
                    Button("Move to Trash", role: .destructive) {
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
                    Text(item.url.lastPathComponent)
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
