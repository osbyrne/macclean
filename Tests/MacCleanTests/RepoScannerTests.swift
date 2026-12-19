import Foundation
import Testing
@testable import MacClean

@Suite("RepoScanner")
struct RepoScannerTests {
    @Test("Detects JS, Rust, and Android artifacts and applies age thresholds")
    func detectsArtifactsAndThresholds() throws {
        let fm = FileManager.default
        let root = fm.temporaryDirectory.appendingPathComponent("macclean-test-\(UUID().uuidString)")
        try fm.createDirectory(at: root, withIntermediateDirectories: true)
        defer { try? fm.removeItem(at: root) }

        let now = Date()
        let tenDaysAgo = Calendar.current.date(byAdding: .day, value: -10, to: now)!
        let fortyDaysAgo = Calendar.current.date(byAdding: .day, value: -40, to: now)!

        // 1. JS repo (10 days old -> stale for 7d threshold)
        let jsRepo = root.appendingPathComponent("web-app")
        try fm.createDirectory(at: jsRepo.appendingPathComponent("node_modules/pkg"), withIntermediateDirectories: true)
        try Data("{}".utf8).write(to: jsRepo.appendingPathComponent("package.json"))
        try Data(repeating: 1, count: 4096).write(to: jsRepo.appendingPathComponent("node_modules/pkg/index.js"))
        try setMTime(tenDaysAgo, forTreeAt: jsRepo)

        // 2. Rust repo (10 days old -> NOT stale for 30d threshold)
        let rustRepo = root.appendingPathComponent("rust-cli")
        try fm.createDirectory(at: rustRepo.appendingPathComponent("target/debug"), withIntermediateDirectories: true)
        try Data("[package]\nname = \"x\"".utf8).write(to: rustRepo.appendingPathComponent("Cargo.toml"))
        try Data(repeating: 2, count: 8192).write(to: rustRepo.appendingPathComponent("target/debug/bin"))
        try setMTime(tenDaysAgo, forTreeAt: rustRepo)

        // 3. Android repo (40 days old -> stale for 14d threshold)
        let androidRepo = root.appendingPathComponent("android-app")
        try fm.createDirectory(at: androidRepo.appendingPathComponent("app/build"), withIntermediateDirectories: true)
        try Data("plugins {}".utf8).write(to: androidRepo.appendingPathComponent("settings.gradle.kts"))
        try Data("android {}".utf8).write(to: androidRepo.appendingPathComponent("app/build.gradle.kts"))
        try Data(repeating: 3, count: 4096).write(to: androidRepo.appendingPathComponent("app/build/app.apk"))
        try setMTime(fortyDaysAgo, forTreeAt: androidRepo)

        let scanner = RepoScanner()
        let results = scanner.scan(
            roots: [root],
            thresholds: ScanThresholds(jsDays: 7, rustDays: 30, androidDays: 14, nixGCDays: 14),
            pinnedRepoPaths: [],
            now: now
        )

        #expect(results.count == 3)

        let jsResult = try #require(results.first { $0.displayName == "web-app" })
        #expect(jsResult.artifacts.count == 1)
        #expect(jsResult.artifacts[0].kind == .javascript)
        #expect(jsResult.artifacts[0].isStale == true)
        #expect(jsResult.artifacts[0].isSelected == true)

        let rustResult = try #require(results.first { $0.displayName == "rust-cli" })
        #expect(rustResult.artifacts.count == 1)
        #expect(rustResult.artifacts[0].kind == .rust)
        #expect(rustResult.artifacts[0].isStale == false)
        #expect(rustResult.artifacts[0].isSelected == false)

        let androidResult = try #require(results.first { $0.displayName == "android-app" })
        #expect(androidResult.artifacts.count == 1)
        #expect(androidResult.artifacts[0].kind == .android)
        #expect(androidResult.artifacts[0].relativePath == "app/build")
        #expect(androidResult.artifacts[0].isStale == true)
        #expect(androidResult.artifacts[0].isSelected == true)
    }

    private func setMTime(_ date: Date, forTreeAt root: URL) throws {
        let fm = FileManager.default
        if let enumerator = fm.enumerator(at: root, includingPropertiesForKeys: nil) {
            for case let url as URL in enumerator {
                try fm.setAttributes([.modificationDate: date], ofItemAtPath: url.path)
            }
        }
        try fm.setAttributes([.modificationDate: date], ofItemAtPath: root.path)
    }
}
