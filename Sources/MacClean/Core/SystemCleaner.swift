import Foundation

public struct SystemCleaner: Sendable {
    public init() {}

    public func detectItems(nixGCDays: Int) -> [SystemCleanupItem] {
        var items: [SystemCleanupItem] = []

        // 1. Bun global cache
        let bunCacheURL = FileManager.default.homeDirectoryForCurrentUser
            .appendingPathComponent(".bun/install/cache")
        let bunExists = FileManager.default.fileExists(atPath: bunCacheURL.path)
        let bunSize: Int64? = bunExists ? RepoScanner().directorySize(at: bunCacheURL) : nil
        items.append(
            SystemCleanupItem(
                id: .bunCache,
                title: "Bun Global Cache",
                subtitle: bunExists ? bunCacheURL.path : "Not found",
                commandDescription: "rm -rf ~/.bun/install/cache",
                estimatedSizeBytes: bunSize,
                isAvailable: bunExists && (bunSize ?? 0) > 0,
                isSelected: false
            )
        )

        // 2. Xcode DerivedData
        let derivedDataURL = FileManager.default.homeDirectoryForCurrentUser
            .appendingPathComponent("Library/Developer/Xcode/DerivedData")
        let derivedExists = FileManager.default.fileExists(atPath: derivedDataURL.path)
        let derivedSize: Int64? = derivedExists ? RepoScanner().directorySize(at: derivedDataURL) : nil
        items.append(
            SystemCleanupItem(
                id: .xcodeDerivedData,
                title: "Xcode DerivedData",
                subtitle: derivedExists ? derivedDataURL.path : "Not found",
                commandDescription: "rm -rf ~/Library/Developer/Xcode/DerivedData",
                estimatedSizeBytes: derivedSize,
                isAvailable: derivedExists && (derivedSize ?? 0) > 0,
                isSelected: false
            )
        )

        // 2. Homebrew cleanup
        let brewPath = findExecutable(named: "brew", extraPaths: ["/opt/homebrew/bin/brew", "/usr/local/bin/brew"])
        items.append(
            SystemCleanupItem(
                id: .homebrew,
                title: "Homebrew Cleanup",
                subtitle: brewPath != nil ? "Remove old formula versions and downloads" : "Homebrew not installed",
                commandDescription: "brew cleanup --prune=all",
                estimatedSizeBytes: nil,
                isAvailable: brewPath != nil,
                isSelected: false
            )
        )

        // 3. Nix garbage collection
        let nixGCPath = findExecutable(
            named: "nix-collect-garbage",
            extraPaths: [
                "/nix/var/nix/profiles/default/bin/nix-collect-garbage",
                "/run/current-system/sw/bin/nix-collect-garbage"
            ]
        )
        items.append(
            SystemCleanupItem(
                id: .nixGC,
                title: "Nix Garbage Collection",
                subtitle: nixGCPath != nil ? "Delete generations older than \(nixGCDays) days" : "Nix not installed",
                commandDescription: "nix-collect-garbage --delete-older-than \(nixGCDays)d",
                estimatedSizeBytes: nil,
                isAvailable: nixGCPath != nil,
                isSelected: false
            )
        )

        // 4. Nix store optimise
        let nixPath = findExecutable(
            named: "nix",
            extraPaths: [
                "/nix/var/nix/profiles/default/bin/nix",
                "/run/current-system/sw/bin/nix"
            ]
        )
        items.append(
            SystemCleanupItem(
                id: .nixOptimise,
                title: "Nix Store Optimise",
                subtitle: nixPath != nil ? "Hardlink identical files in /nix/store" : "Nix not installed",
                commandDescription: "nix store optimise",
                estimatedSizeBytes: nil,
                isAvailable: nixPath != nil,
                isSelected: false
            )
        )

        return items
    }

    public func deleteDirectory(at url: URL, mode: CleanMode, expectedSize: Int64) -> CleanupLogEntry {
        let fm = FileManager.default
        do {
            switch mode {
            case .moveToTrash:
                var resultingURL: NSURL?
                try fm.trashItem(at: url, resultingItemURL: &resultingURL)
                return CleanupLogEntry(
                    target: url.path,
                    freedBytes: expectedSize,
                    succeeded: true,
                    detail: "Moved to Trash"
                )
            case .deletePermanently:
                try fm.removeItem(at: url)
                return CleanupLogEntry(
                    target: url.path,
                    freedBytes: expectedSize,
                    succeeded: true,
                    detail: "Deleted permanently"
                )
            }
        } catch {
            return CleanupLogEntry(
                target: url.path,
                freedBytes: nil,
                succeeded: false,
                detail: error.localizedDescription
            )
        }
    }

    public func runSystemCleanup(_ item: SystemCleanupItem, mode: CleanMode, nixGCDays: Int) -> CleanupLogEntry {
        switch item.id {
        case .bunCache:
            let bunCacheURL = FileManager.default.homeDirectoryForCurrentUser
                .appendingPathComponent(".bun/install/cache")
            return deleteDirectory(at: bunCacheURL, mode: mode, expectedSize: item.estimatedSizeBytes ?? 0)

        case .xcodeDerivedData:
            let derivedDataURL = FileManager.default.homeDirectoryForCurrentUser
                .appendingPathComponent("Library/Developer/Xcode/DerivedData")
            return deleteDirectory(at: derivedDataURL, mode: mode, expectedSize: item.estimatedSizeBytes ?? 0)

        case .homebrew:
            guard let brew = findExecutable(named: "brew", extraPaths: ["/opt/homebrew/bin/brew", "/usr/local/bin/brew"]) else {
                return CleanupLogEntry(target: item.title, freedBytes: nil, succeeded: false, detail: "brew not found")
            }
            return runProcess(executable: brew, arguments: ["cleanup", "--prune=all"], title: item.title)

        case .nixGC:
            guard let nixGC = findExecutable(
                named: "nix-collect-garbage",
                extraPaths: [
                    "/nix/var/nix/profiles/default/bin/nix-collect-garbage",
                    "/run/current-system/sw/bin/nix-collect-garbage"
                ]
            ) else {
                return CleanupLogEntry(target: item.title, freedBytes: nil, succeeded: false, detail: "nix-collect-garbage not found")
            }
            return runProcess(executable: nixGC, arguments: ["--delete-older-than", "\(nixGCDays)d"], title: item.title)

        case .nixOptimise:
            guard let nix = findExecutable(
                named: "nix",
                extraPaths: [
                    "/nix/var/nix/profiles/default/bin/nix",
                    "/run/current-system/sw/bin/nix"
                ]
            ) else {
                return CleanupLogEntry(target: item.title, freedBytes: nil, succeeded: false, detail: "nix not found")
            }
            return runProcess(executable: nix, arguments: ["store", "optimise"], title: item.title)
        }
    }

    private func runProcess(executable: String, arguments: [String], title: String) -> CleanupLogEntry {
        let process = Process()
        process.executableURL = URL(fileURLWithPath: executable)
        process.arguments = arguments

        let pipe = Pipe()
        process.standardOutput = pipe
        process.standardError = pipe

        do {
            try process.run()
            process.waitUntilExit()
            let data = pipe.fileHandleForReading.readDataToEndOfFile()
            let output = String(data: data, encoding: .utf8)?
                .trimmingCharacters(in: .whitespacesAndNewlines) ?? ""
            let succeeded = process.terminationStatus == 0
            let summary = output.isEmpty
                ? (succeeded ? "Completed" : "Exited with code \(process.terminationStatus)")
                : String(output.suffix(240))
            return CleanupLogEntry(
                target: title,
                freedBytes: nil,
                succeeded: succeeded,
                detail: summary
            )
        } catch {
            return CleanupLogEntry(
                target: title,
                freedBytes: nil,
                succeeded: false,
                detail: error.localizedDescription
            )
        }
    }

    private func findExecutable(named name: String, extraPaths: [String]) -> String? {
        let fm = FileManager.default
        let envPaths = (ProcessInfo.processInfo.environment["PATH"] ?? "")
            .split(separator: ":")
            .map { String($0) + "/" + name }

        for candidate in envPaths + extraPaths {
            if fm.isExecutableFile(atPath: candidate) {
                return candidate
            }
        }
        return nil
    }
}
