import AppKit
import Foundation
import SwiftUI

@MainActor
public final class AppViewModel: ObservableObject {
    @Published public var config: AppConfig
    @Published public var repos: [RepoGroup] = []
    @Published public var systemItems: [SystemCleanupItem] = []
    @Published public var logEntries: [CleanupLogEntry] = []

    @Published public var isScanning: Bool = false
    @Published public var isCleaning: Bool = false
    @Published public var statusMessage: String = "Ready to scan"
    @Published var isSearchExpanded = false
    @Published public var searchQuery: String = ""
    @Published public var showConfirmClean: Bool = false
    @Published public var showLogSheet: Bool = false
    @Published public var collapsedRepoIDs: Set<String> = []
    @Published public var isRootExpanded: Bool = true
    @Published public var isReposSectionExpanded: Bool = true
    @Published public var isSystemSectionExpanded: Bool = true

    private let configStore = ConfigStore()
    private let scanner = RepoScanner()
    private let systemCleaner = SystemCleaner()

    public init() {
        self.config = configStore.load()
    }

    public func saveConfig() {
        configStore.save(config)
    }

    public func addWatchedFolder() {
        let panel = NSOpenPanel()
        panel.canChooseDirectories = true
        panel.canChooseFiles = false
        panel.allowsMultipleSelection = true
        panel.prompt = "Add Folder"
        panel.message = "Choose a root folder containing your repositories (e.g. ~/code)."

        if panel.runModal() == .OK {
            var changed = false
            for url in panel.urls {
                let path = url.standardizedFileURL.path
                if !config.watchedFolders.contains(path) {
                    config.watchedFolders.append(path)
                    changed = true
                }
            }
            if changed {
                saveConfig()
                scanNow()
            }
        }
    }

    public func removeWatchedFolder(_ path: String) {
        config.watchedFolders.removeAll { $0 == path }
        saveConfig()
        scanNow()
    }

    public func scanNow() {
        guard !isScanning else { return }
        isScanning = true
        statusMessage = "Scanning repositories and caches..."

        let roots = config.watchedFolders.map { URL(fileURLWithPath: $0) }
        let thresholds = config.thresholds
        let pinned = config.pinnedRepoPaths
        let scanner = self.scanner
        let systemCleaner = self.systemCleaner

        Task.detached(priority: .userInitiated) {
            let foundRepos = scanner.scan(roots: roots, thresholds: thresholds, pinnedRepoPaths: pinned)
            let foundSystem = systemCleaner.detectItems(nixGCDays: thresholds.nixGCDays)

            await MainActor.run {
                self.repos = foundRepos
                self.systemItems = foundSystem
                self.isScanning = false
                let totalArtifacts = foundRepos.reduce(0) { $0 + $1.artifacts.count }
                self.statusMessage = "Found \(totalArtifacts) artifact folders across \(foundRepos.count) repos"
            }
        }
    }

    public var filteredRepos: [RepoGroup] {
        repos.filter { repo in
            if config.showStaleOnly && !repo.hasStaleArtifacts {
                return false
            }
            if !searchQuery.isEmpty {
                let q = searchQuery.lowercased()
                let matchesName = repo.displayName.lowercased().contains(q)
                let matchesPath = repo.rootURL.path.lowercased().contains(q)
                if !matchesName && !matchesPath {
                    return false
                }
            }
            return true
        }
    }

    public var totalReclaimableBytes: Int64 {
        let repoBytes = repos.reduce(Int64(0)) { $0 + $1.totalSizeBytes }
        let sysBytes = systemItems.compactMap(\.estimatedSizeBytes).reduce(0, +)
        return repoBytes + sysBytes
    }

    public var selectedArtifactCount: Int {
        repos.reduce(0) { $0 + $1.artifacts.filter(\.isSelected).count }
    }

    public var selectedSystemCount: Int {
        systemItems.filter { $0.isAvailable && $0.isSelected }.count
    }

    public var selectedBytes: Int64 {
        let repoBytes = repos.reduce(Int64(0)) { $0 + $1.selectedSizeBytes }
        let sysBytes = systemItems
            .filter { $0.isAvailable && $0.isSelected }
            .compactMap(\.estimatedSizeBytes)
            .reduce(0, +)
        return repoBytes + sysBytes
    }

    public var hasSelection: Bool {
        selectedArtifactCount > 0 || selectedSystemCount > 0
    }

    public func toggleAllTargetsSelection() {
        let visibleIDs = Set(filteredRepos.map(\.id))
        let visibleArtifacts = filteredRepos.flatMap(\.artifacts)
        let availableSystem = systemItems.filter(\.isAvailable)

        let allReposSelected = visibleArtifacts.allSatisfy(\.isSelected)
        let allSystemSelected = availableSystem.allSatisfy(\.isSelected)
        let shouldSelect = !(allReposSelected && allSystemSelected)

        for rIdx in repos.indices where visibleIDs.contains(repos[rIdx].id) {
            for aIdx in repos[rIdx].artifacts.indices {
                repos[rIdx].artifacts[aIdx].isSelected = shouldSelect
            }
        }
        for sIdx in systemItems.indices where systemItems[sIdx].isAvailable {
            systemItems[sIdx].isSelected = shouldSelect
        }
    }

    public func toggleAllFilteredReposSelection() {
        let visibleIDs = Set(filteredRepos.map(\.id))
        let allSelected = filteredRepos.allSatisfy { repo in
            !repo.artifacts.isEmpty && repo.artifacts.allSatisfy(\.isSelected)
        }
        for rIdx in repos.indices where visibleIDs.contains(repos[rIdx].id) {
            for aIdx in repos[rIdx].artifacts.indices {
                repos[rIdx].artifacts[aIdx].isSelected = !allSelected
            }
        }
    }

    public func toggleAllSystemItemsSelection() {
        let available = systemItems.filter(\.isAvailable)
        guard !available.isEmpty else { return }
        let allSelected = available.allSatisfy(\.isSelected)
        for idx in systemItems.indices where systemItems[idx].isAvailable {
            systemItems[idx].isSelected = !allSelected
        }
    }

    public func toggleRepoSelection(repoID: String) {
        guard let idx = repos.firstIndex(where: { $0.id == repoID }) else { return }
        let allSelected = repos[idx].artifacts.allSatisfy(\.isSelected)
        for aIdx in repos[idx].artifacts.indices {
            repos[idx].artifacts[aIdx].isSelected = !allSelected
        }
    }

    public func toggleArtifactSelection(repoID: String, artifactID: String) {
        guard let rIdx = repos.firstIndex(where: { $0.id == repoID }),
              let aIdx = repos[rIdx].artifacts.firstIndex(where: { $0.id == artifactID })
        else { return }
        repos[rIdx].artifacts[aIdx].isSelected.toggle()
    }

    func excludeRepo(_ repo: RepoGroup) throws {
        guard !isScanning, !isCleaning else { return }
        try scanner.excludeRepo(at: repo.rootURL)
        repos.removeAll { $0.id == repo.id }
        collapsedRepoIDs.remove(repo.id)
        statusMessage = "Excluded \(repo.displayName) from cleanup"
    }

    public func togglePin(repoID: String) {
        guard let rIdx = repos.firstIndex(where: { $0.id == repoID }) else { return }
        repos[rIdx].isPinned.toggle()
        if repos[rIdx].isPinned {
            config.pinnedRepoPaths.insert(repoID)
            for aIdx in repos[rIdx].artifacts.indices {
                repos[rIdx].artifacts[aIdx].isSelected = false
            }
        } else {
            config.pinnedRepoPaths.remove(repoID)
        }
        saveConfig()
    }

    public func toggleSystemItem(_ kind: SystemCleanupKind) {
        guard let idx = systemItems.firstIndex(where: { $0.id == kind }),
              systemItems[idx].isAvailable
        else { return }
        systemItems[idx].isSelected.toggle()
    }

    public func selectAllStale() {
        for rIdx in repos.indices {
            let pinned = repos[rIdx].isPinned
            for aIdx in repos[rIdx].artifacts.indices {
                repos[rIdx].artifacts[aIdx].isSelected = !pinned && repos[rIdx].artifacts[aIdx].isStale
            }
        }
    }

    public func deselectAll() {
        for rIdx in repos.indices {
            for aIdx in repos[rIdx].artifacts.indices {
                repos[rIdx].artifacts[aIdx].isSelected = false
            }
        }
        for sIdx in systemItems.indices {
            systemItems[sIdx].isSelected = false
        }
    }

    public func revealInFinder(_ url: URL) {
        NSWorkspace.shared.activateFileViewerSelecting([url])
    }

    public func cleanSelected() {
        guard !isCleaning, hasSelection else { return }
        isCleaning = true
        statusMessage = "Cleaning selected items..."

        let artifactsToDelete = repos.flatMap { $0.artifacts.filter(\.isSelected) }
        let systemToRun = systemItems.filter { $0.isAvailable && $0.isSelected }
        let mode = config.cleanMode
        let nixDays = config.thresholds.nixGCDays
        let cleaner = self.systemCleaner

        Task.detached(priority: .userInitiated) {
            var newEntries: [CleanupLogEntry] = []

            for artifact in artifactsToDelete {
                let entry = cleaner.deleteDirectory(at: artifact.url, mode: mode, expectedSize: artifact.sizeBytes)
                newEntries.append(entry)
            }

            for sysItem in systemToRun {
                let entry = cleaner.runSystemCleanup(sysItem, mode: mode, nixGCDays: nixDays)
                newEntries.append(entry)
            }

            let freed = newEntries.compactMap(\.freedBytes).reduce(0, +)
            let failures = newEntries.filter { !$0.succeeded }.count

            await MainActor.run {
                self.logEntries.insert(contentsOf: newEntries, at: 0)
                self.isCleaning = false
                if failures == 0 {
                    self.statusMessage = "Cleaned \(newEntries.count) item(s), freed \(ByteFormatting.string(from: freed))"
                } else {
                    self.statusMessage = "Finished with \(failures) error(s). Check Activity Log."
                }
                self.scanNow()
            }
        }
    }
}
