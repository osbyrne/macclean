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
        print("Cleanup fixtures passed")
    }
}
