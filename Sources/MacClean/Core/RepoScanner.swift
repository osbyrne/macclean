import Foundation

public struct RepoScanner: Sendable {
    private static let skippedTraversalNames: Set<String> = [
        ".git", "node_modules", "target", ".gradle", "build", ".cxx",
        ".next", ".turbo", ".nuxt", ".venv", "venv", "__pycache__",
        "Pods", "DerivedData", ".build", ".swiftpm", "dist", "out"
    ]

    private static let jsArtifactNames: Set<String> = [
        "node_modules", ".next", ".turbo"
    ]

    private static let androidArtifactNames: Set<String> = [
        ".gradle", "build", ".cxx"
    ]

    private static let pythonArtifactNames: Set<String> = [
        ".venv", "venv", "__pycache__"
    ]

    public init() {}

    public func scan(
        roots: [URL],
        thresholds: ScanThresholds,
        pinnedRepoPaths: Set<String>,
        now: Date = Date()
    ) -> [RepoGroup] {
        var discoveredRepos: [URL] = []
        var seenPaths: Set<String> = []

        for root in roots {
            let standardized = root.standardizedFileURL
            findRepos(in: standardized, maxDepth: 4, currentDepth: 0, results: &discoveredRepos, seen: &seenPaths)
        }

        var groups: [RepoGroup] = []
        for repoURL in discoveredRepos {
            guard !hasNoCleanMarker(at: repoURL) else { continue }
            if let group = inspectRepo(
                at: repoURL,
                thresholds: thresholds,
                isPinned: pinnedRepoPaths.contains(repoURL.path),
                now: now
            ) {
                groups.append(group)
            }
        }

        return groups.sorted { lhs, rhs in
            if lhs.totalSizeBytes != rhs.totalSizeBytes {
                return lhs.totalSizeBytes > rhs.totalSizeBytes
            }
            return lhs.displayName.localizedCaseInsensitiveCompare(rhs.displayName) == .orderedAscending
        }
    }

    private func findRepos(
        in directory: URL,
        maxDepth: Int,
        currentDepth: Int,
        results: inout [URL],
        seen: inout Set<String>
    ) {
        let fm = FileManager.default
        guard currentDepth <= maxDepth else { return }

        if isRepoRoot(directory) {
            let path = directory.path
            if seen.insert(path).inserted {
                results.append(directory)
            }
            return
        }

        guard let children = try? fm.contentsOfDirectory(
            at: directory,
            includingPropertiesForKeys: [.isDirectoryKey, .isSymbolicLinkKey],
            options: [.skipsHiddenFiles]
        ) else {
            return
        }

        for child in children {
            let name = child.lastPathComponent
            if Self.skippedTraversalNames.contains(name) { continue }
            guard let values = try? child.resourceValues(forKeys: [.isDirectoryKey, .isSymbolicLinkKey]),
                  values.isDirectory == true,
                  values.isSymbolicLink != true
            else {
                continue
            }
            findRepos(in: child, maxDepth: maxDepth, currentDepth: currentDepth + 1, results: &results, seen: &seen)
        }
    }

    private func isRepoRoot(_ directory: URL) -> Bool {
        let fm = FileManager.default
        let markers = [
            ".git",
            "package.json",
            "Cargo.toml",
            "Package.swift",
            "pyproject.toml",
            "requirements.txt",
            "settings.gradle",
            "settings.gradle.kts",
            "build.gradle",
            "build.gradle.kts"
        ]
        return markers.contains { fm.fileExists(atPath: directory.appendingPathComponent($0).path) }
    }

    func excludeRepo(at repoURL: URL) throws {
        guard !hasNoCleanMarker(at: repoURL) else { return }
        try Data().write(to: repoURL.appendingPathComponent(".noclean"), options: .withoutOverwriting)
    }

    private func hasNoCleanMarker(at repoURL: URL) -> Bool {
        FileManager.default.fileExists(atPath: repoURL.appendingPathComponent(".noclean").path)
    }

    private func inspectRepo(
        at repoURL: URL,
        thresholds: ScanThresholds,
        isPinned: Bool,
        now: Date
    ) -> RepoGroup? {
        let lastActivity = computeLastActivityDate(in: repoURL)
        let artifactURLs = findArtifacts(in: repoURL)
        guard !artifactURLs.isEmpty else { return nil }

        let ageDays = max(0, Calendar.current.dateComponents([.day], from: lastActivity, to: now).day ?? 0)
        var items: [ArtifactItem] = []

        for (url, kind) in artifactURLs {
            let size = directorySize(at: url)
            guard size > 0 else { continue }
            let threshold = thresholds.maxAgeDays(for: kind)
            let isStale = ageDays >= threshold
            let relative = url.path.replacingOccurrences(of: repoURL.path + "/", with: "")
            items.append(
                ArtifactItem(
                    url: url,
                    relativePath: relative,
                    kind: kind,
                    sizeBytes: size,
                    isStale: isStale,
                    isSelected: isStale && !isPinned
                )
            )
        }

        guard !items.isEmpty else { return nil }
        items.sort { $0.sizeBytes > $1.sizeBytes }

        return RepoGroup(
            rootURL: repoURL,
            displayName: repoURL.lastPathComponent,
            parentPath: repoURL.deletingLastPathComponent().path,
            lastActivityDate: lastActivity,
            artifacts: items,
            isPinned: isPinned
        )
    }

    private func findArtifacts(in repoURL: URL) -> [(URL, ArtifactKind)] {
        var results: [(URL, ArtifactKind)] = []
        var seen: Set<String> = []
        scanArtifactsRecursively(in: repoURL, depth: 0, maxDepth: 4, results: &results, seen: &seen)
        return results
    }

    private func scanArtifactsRecursively(
        in directory: URL,
        depth: Int,
        maxDepth: Int,
        results: inout [(URL, ArtifactKind)],
        seen: inout Set<String>
    ) {
        guard depth <= maxDepth else { return }
        let fm = FileManager.default

        let hasPackageJSON = fm.fileExists(atPath: directory.appendingPathComponent("package.json").path)
        let hasCargoToml = fm.fileExists(atPath: directory.appendingPathComponent("Cargo.toml").path)
        let hasPackageSwift = fm.fileExists(atPath: directory.appendingPathComponent("Package.swift").path)
        let hasPython = fm.fileExists(atPath: directory.appendingPathComponent("pyproject.toml").path)
            || fm.fileExists(atPath: directory.appendingPathComponent("requirements.txt").path)
            || fm.fileExists(atPath: directory.appendingPathComponent("setup.py").path)
        let hasGradle = fm.fileExists(atPath: directory.appendingPathComponent("build.gradle").path)
            || fm.fileExists(atPath: directory.appendingPathComponent("build.gradle.kts").path)
            || fm.fileExists(atPath: directory.appendingPathComponent("settings.gradle").path)
            || fm.fileExists(atPath: directory.appendingPathComponent("settings.gradle.kts").path)

        guard let children = try? fm.contentsOfDirectory(
            at: directory,
            includingPropertiesForKeys: [.isDirectoryKey, .isSymbolicLinkKey],
            options: []
        ) else {
            return
        }

        for child in children {
            let name = child.lastPathComponent
            guard let values = try? child.resourceValues(forKeys: [.isDirectoryKey, .isSymbolicLinkKey]),
                  values.isDirectory == true,
                  values.isSymbolicLink != true
            else {
                continue
            }

            if name == ".git" { continue }

            if hasPackageJSON && Self.jsArtifactNames.contains(name) {
                if seen.insert(child.path).inserted {
                    results.append((child, .javascript))
                }
                continue
            }

            if hasCargoToml && name == "target" {
                if seen.insert(child.path).inserted {
                    results.append((child, .rust))
                }
                continue
            }

            if hasGradle && Self.androidArtifactNames.contains(name) {
                if seen.insert(child.path).inserted {
                    results.append((child, .android))
                }
                continue
            }

            if hasPackageSwift && name == ".build" {
                if seen.insert(child.path).inserted {
                    results.append((child, .swift))
                }
                continue
            }

            if hasPython && Self.pythonArtifactNames.contains(name) {
                if seen.insert(child.path).inserted {
                    results.append((child, .python))
                }
                continue
            }

            if Self.skippedTraversalNames.contains(name) {
                continue
            }

            // Recurse into monorepo packages / Android submodules (e.g. app/, packages/web/)
            scanArtifactsRecursively(
                in: child,
                depth: depth + 1,
                maxDepth: maxDepth,
                results: &results,
                seen: &seen
            )
        }
    }

    private func computeLastActivityDate(in repoURL: URL) -> Date {
        let fm = FileManager.default
        var newest = (try? repoURL.resourceValues(forKeys: [.contentModificationDateKey]).contentModificationDate) ?? .distantPast

        // Check .git/index and .git/HEAD as fast signals of recent git activity
        for gitFile in [".git/index", ".git/HEAD"] {
            let url = repoURL.appendingPathComponent(gitFile)
            if let date = try? url.resourceValues(forKeys: [.contentModificationDateKey]).contentModificationDate,
               date > newest {
                newest = date
            }
        }

        guard let enumerator = fm.enumerator(
            at: repoURL,
            includingPropertiesForKeys: [.isDirectoryKey, .contentModificationDateKey, .isSymbolicLinkKey],
            options: []
        ) else {
            return newest
        }

        var inspected = 0
        let maxInspected = 4000

        for case let fileURL as URL in enumerator {
            let name = fileURL.lastPathComponent
            if Self.skippedTraversalNames.contains(name) {
                enumerator.skipDescendants()
                continue
            }

            inspected += 1
            if inspected > maxInspected { break }

            if let values = try? fileURL.resourceValues(forKeys: [.contentModificationDateKey, .isSymbolicLinkKey]),
               values.isSymbolicLink != true,
               let modified = values.contentModificationDate,
               modified > newest {
                newest = modified
            }
        }

        return newest == .distantPast ? Date() : newest
    }

    public func directorySize(at url: URL) -> Int64 {
        let fm = FileManager.default
        guard let enumerator = fm.enumerator(
            at: url,
            includingPropertiesForKeys: [.isRegularFileKey, .totalFileAllocatedSizeKey, .fileSizeKey],
            options: []
        ) else {
            return 0
        }

        var total: Int64 = 0
        for case let fileURL as URL in enumerator {
            guard let values = try? fileURL.resourceValues(
                forKeys: [.isRegularFileKey, .totalFileAllocatedSizeKey, .fileSizeKey]
            ),
                  values.isRegularFile == true
            else {
                continue
            }
            let size = values.totalFileAllocatedSize ?? values.fileSize ?? 0
            total += Int64(size)
        }
        return total
    }
}
