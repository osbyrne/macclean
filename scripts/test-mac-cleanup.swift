import Foundation

@main
struct CleanupTests {
    static func main() throws {
        let fm = FileManager.default
        let root = fm.temporaryDirectory.resolvingSymlinksInPath().appendingPathComponent(UUID().uuidString)
        defer { try? fm.removeItem(at: root) }
        func fixture(_ path: String) throws {
            let url = root.appendingPathComponent(path)
            try fm.createDirectory(at: url.deletingLastPathComponent(), withIntermediateDirectories: true)
            try Data(repeating: 1, count: 8192).write(to: url)
        }
        try fixture("Library/Caches/Google/Chrome/Default/Cache/data")
        try fixture("Library/Application Support/Google/Chrome/Default/Cookies")
        try fixture("Library/Application Support/Claude/Local Storage/data")
        try fixture("Library/Application Support/Slack/Cache/data")
        try fixture("Downloads/new.dmg")
        try fixture("Library/Logs/new.log")
        try fixture("Library/Caches/com.apple.protected/data")
        try fm.createSymbolicLink(at: root.appendingPathComponent("Library/Caches/com.openai.codex"), withDestinationURL: root.appendingPathComponent("Downloads"))
        let scan = MacInventory.scan(home: root, system: false)
        precondition(scan.items.count == 2, "\(scan.items)")
        precondition(scan.items.contains { $0.busy(["com.google.Chrome"]) && !$0.review })
        precondition(scan.items.contains { $0.busy(["com.tinyspeck.slackmacgap"]) && $0.review })
        precondition(MacCleanupView.snapshotDate("com.apple.TimeMachine.2026-10-11-121212.local") == "2026-10-11-121212")
        precondition(MacCleanupView.snapshotDate("com.apple.os.update.test") == nil)
        try fixture("Library/Caches/Google/Chrome/ShaderCache/data")
        try fixture("Library/Caches/com.apple.Safari/History")
        try fixture("Library/Application Support/Signal/Cache/.noclean")
        try fixture("Library/Messages/Caches/Previews/Attachments/preview")
        try fixture("Library/Messages/Attachments/original")
        try fixture("Library/Containers/com.apple.AppStore/Data/Library/Caches/store/data")
        try fixture("Library/Caches/com.example.test.ShipIt/pending.zip")
        try fixture("Library/Caches/com.example.test.ShipIt/update.app/binary")
        try fixture(".android/avd/test.avd/snapshots/default_boot/ram")
        try fixture(".android/avd/test.avd/userdata.img")
        try fixture(".android/avd/test.avd/hardware-qemu.ini.lock")
        try fixture("Library/Application Support/Codex/Cache/org.sparkle-project.Sparkle/Installation/data")
        let later = Date().addingTimeInterval(16 * 86400)
        let next = MacInventory.scan(home: root, system: false, now: later)
        let paths = Set(next.items.map { String($0.id.dropFirst(root.path.count + 1)) })
        precondition(paths == ["Library/Caches/Google/Chrome/Default/Cache", "Library/Application Support/Slack/Cache",
            "Library/Caches/Google/Chrome/ShaderCache", "Library/Messages/Caches/Previews/Attachments",
            "Library/Containers/com.apple.AppStore/Data/Library/Caches/store", "Library/Caches/com.example.test.ShipIt/pending.zip",
            "Downloads/new.dmg", "Library/Logs/new.log"], "\(paths)")
        precondition(next.items.count == paths.count)
        let cache = next.items.first { $0.url.lastPathComponent == "ShaderCache" }!
        precondition(MacInventory.scan(home: root, system: false, now: later).items.contains(cache))
        try fixture("Library/Caches/Google/Chrome/ShaderCache/data")
        precondition(!MacInventory.scan(home: root, system: false, now: later).items.contains(cache))
        try fm.removeItem(at: root.appendingPathComponent(".android/avd/test.avd/hardware-qemu.ini.lock"))
        let unlocked = MacInventory.scan(home: root, system: false, now: later)
        precondition(unlocked.items.contains { $0.url.lastPathComponent == "default_boot" && $0.review })
        let installer = next.items.first { $0.url.pathExtension == "dmg" }!
        let outcome = try MacCleanupView.remove(installer, home: root, permanent: true)
        precondition(outcome == "Deleted permanently" && !fm.fileExists(atPath: installer.id))
        precondition(fm.fileExists(atPath: root.appendingPathComponent("Library/Messages/Attachments/original").path))
        for version in ["1.0.1", "1.0.2", "1.0.3", "1.0.4"] {
            try fixture(".local/share/claude/versions/" + version)
        }
        let active = root.appendingPathComponent(".local/share/claude/versions/1.0.1")
        try fm.setAttributes([.posixPermissions: 0o755], ofItemAtPath: active.path)
        try fm.createDirectory(at: root.appendingPathComponent(".local/bin"), withIntermediateDirectories: true)
        try fm.createSymbolicLink(at: root.appendingPathComponent(".local/bin/claude"), withDestinationURL: active)
        try fixture(".android/avd/test.ini")
        try "image.sysdir.1=system-images/android-35/google/arm64/".write(
            to: root.appendingPathComponent(".android/avd/test.avd/config.ini"), atomically: true, encoding: .utf8)
        for platform in ["android-34", "android-35"] {
            let folder = "Library/Android/sdk/system-images/" + platform + "/google/arm64/"
            try fixture(folder + "system.img")
            try fixture(folder + "package.xml")
        }
        let tools = MacInventory.scan(home: root, system: false, now: later)
        let old = tools.items.filter { $0.group == "Old Claude Code versions" }
        precondition(old.map { $0.url.lastPathComponent } == ["1.0.2"])
        let images = tools.items.filter { $0.group.hasPrefix("Android images") }
        precondition(images.count == 1 && images[0].id.contains("android-34") && images[0].review)
        let package = root.appendingPathComponent(".codex/packages/standalone")
        let target = "aarch64-apple-darwin"
        for version in ["0.9.0", "0.10.0", "0.11.0"] {
            let path = ".codex/packages/standalone/releases/\(version)-\(target)"
            try fixture(path + "/bin/codex")
            try fm.setAttributes([.posixPermissions: 0o755], ofItemAtPath: root.appendingPathComponent(path + "/bin/codex").path)
            let json = #"{"layoutVersion":1,"variant":"codex","entrypoint":"bin/codex","version":"\#(version)","target":"\#(target)"}"#
            try json.write(to: root.appendingPathComponent(path + "/codex-package.json"), atomically: true, encoding: .utf8)
        }
        try fixture(".codex/packages/standalone/install.lock")
        let current = package.appendingPathComponent("current")
        let update = package.appendingPathComponent("auto-update-version")
        try fm.createSymbolicLink(atPath: current.path, withDestinationPath: "releases/0.10.0-" + target)
        try ("0.10.0-" + target).write(to: update, atomically: true, encoding: .utf8)
        let previous = MacInventory.scan(home: root, system: false).items.filter { $0.group == CodexRelease.group }
        precondition(previous.count == 1 && previous[0].review && previous[0].url.lastPathComponent == "0.9.0-" + target)
        let candidate = previous[0]
        let handle = try FileHandle(forReadingFrom: candidate.url.appendingPathComponent("bin/codex"))
        precondition(!CodexRelease.eligible(candidate.url))
        try handle.close()
        let lock = CodexRelease.lock(candidate.url)
        precondition(lock >= 0)
        let locked = try MacCleanupView.remove(candidate, home: root, permanent: true)
        precondition(locked.hasPrefix("Skipped"))
        close(lock)
        try ("0.9.0-" + target).write(to: update, atomically: true, encoding: .utf8)
        let changed = try MacCleanupView.remove(candidate, home: root, permanent: true)
        precondition(changed.hasPrefix("Skipped"))
        try ("0.10.0-" + target).write(to: update, atomically: true, encoding: .utf8)
        let deleted = try MacCleanupView.remove(candidate, home: root, permanent: true)
        precondition(deleted == "Deleted permanently" && fm.fileExists(atPath: current.path))
        try fixture("Library/Application Support/t3code-v2/Partitions/demo/GPUCache/data")
        try fixture("Library/Application Support/t3code-v2/Partitions/demo/IndexedDB/data")
        try fixture("Library/Application Support/Google/Chrome/Profile 1/Service Worker/CacheStorage/asset")
        try fixture("Library/Application Support/Example/Local State")
        try fixture("Library/Application Support/Example/Code Cache/data")
        try fixture("Library/Application Support/Example/Cache/Local Storage/private")
        try fixture("Library/Application Support/Random/Cache/data")
        try fixture("Library/Caches/com.example.password-manager/cache")
        try fixture("Library/Caches/com.example.protected/cache")
        try fixture("Library/Caches/com.example.inuse/socket")
        let pipe = root.appendingPathComponent("Library/Caches/com.example.inuse/pipe")
        precondition(mkfifo(pipe.path, 0o600) == 0)
        try fixture("Library/Logs/Sample/app.log.1.gz")
        try fixture("Library/Logs/Sample/data.gz")
        try fixture("Library/Logs/Sample/big.log")
        let big = root.appendingPathComponent("Library/Logs/Sample/big.log")
        let writer = try FileHandle(forWritingTo: big)
        try writer.truncate(atOffset: 105 * 1024 * 1024)
        try writer.close()
        let currentScan = MacInventory.scan(home: root, system: false)
        let log = currentScan.items.first { $0.id == big.path }!
        precondition(log.removal == .truncate && log.review)
        let emptied = try MacCleanupView.remove(log, home: root, permanent: false)
        let logSize = try big.resourceValues(forKeys: [.fileSizeKey]).fileSize
        precondition(emptied == "Emptied log" && logSize == 0)
        try fixture("Library/Developer/Xcode/iOS DeviceSupport/17.0/symbols")
        try fixture("Library/Developer/Xcode/DeviceInstallDeltas/phone/app")
        try fixture("Library/Developer/Xcode/TemporaryItems/partial")
        try fixture("Library/Containers/com.apple.mail/Data/Library/Mail Downloads/12345678-ABCD-1234-BBBB-123456789012/file.pdf")
        try fixture("Library/Mail/V10/Attachments/file.pdf")
        try fixture(".conda/pkgs/test.conda")
        try fixture(".gradle/caches/8.1/data")
        try fixture("Developer/Example/package.json")
        try fixture("Developer/Example/node_modules/module.js")
        try fixture("Developer/Keep/.noclean")
        try fixture("Developer/Keep/package.json")
        try fixture("Developer/Keep/dist/bundle.js")
        try fixture("Library/Mobile Documents/com~apple~CloudDocs/unsynced")
        func writePlist(_ path: String, _ dict: [String: String]) throws {
            try fixture(path)
            let data = try PropertyListSerialization.data(fromPropertyList: dict, format: .binary, options: 0)
            try data.write(to: root.appendingPathComponent(path))
        }
        let wall = "Library/Application Support/com.apple.wallpaper/"
        let used = UUID().uuidString
        let unused = UUID().uuidString
        try writePlist(wall + "Store/Index.plist", ["Provider": "com.apple.wallpaper.choice.aerial", "Asset": used])
        try fixture(wall + "aerials/videos/" + used + ".mov")
        try fixture(wall + "aerials/videos/" + unused + ".mov")
        try writePlist("Applications/Foo.app/Contents/Info.plist", ["CFBundleIdentifier": "com.example.foo", "CFBundleVersion":"2"])
        try writePlist("Applications/Foo old.app/Contents/Info.plist", ["CFBundleIdentifier": "com.example.foo", "CFBundleVersion":"1"])
        for (label, program) in [
            ("org.example.missing", "/Applications/Missing-Test-993045.app/Contents/MacOS/Missing"),
            ("org.example.external", "/Volumes/Unplugged/Test.app/Contents/MacOS/Test"),
            ("org.example.existing", root.path + "/Applications/Foo.app/Contents/MacOS/Foo")
        ] {
            try writePlist("Library/LaunchAgents/" + label + ".plist", ["Label":label, "Program":program])
        }
        let future = Date().addingTimeInterval(95 * 86400)
        let blocked = root.appendingPathComponent("Library/Caches/com.example.protected/cache").path
        let scan2 = MacInventory.scan(home: root, system: false, now: future, excluded: [blocked], includeCloud: true)
        let offered = Set(scan2.items.map { String($0.id.dropFirst(root.path.count + 1)) })
        let expected = ["Library/Application Support/t3code-v2/Partitions/demo/GPUCache",
            "Library/Application Support/Google/Chrome/Profile 1/Service Worker/CacheStorage",
            "Library/Application Support/Example/Code Cache", "Library/Logs/Sample/app.log.1.gz",
            "Library/Developer/Xcode/iOS DeviceSupport/17.0", "Library/Developer/Xcode/DeviceInstallDeltas/phone",
            "Library/Developer/Xcode/TemporaryItems/partial", ".conda/pkgs/test.conda", ".gradle/caches/8.1",
            "Developer/Example/node_modules", "Library/LaunchAgents/org.example.missing.plist",
            "Applications/Foo old.app", wall + "aerials/videos/" + unused + ".mov",
            "Library/Containers/com.apple.mail/Data/Library/Mail Downloads/12345678-ABCD-1234-BBBB-123456789012/file.pdf"]
        for path in expected { precondition(offered.contains(path), "Missing " + path) }
        for suffix in ["inuse", "unsynced", "Example/Cache", "Random/Cache", "com.example.password-manager",
                       "protected", "org.example.external.plist", "org.example.existing.plist", used + ".mov",
                       "Developer/Keep/dist", "Foo.app", "data.gz", "V10/Attachments/file.pdf", "IndexedDB"] {
            precondition(!offered.contains { $0.hasSuffix("/" + suffix) || $0 == suffix }, "Protected " + suffix)
        }
        precondition(!offered.contains("Library/Caches/com.example.inuse"))
        precondition(!offered.contains("Library/Caches/com.example.protected"))
        precondition(scan2.items.filter { $0.group == "Offline website data" }.allSatisfy { $0.review && $0.removal == .trashOnly })
        let wildcard = root.path + "/Library/Application Support/t3*/Partitions/*"
        let exclusionScan = MacInventory.scan(home: root, system: false, excluded: [wildcard])
        precondition(!exclusionScan.items.contains { $0.id.contains("t3code-v2/Partitions") })
        let project = scan2.items.first { $0.id.hasSuffix("Example/node_modules") }!
        try fixture("Developer/Example/.noclean")
        let refused = try MacCleanupView.remove(project, home: root, permanent: true)
        precondition(refused.hasPrefix("Skipped"))
        precondition(!MacMaintenance.canRemove("No matching images found to delete"))
        precondition(!MacMaintenance.canRemove("Failed · Xcode unavailable"))
        let openFile = try FileHandle(forReadingFrom: big)
        let live = MacSafety.openFiles()
        try openFile.close()
        precondition(live?.contains(big.path) == true && live?.contains(root.path) == true)
        print("Cleanup fixtures passed")
    }
}
