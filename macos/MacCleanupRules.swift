import AppKit

struct MacRules {
    let home: URL
    let system: Bool
    let now: Date
    private var library: URL { home.appendingPathComponent("Library") }
    private var support: URL { library.appendingPathComponent("Application Support") }
    private let fm = FileManager.default
    typealias Children = (URL) -> [URL]
    typealias Offer = (URL, String, String?, Bool, MacRemoval) -> Void

    private func old(_ url: URL, days: Int = 14) -> Bool {
        guard let values = try? url.resourceValues(forKeys: [.creationDateKey, .contentModificationDateKey]),
              let created = values.creationDate, let modified = values.contentModificationDate else { return false }
        return max(created, modified) < now.addingTimeInterval(-Double(days) * 86400)
    }

    private func plist(_ file: URL) -> [String: Any]? {
        guard file.resolvingSymlinksInPath().path == file.path,
              let size = try? file.resourceValues(forKeys: [.fileSizeKey]).fileSize, size < 4_000_000,
              let data = try? Data(contentsOf: file) else { return nil }
        return try? PropertyListSerialization.propertyList(from: data, format: nil) as? [String: Any]
    }

    func applications(_ children: Children, _ offer: Offer) {
        let local = ["Cache", "Code Cache", "GPUCache", "DawnCache", "DawnGraphiteCache",
                     "GraphiteDawnCache", "DawnWebGPUCache", "GPUPersistentCache", "ShaderCache", "GrShaderCache"]
        let owners = ["t3code-v2": "com.t3tools.t3code", "T3 Code": "com.t3tools.t3code",
                      "Codex": "com.openai.codex", "Claude": "com.anthropic.claudefordesktop",
                      "Code": "com.microsoft.VSCode", "Cursor": "com.todesktop.230313mzl4w4u92",
                      "Arc": "company.thebrowser.Browser", "Dia": "company.thebrowser.dia",
                      "Slack": "com.tinyspeck.slackmacgap", "discord": "com.hnc.Discord",
                      "Postman": "com.postmanlabs.mac", "Figma": "com.figma.Desktop"]
        let installed = NSWorkspace.shared.runningApplications.compactMap { app -> (String, String)? in
            guard let name = app.localizedName, let id = app.bundleIdentifier else { return nil }
            return (name, id)
        }
        let electron = Dictionary(installed, uniquingKeysWith: { first, _ in first })
        for root in children(support) where root.hasDirectoryPath {
            let name = root.lastPathComponent
            guard !name.lowercased().hasPrefix("com.apple."), !["MobileSync", "CloudDocs"].contains(name), !MacSafety.protectedBundle(name),
                  root.resolvingSymlinksInPath().path == root.path else { continue }
            let owner = owners[name] ?? electron[name] ?? name
            let marked = fm.fileExists(atPath: root.appendingPathComponent("Local State").path) &&
                ["Preferences", "Default/Preferences", "Code Cache", "GPUCache"].contains {
                    fm.fileExists(atPath: root.appendingPathComponent($0).path)
                }
            guard owners[name] != nil || marked else { continue }
            var profiles = [root]
            profiles += children(root).filter { $0.lastPathComponent == "Default" || $0.lastPathComponent.hasPrefix("Profile ") }
            profiles += children(root.appendingPathComponent("Partitions"))
            if name == "Arc" || name == "Dia" {
                profiles += children(root.appendingPathComponent("User Data")).filter { $0.lastPathComponent == "Default" || $0.lastPathComponent.hasPrefix("Profile ") }
            }
            for profile in profiles {
                for leaf in local { offer(profile.appendingPathComponent(leaf), "App and browser caches", owner, false, .standard) }
                offer(profile.appendingPathComponent("Service Worker/CacheStorage"), "Offline website data", owner, false, .trashOnly)
            }
            if ["Code", "Cursor", "Windsurf"].contains(name) {
                for folder in children(root.appendingPathComponent("User/workspaceStorage")) {
                    let metadata = folder.appendingPathComponent("workspace.json")
                    guard old(folder, days: 30), metadata.resolvingSymlinksInPath().path == metadata.path,
                          let data = try? Data(contentsOf: metadata), let dict = try? JSONSerialization.jsonObject(with: data) as? [String: Any],
                          let raw = dict["folder"] as? String, let url = URL(string: raw), url.isFileURL,
                          url.standardizedFileURL.path.hasPrefix(home.path + "/"), !fm.fileExists(atPath: url.path),
                          !url.path.contains("/Library/CloudStorage/"), !url.path.contains("/Mobile Documents/") else { continue }
                    offer(folder, "Missing editor workspaces", owner, false, .trashOnly)
                }
            }
        }
        for folder in ["com.apple.wallpaper.agent", "com.apple.wallpaper.extension.aerials"] {
            let cache = library.appendingPathComponent("Containers/" + folder + "/Data/Library/Caches/com.apple.wallpaper.caches")
            for dir in children(cache) where dir.hasDirectoryPath && old(dir) && !dir.lastPathComponent.lowercased().contains("cover") {
                offer(dir, "Wallpaper render caches", folder, false, .standard)
            }
        }
        for (path, owner) in [("Adobe/Common/Media Cache", "com.adobe"), ("Adobe/Common/Media Cache Files", "com.adobe"),
                              ("Adobe/Common/Peak Files", "com.adobe"), ("Zed/Cache", "dev.zed.Zed"),
                              ("com.apple.wallpaper/Cache", "com.apple.wallpaper.agent")] {
            offer(support.appendingPathComponent(path), "Media and app caches", owner, false, .standard)
        }
        for (name, id) in [("GIMP", "org.gimp.gimp"), ("Zed", "dev.zed.Zed"), ("Codex", "com.openai.codex"),
                           ("com.apple.Spotlight", "com.apple.Spotlight"), ("com.apple.python", "com.apple.python"),
                           ("com.apple.iconservices", "com.apple.iconservices"), ("com.apple.geod", "com.apple.geod"),
                           ("com.apple.preferencepanes.searchindexcache", "com.apple.systempreferences")] {
            offer(library.appendingPathComponent("Caches/" + name), "App and system caches", id, false, .standard)
        }
        for file in children(support.appendingPathComponent("Codex/Crashpad/reports")) where file.pathExtension == "dmp" && old(file) {
            offer(file, "Old crash reports", "com.openai.codex", true, .standard)
        }
        for bundle in ["com.microsoft.Word", "com.microsoft.Excel", "com.microsoft.Powerpoint", "com.microsoft.Outlook",
                       "com.utmapp.UTM", "com.apple.mediaanalysisd", "com.apple.geod", "com.apple.wallpaper.extension.aerials",
                       "com.apple.configurator.xpc.InternetService"] {
            let data = library.appendingPathComponent("Containers/" + bundle + "/Data")
            for file in children(data.appendingPathComponent("tmp")) where old(file) && !file.hasDirectoryPath {
                if ["tmp", "temp", "download", "partial"].contains(file.pathExtension) {
                    offer(file, "Old app temporary files", bundle, true, .trashOnly)
                }
            }
            for dir in children(data.appendingPathComponent("Library/Caches")) where dir.hasDirectoryPath {
                offer(dir, "Sandboxed app caches", bundle, false, .standard)
            }
        }
    }

    func developer(_ children: Children, _ offer: Offer) {
        let xcode = "com.apple.dt.Xcode"
        for folder in ["iOS DeviceSupport", "watchOS DeviceSupport", "tvOS DeviceSupport", "visionOS DeviceSupport",
                       "iOS Device Logs", "DerivedData/ModuleCache.noindex", "Products/DeviceInstallDeltas"] {
            for entry in children(library.appendingPathComponent("Developer/Xcode/" + folder)) where old(entry, days: 30) {
                offer(entry, "Old Xcode device and build data", xcode, !entry.hasDirectoryPath, .trashOnly)
            }
        }
        for folder in ["Developer/CoreDevice/DeviceInstallDeltas", "Developer/Xcode/iOS Device Install Deltas",
                       "Developer/Xcode/DeviceInstallDeltas", "Developer/Xcode/Installations", "Developer/Xcode/TemporaryItems",
                       "Developer/CoreSimulator/Caches", "Developer/DVTDownloads/Downloads"] {
            for entry in children(library.appendingPathComponent(folder)) where old(entry) {
                offer(entry, "Xcode and simulator temporary files", xcode, !entry.hasDirectoryPath, .trashOnly)
            }
        }
        for folder in ["Caches/com.apple.dt.Instruments", "Developer/Xcode/Instruments", "Developer/Instruments"] {
            for trace in children(library.appendingPathComponent(folder)) where trace.pathExtension == "trace" && old(trace) {
                offer(trace, "Old Instruments recordings", "com.apple.dt.Instruments", !trace.hasDirectoryPath, .trashOnly)
            }
        }
        for folder in [".gradle/wrapper/dists", ".gradle/caches", "Library/Caches/JetBrains"] {
            for dir in children(home.appendingPathComponent(folder)) where old(dir, days: 30) && dir.hasDirectoryPath {
                if folder.contains("JetBrains") {
                    for leaf in ["caches", "index", "compile-server", "tmp"] {
                        offer(dir.appendingPathComponent(leaf), "Old JetBrains caches", "com.jetbrains", false, .standard)
                    }
                } else if dir.lastPathComponent.range(of: #"^(gradle-)?[0-9]+(\.[0-9]+)+(-all|-bin)?$"#, options: .regularExpression) != nil {
                    offer(dir, "Old Gradle versions", "com.google.android.studio", false, .trashOnly)
                }
            }
        }
        for folder in [".local/share/NuGet/v3-cache", ".local/share/NuGet/plugins-cache", ".nuget/packages",
                       ".cache/tealdeer", ".cache/tldr", "Library/Caches/tlrc", "Library/Caches/tealdeer",
                       "Library/Arduino15/staging/packages", "Library/Arduino15/staging/libraries",
                       "Library/Caches/arduino", "Library/Caches/SwiftPM", ".cache/uv/archive-v0"] {
            offer(home.appendingPathComponent(folder), "Developer downloads", nil, false, .trashOnly)
        }
        for folder in [".conda/pkgs", "miniconda3/pkgs", "anaconda3/pkgs", "miniforge3/pkgs"] {
            for file in children(home.appendingPathComponent(folder)) where old(file) &&
                (file.pathExtension == "conda" || file.lastPathComponent.hasSuffix(".tar.bz2")) {
                offer(file, "Conda downloads", nil, true, .standard)
            }
        }
        for folder in ["Developer", "code", "Projects"] {
            let root = home.appendingPathComponent(folder)
            func visit(_ dir: URL, _ depth: Int) {
                guard depth > 0, MacSafety.permitted(dir, home: home) else { return }
                let entries = children(dir)
                let names = Set(entries.map(\.lastPathComponent))
                let js = names.contains("package.json")
                let cmake = names.contains("CMakeLists.txt")
                for child in entries where child.hasDirectoryPath {
                    let name = child.lastPathComponent
                    if ["node_modules", "dist", "build", "target", "out", "coverage", "vendor", "Pods", "venv"].contains(name) {
                        let marker = child.appendingPathComponent("CMakeCache.txt")
                        let generated = js && ["node_modules", "dist", "coverage"].contains(name) ||
                            (name == "build" && (js || cmake && fm.fileExists(atPath: marker.path)))
                        if generated && old(dir, days: name == "node_modules" ? 90 : 30) &&
                            old(child, days: name == "node_modules" ? 90 : 30) &&
                            !fm.fileExists(atPath: child.appendingPathComponent(".git").path) {
                            offer(child, "Old project output", nil, false, .trashOnly)
                        }
                    } else if !child.pathExtension.isEmpty || ["Library", "Documents", "Downloads"].contains(name) {
                        continue
                    } else { visit(child, depth - 1) }
                }
            }
            visit(root, 4)
        }
    }

    func services(_ children: Children, _ offer: Offer) -> Set<String> {
        var roots = [library.appendingPathComponent("LaunchAgents")]
        if system { roots += [URL(fileURLWithPath: "/Library/LaunchAgents"), URL(fileURLWithPath: "/Library/LaunchDaemons")] }
        var active = Set<String>()
        for file in roots.flatMap(children) where file.pathExtension == "plist" {
            guard let job = plist(file), let label = job["Label"] as? String,
                  !label.hasPrefix("com.apple."), !MacSafety.protectedBundle(label) else { continue }
            let args = job["ProgramArguments"] as? [String] ?? []
            var executable = job["Program"] as? String ?? args.first ?? ""
            if executable == "/usr/bin/open", let path = args.first(where: { $0.hasSuffix(".app") && $0.hasPrefix("/") }) {
                executable = path
            }
            guard old(file), file.deletingPathExtension().lastPathComponent == label,
                  label.range(of: #"^[a-zA-Z0-9_-]+(\.[a-zA-Z0-9_-]+){2,}$"#, options: .regularExpression) != nil,
                  executable.hasPrefix("/Applications/") || executable.hasPrefix(home.path + "/Applications/"),
                  !executable.contains("/../"), let end = executable.range(of: ".app/")?.upperBound ??
                    (executable.hasSuffix(".app") ? executable.endIndex : nil) else {
                active.insert(label)
                continue
            }
            let app = String(executable[..<end]).trimmingCharacters(in: CharacterSet(charactersIn: " "))
            let bundle = URL(fileURLWithPath: app)
            var info = stat()
            guard bundle.deletingLastPathComponent().path == "/Applications" ||
                    bundle.deletingLastPathComponent().path == home.path + "/Applications",
                  lstat(bundle.path, &info) == -1, errno == ENOENT,
                  NSWorkspace.shared.urlForApplication(withBundleIdentifier: label) == nil,
                  !NSWorkspace.shared.runningApplications.contains(where: { $0.bundleURL?.lastPathComponent == bundle.lastPathComponent })
            else { active.insert(label); continue }
            if system {
                let domain = file.path.contains("/LaunchDaemons/") ? "system" : "gui/\(getuid())"
                let probe = Process()
                probe.executableURL = URL(fileURLWithPath: "/bin/launchctl")
                probe.arguments = ["print", domain + "/" + label]
                probe.standardOutput = FileHandle.nullDevice
                probe.standardError = FileHandle.nullDevice
                do { try probe.run(); probe.waitUntilExit() } catch { continue }
                guard probe.terminationStatus == 113 else { active.insert(label); continue }
            }
            offer(file, "Services for missing apps", label, true, .trashOnly)
        }
        return active
    }

    func installersAndAttachments(_ children: Children, _ offer: Offer) {
        let downloads = library.appendingPathComponent("Containers/com.apple.mail/Data/Library/Mail Downloads")
        for folder in children(downloads) where UUID(uuidString: folder.lastPathComponent) != nil {
            for file in children(folder) where !file.hasDirectoryPath && old(file, days: 30) {
                offer(file, "Opened Mail attachment copies", "com.apple.mail", true, .trashOnly)
            }
        }
        let folders = ["Downloads", "Desktop", "Applications"].map { home.appendingPathComponent($0) }
        for folder in folders + (system ? [URL(fileURLWithPath: "/Applications")] : []) {
            for entry in children(folder) where old(entry) {
                if entry.pathExtension == "pkg" && entry.lastPathComponent.hasPrefix("InstallAssistant") {
                    offer(entry, "macOS installer downloads", "com.apple.InstallAssistant", !entry.hasDirectoryPath, .trashOnly)
                }
                guard entry.pathExtension == "app", entry.hasDirectoryPath,
                      let metadata = plist(entry.appendingPathComponent("Contents/Info.plist")),
                      let identifier = metadata["CFBundleIdentifier"] as? String else { continue }
                if identifier.hasPrefix("com.apple.InstallAssistant."), entry.lastPathComponent.hasPrefix("Install macOS "),
                   fm.fileExists(atPath: entry.appendingPathComponent("Contents/SharedSupport/SharedSupport.dmg").path) {
                    offer(entry, "Downloaded macOS installers", identifier, false, .trashOnly)
                    continue
                }
                guard !identifier.hasPrefix("com.apple."), !MacSafety.protectedBundle(identifier),
                      let version = metadata["CFBundleVersion"] as? String,
                      let suffix = entry.lastPathComponent.range(of: #"(?i)[ ._-](old|previous|backup|[0-9]+)\.app$"#, options: .regularExpression),
                      !entry.lastPathComponent[..<suffix.lowerBound].isEmpty else { continue }
                let base = String(entry.lastPathComponent[..<suffix.lowerBound]) + ".app"
                let sibling = folder.appendingPathComponent(base)
                guard let installed = plist(sibling.appendingPathComponent("Contents/Info.plist")),
                      installed["CFBundleIdentifier"] as? String == identifier,
                      let current = installed["CFBundleVersion"] as? String,
                      version.compare(current, options: .numeric) == .orderedAscending else { continue }
                offer(entry, "Previous app copies", identifier, false, .trashOnly)
            }
        }
    }

    func wallpapers(_ children: Children, _ offer: Offer) {
        let root = support.appendingPathComponent("com.apple.wallpaper")
        var videos = children(root.appendingPathComponent("aerials/videos"))
        if system {
            let customer = URL(fileURLWithPath: "/Library/Application Support/com.apple.idleassetsd/Customer")
            for dir in children(customer) where ["2KAVC", "2KHDR", "2KSDR", "4KHDR", "4KSDR", "4KSDR240FPS"].contains(dir.lastPathComponent) {
                videos += children(dir)
            }
        }
        guard !videos.isEmpty, let index = plist(root.appendingPathComponent("Store/Index.plist")) else { return }
        var selections = ""
        func collect(_ value: Any, depth: Int) {
            guard depth < 30 else { return }
            if let object = value as? [String: Any] {
                for child in object.values { collect(child, depth: depth + 1) }
            } else if let list = value as? [Any] {
                for child in list { collect(child, depth: depth + 1) }
            } else if let data = value as? Data {
                if let inner = try? PropertyListSerialization.propertyList(from: data, format: nil) {
                    collect(inner, depth: depth + 1)
                }
                selections += String(decoding: data, as: UTF8.self).lowercased()
            } else if let text = value as? String { selections += text.lowercased() + "\n" }
        }
        collect(index, depth: 0)
        for file in videos where !file.hasDirectoryPath {
            let name = file.deletingPathExtension().lastPathComponent.lowercased()
            if ["download", "partial", "tmp"].contains(file.pathExtension) && old(file, days: 1) {
                offer(file, "Interrupted wallpaper downloads", nil, true, .trashOnly)
            } else if file.pathExtension == "mov", UUID(uuidString: name) != nil,
                      selections.contains("com.apple.wallpaper"), !selections.contains(name),
                      !selections.contains("shuffle"), old(file) {
                offer(file, "Unused aerial videos", nil, true, .trashOnly)
            }
        }
    }

    func logsAndTemp(_ children: Children, _ offer: Offer) {
        var roots = [library.appendingPathComponent("Logs"), library.appendingPathComponent("Developer/CoreSimulator/Logs"),
                     library.appendingPathComponent("Developer/Xcode/iOS Device Logs")]
        if system {
            roots += ["/Library/Logs", "/var/log", "/var/db/DiagnosticPipeline",
                      "/var/db/powerlog", "/var/db/reportmemoryexception/MemoryLimitViolations"].map {
                URL(fileURLWithPath: $0)
            }
        }
        func walk(_ root: URL, depth: Int, inspect: (URL) -> Void) {
            guard depth > 0 else { return }
            for child in children(root) {
                if child.hasDirectoryPath {
                    if !MacSafety.protectedBundle(child.lastPathComponent) { walk(child, depth: depth - 1, inspect: inspect) }
                } else { inspect(child) }
            }
        }
        for root in roots {
            walk(root, depth: 5) { file in
                let name = file.lastPathComponent.lowercased()
                let rotated = name.range(of: #"\.log(\.\d+)?\.(gz|bz2|xz)$|\.log\.\d+$"#, options: .regularExpression) != nil
                let log = file.pathExtension.lowercased() == "log"
                guard rotated || log || ["ips","crash","spin","diag","hang","panic","dmp"].contains(file.pathExtension.lowercased()) else { return }
                if old(file) {
                    offer(file, "Old logs and diagnostics", nil, true, .standard)
                } else if log, file.path.hasPrefix(library.path + "/Logs/"),
                          let size = try? file.resourceValues(forKeys: [.fileSizeKey]).fileSize, size >= 100 * 1024 * 1024 {
                    offer(file, "Large recent logs", nil, true, .truncate)
                }
            }
        }
        guard system else { return }
        walk(URL(fileURLWithPath: "/Library/Caches"), depth: 5) { file in
            if ["cache", "log"].contains(file.pathExtension.lowercased()) && old(file) {
                offer(file, "Old system cache files", nil, true, .trashOnly)
            }
        }
        let temp = fm.temporaryDirectory.resolvingSymlinksInPath()
        for root in [temp, URL(fileURLWithPath: "/tmp"), URL(fileURLWithPath: "/var/tmp")] {
            for file in children(root) where old(file) {
                let name = file.lastPathComponent
                let xcode = name.hasPrefix("Xcode") || name.hasPrefix("xcodebuild") || name.hasPrefix("TemporaryDirectory.") && name.hasSuffix(".xcresult")
                guard let attrs = try? fm.attributesOfItem(atPath: file.path),
                      (attrs[.ownerAccountID] as? NSNumber)?.uint32Value == getuid() else { continue }
                if xcode && ["xcresult", "tmp", "log", "trace"].contains(file.pathExtension) {
                    offer(file, "Xcode temporary files", "com.apple.dt.Xcode", !file.hasDirectoryPath, .trashOnly)
                } else if !file.hasDirectoryPath && ["tmp", "temp", "partial"].contains(file.pathExtension) {
                    offer(file, "Old system temporary files", nil, true, .trashOnly)
                }
            }
        }
        let dyld = URL(fileURLWithPath: "/Library/Developer/CoreSimulator/Caches/dyld")
        for entry in children(dyld) where entry.hasDirectoryPath && old(entry, days: 60) {
            offer(entry, "Old simulator system caches", "com.apple.iphonesimulator", false, .trashOnly)
        }
    }

    static func canEvict(_ url: URL) -> Bool {
        guard let info = try? url.resourceValues(forKeys: [.isUbiquitousItemKey, .ubiquitousItemIsUploadedKey,
            .ubiquitousItemIsUploadingKey, .ubiquitousItemIsDownloadingKey, .ubiquitousItemDownloadingStatusKey,
            .ubiquitousItemHasUnresolvedConflictsKey, .isRegularFileKey, .isSymbolicLinkKey]) else { return false }
        return info.isRegularFile == true && info.isSymbolicLink != true && info.isUbiquitousItem == true &&
            info.ubiquitousItemIsUploaded == true && info.ubiquitousItemIsUploading == false &&
            info.ubiquitousItemIsDownloading == false && info.ubiquitousItemHasUnresolvedConflicts == false &&
            info.ubiquitousItemDownloadingStatus == .current
    }

    func cloud(_ children: Children, _ offer: Offer) {
        func visit(_ root: URL) {
            for file in children(root) {
                if file.hasDirectoryPath {
                    if (try? file.resourceValues(forKeys: [.isPackageKey]).isPackage) == false { visit(file) }
                } else if Self.canEvict(file) {
                    offer(file, "iCloud Drive downloads", nil, true, .evict)
                }
            }
        }
        visit(library.appendingPathComponent("Mobile Documents/com~apple~CloudDocs"))
    }
}
