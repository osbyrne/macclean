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
        print("Cleanup fixtures passed")
    }
}
