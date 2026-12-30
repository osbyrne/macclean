import AppKit
import Foundation
import SwiftUI

@MainActor
final class MacCleanViewModel: ObservableObject {
    @Published var config = AppConfig()
    @Published var suggestedFolders: [String] = []
    @Published var appVersion: String = "0.11.2"
    @Published var installChannel: InstallChannel = .macOsApp
    @Published var installChannelDisplayName: String = "macOS App"
    @Published var supportsInAppInstall: Bool = true
    @Published var schedulerBackend: String = "launchd"
    @Published var homeDir: String? = FileManager.default.homeDirectoryForCurrentUser.path

    @Published var repos: [WorkerRepo] = []
    @Published var systemItems: [WorkerSystemItem] = []
    @Published var diskSpace: DiskSpace? = nil

    @Published var isScanning: Bool = false
    @Published var isCleaning: Bool = false
    @Published var hasInitialScan: Bool = false
    @Published var statusMessage: String = "Ready to scan"

    @Published var isSearchExpanded: Bool = false
    @Published var searchQuery: String = ""
    @Published var repoSort: RepoSort = .sizeDesc
    @Published var expandedRepoIDs: Set<String> = []
    @Published var isRootExpanded: Bool = true
    @Published var isReposSectionExpanded: Bool = true
    @Published var isSystemSectionExpanded: Bool = true

    @Published var lowDiskBannerDismissed: Bool = false
    @Published var notificationFeedback: (message: String, isError: Bool)? = nil
    @Published var customCronValid: Bool = true

    @Published var showSettings: Bool = false
    @Published var showConfirmClean: Bool = false
    @Published var showUpdateSheet: Bool = false
    @Published var pendingExcludeRepo: WorkerRepo? = nil
    @Published var excludeError: String? = nil

    @Published var updateStatus: UpdateStatus = .idle
    @Published var nixUpdate: NixUpdatePayload? = nil
    @Published var updateCopiedCommand: Bool = false

    let core = CoreClient()
    private var hasBootstrapped = false

    init() {
        Task {
            await bootstrap()
        }
    }

    // MARK: - Bootstrap

    func bootstrap() async {
        guard !hasBootstrapped else { return }
        hasBootstrapped = true
        do {
            let (state, _) = try await core.callDecoded(WorkerStatePayload.self, op: "get_state")
            applyState(state)
            await validateCustomCron(config.notifications.customCron)
            scanNow()
            if state.shouldAutoCheckUpdates {
                checkForUpdates(manual: false)
            }
        } catch {
            statusMessage = "Core error: \(error.localizedDescription)"
        }
    }

    private func applyState(_ state: WorkerStatePayload) {
        config = state.config
        suggestedFolders = state.suggestedFolders
        appVersion = state.appVersion
        installChannel = state.installChannel
        installChannelDisplayName = state.installChannelDisplayName
        supportsInAppInstall = state.supportsInAppInstall
        schedulerBackend = state.schedulerBackend
        homeDir = state.homeDir
    }

    // MARK: - Derived Collections & Metrics

    var filteredRepos: [WorkerRepo] {
        let query = searchQuery.trimmingCharacters(in: .whitespacesAndNewlines).lowercased()
        var list = repos.filter { repo in
            if config.showStaleOnly && !repo.hasStaleArtifacts {
                return false
            }
            if !query.isEmpty {
                let matchesName = repo.displayName.lowercased().contains(query)
                let matchesPath = repo.rootPath.lowercased().contains(query)
                if !matchesName && !matchesPath {
                    return false
                }
            }
            return true
        }

        switch repoSort {
        case .sizeDesc:
            list.sort { a, b in
                if a.totalSizeBytes != b.totalSizeBytes {
                    return a.totalSizeBytes > b.totalSizeBytes
                }
                if a.totalSharedCloneBytes != b.totalSharedCloneBytes {
                    return a.totalSharedCloneBytes > b.totalSharedCloneBytes
                }
                return a.displayName.localizedCaseInsensitiveCompare(b.displayName) == .orderedAscending
            }
        case .ageDesc:
            list.sort { a, b in
                if a.daysSinceActivity != b.daysSinceActivity {
                    return a.daysSinceActivity > b.daysSinceActivity
                }
                return a.totalSizeBytes > b.totalSizeBytes
            }
        case .nameAsc:
            list.sort { a, b in
                a.displayName.localizedCaseInsensitiveCompare(b.displayName) == .orderedAscending
            }
        }

        return list
    }

    var availableSystemItems: [WorkerSystemItem] {
        systemItems.filter(\.isAvailable)
    }

    var filteredReposTotalBytes: UInt64 {
        filteredRepos.reduce(0) { $0 + $1.totalSizeBytes }
    }

    var systemTotalBytes: UInt64 {
        systemItems.compactMap(\.estimatedSizeBytes).reduce(0, +)
    }

    var selectedArtifactCount: Int {
        filteredRepos.reduce(0) { $0 + $1.artifacts.filter(\.isSelected).count }
    }

    var selectedSystemCount: Int {
        systemItems.filter { $0.isAvailable && $0.isSelected }.count
    }

    var selectedBytes: UInt64 {
        let repoBytes = filteredRepos.reduce(0) { $0 + $1.selectedSizeBytes }
        let sysBytes = systemItems
            .filter { $0.isAvailable && $0.isSelected }
            .compactMap(\.estimatedSizeBytes)
            .reduce(0, +)
        return repoBytes + sysBytes
    }

    var selectedSharedCloneBytes: UInt64 {
        let repoShared = filteredRepos.reduce(0) { $0 + $1.selectedSharedCloneBytes }
        let sysShared = systemItems
            .filter { $0.isAvailable && $0.isSelected }
            .reduce(0) { $0 + $1.sharedCloneBytes }
        return repoShared + sysShared
    }

    var hasSelection: Bool {
        selectedArtifactCount > 0 || selectedSystemCount > 0
    }

    var areAllFilteredReposExpanded: Bool {
        let visible = filteredRepos
        return !visible.isEmpty && visible.allSatisfy { expandedRepoIDs.contains($0.id) }
    }

    var rootCheckboxState: TriState {
        let visible = filteredRepos
        let artifactTotal = visible.reduce(0) { $0 + $1.artifacts.count }
        let availableSys = availableSystemItems
        let total = artifactTotal + availableSys.count
        if total == 0 { return .unchecked }
        let selectedArtifacts = visible.reduce(0) { $0 + $1.artifacts.filter(\.isSelected).count }
        let selectedSys = availableSys.filter(\.isSelected).count
        let selected = selectedArtifacts + selectedSys
        if selected == 0 { return .unchecked }
        if selected == total { return .checked }
        return .indeterminate
    }

    var repositoriesCheckboxState: TriState {
        let visible = filteredRepos
        let total = visible.reduce(0) { $0 + $1.artifacts.count }
        if total == 0 { return .unchecked }
        let selected = visible.reduce(0) { $0 + $1.artifacts.filter(\.isSelected).count }
        if selected == 0 { return .unchecked }
        if selected == total { return .checked }
        return .indeterminate
    }

    var systemCheckboxState: TriState {
        let available = availableSystemItems
        if available.isEmpty { return .unchecked }
        let selected = available.filter(\.isSelected).count
        if selected == 0 { return .unchecked }
        if selected == available.count { return .checked }
        return .indeterminate
    }

    func repoCheckboxState(_ repo: WorkerRepo) -> TriState {
        let total = repo.artifacts.count
        if total == 0 { return .unchecked }
        let selected = repo.artifacts.filter(\.isSelected).count
        if selected == 0 { return .unchecked }
        if selected == total { return .checked }
        return .indeterminate
    }

    var isDiskSpaceLow: Bool {
        let notif = config.notifications
        guard notif.enabled, notif.lowDiskThresholdGb > 0, let ds = diskSpace else {
            return false
        }
        return ds.availableBytes < notif.lowDiskThresholdBytes
    }

    var totalReclaimableStaleBytes: UInt64 {
        let repoBytes = repos
            .filter { !$0.isPinned }
            .flatMap(\.artifacts)
            .filter(\.isStale)
            .reduce(0) { $0 + $1.sizeBytes }
        let sysBytes = systemItems
            .filter { $0.isAvailable }
            .compactMap(\.estimatedSizeBytes)
            .reduce(0, +)
        return repoBytes + sysBytes
    }

    var shouldShowToolbarUpdateButton: Bool {
        switch updateStatus {
        case .available(let rel, _):
            return config.updates.skippedVersion != rel.version
        case .downloading, .verifying, .installing, .openedInstaller:
            return true
        case .idle, .checking, .upToDate, .error:
            return false
        }
    }

    var canSelfInstallUpdate: Bool {
        guard supportsInAppInstall, let rel = updateStatus.release else {
            return false
        }
        return rel.asset != nil
    }

    // MARK: - Selection & Tree Controls

    func toggleAllTargetsSelection() {
        let visibleIDs = Set(filteredRepos.map(\.id))
        let shouldSelect = rootCheckboxState != .checked
        for i in repos.indices where visibleIDs.contains(repos[i].id) {
            for j in repos[i].artifacts.indices {
                repos[i].artifacts[j].isSelected = shouldSelect
            }
        }
        for i in systemItems.indices where systemItems[i].isAvailable {
            systemItems[i].isSelected = shouldSelect
        }
    }

    func toggleAllFilteredReposSelection() {
        let visibleIDs = Set(filteredRepos.map(\.id))
        let shouldSelect = repositoriesCheckboxState != .checked
        for i in repos.indices where visibleIDs.contains(repos[i].id) {
            for j in repos[i].artifacts.indices {
                repos[i].artifacts[j].isSelected = shouldSelect
            }
        }
    }

    func toggleAllSystemItemsSelection() {
        let shouldSelect = systemCheckboxState != .checked
        for i in systemItems.indices where systemItems[i].isAvailable {
            systemItems[i].isSelected = shouldSelect
        }
    }

    func toggleRepoSelection(_ repoID: String) {
        guard let idx = repos.firstIndex(where: { $0.id == repoID }) else { return }
        let allSelected = repos[idx].artifacts.allSatisfy(\.isSelected)
        for j in repos[idx].artifacts.indices {
            repos[idx].artifacts[j].isSelected = !allSelected
        }
    }

    func toggleArtifactSelection(repoID: String, artifactID: String) {
        guard let rIdx = repos.firstIndex(where: { $0.id == repoID }),
              let aIdx = repos[rIdx].artifacts.firstIndex(where: { $0.id == artifactID })
        else { return }
        repos[rIdx].artifacts[aIdx].isSelected.toggle()
    }

    func toggleRepoExpanded(_ repoID: String) {
        if !expandedRepoIDs.remove(repoID).map({ _ in true }).unwrapOrFalse {
            expandedRepoIDs.insert(repoID)
        }
    }

    func toggleExpandAllRepos() {
        let ids = filteredRepos.map(\.id)
        if areAllFilteredReposExpanded {
            for id in ids { expandedRepoIDs.remove(id) }
        } else {
            for id in ids { expandedRepoIDs.insert(id) }
        }
    }

    func toggleSystemItem(_ id: String) {
        guard let idx = systemItems.firstIndex(where: { $0.id == id }), systemItems[idx].isAvailable else {
            return
        }
        systemItems[idx].isSelected.toggle()
    }

    func togglePin(_ repoID: String) {
        guard let idx = repos.firstIndex(where: { $0.id == repoID }) else { return }
        repos[idx].isPinned.toggle()
        if repos[idx].isPinned {
            if !config.pinnedRepoPaths.contains(repoID) {
                config.pinnedRepoPaths.append(repoID)
            }
            for j in repos[idx].artifacts.indices {
                repos[idx].artifacts[j].isSelected = false
            }
        } else {
            config.pinnedRepoPaths.removeAll { $0 == repoID }
        }
        persistConfig()
    }

    func cycleRepoSort() {
        repoSort = repoSort.next()
    }

    // MARK: - Exclude (.noclean)

    func requestExcludeRepo(_ repo: WorkerRepo) {
        guard !isScanning && !isCleaning else { return }
        pendingExcludeRepo = repo
    }

    func confirmExcludeRepo() {
        guard let target = pendingExcludeRepo else { return }
        pendingExcludeRepo = nil
        Task {
            do {
                _ = try await core.call(op: "exclude_repo", params: ["rootPath": target.rootPath])
                repos.removeAll { $0.id == target.id }
                expandedRepoIDs.remove(target.id)
                statusMessage = "Excluded \(target.displayName) from cleanup"
            } catch {
                excludeError = error.localizedDescription
            }
        }
    }

    // MARK: - Scan & Clean

    private func measureNixStore() async -> UInt64? {
        struct Estimate: Decodable { let estimatedSizeBytes: UInt64? }
        let client = CoreClient()
        defer { client.shutdown() }
        let result = try? await client.callDecoded(Estimate.self, op: "nix_store_size")
        return result?.0.estimatedSizeBytes
    }

    func scanNow() {
        guard !isScanning else { return }
        isScanning = true
        hasInitialScan = true
        statusMessage = "Scanning repositories and caches..."

        Task { [weak self] in
            guard let self else { return }
            do {
                async let nixBytes = self.measureNixStore()
                let (payload, message) = try await self.core.callDecoded(
                    WorkerScanPayload.self,
                    op: "scan",
                    params: ["deferNixSize": true],
                    onProgress: { [weak self] data in
                        if let msg = data["message"] as? String {
                            Task { @MainActor in
                                if self?.isScanning == true {
                                    self?.statusMessage = msg
                                }
                            }
                        }
                    }
                )
                self.diskSpace = payload.diskSpace
                if payload.cancelled {
                    self.statusMessage = "Scan cancelled"
                } else {
                    self.repos = payload.repos
                    self.systemItems = payload.systemItems
                    if let index = self.systemItems.firstIndex(where: { $0.id == "nixStoreGc" }) {
                        self.statusMessage = "Measuring Nix store garbage..."
                        self.systemItems[index].estimatedSizeBytes = await nixBytes
                    }
                    self.statusMessage = message
                }
                self.isScanning = false
            } catch {
                self.isScanning = false
                self.statusMessage = "Scan failed: \(error.localizedDescription)"
            }
        }
    }

    func cleanSelected() {
        guard !isCleaning && hasSelection else { return }
        showConfirmClean = false
        isCleaning = true
        statusMessage = "Cleaning selected items..."

        let artifacts: [[String: Any]] = filteredRepos
            .flatMap { $0.artifacts.filter(\.isSelected) }
            .map { art in
                [
                    "path": art.path,
                    "relativePath": art.relativePath,
                    "sizeBytes": art.sizeBytes
                ]
            }
        let selectedSys = systemItems.filter { $0.isAvailable && $0.isSelected }
        let sysIDs: [String] = selectedSys.map(\.id)
        var sysSizes: [String: UInt64] = [:]
        for item in selectedSys {
            if let sz = item.estimatedSizeBytes {
                sysSizes[item.id] = sz
            }
        }

        Task { [weak self] in
            guard let self else { return }
            do {
                let (_, message) = try await self.core.callDecoded(
                    WorkerCleanPayload.self,
                    op: "clean",
                    params: [
                        "artifacts": artifacts,
                        "systemIds": sysIDs,
                        "systemSizes": sysSizes
                    ],
                    onProgress: { [weak self] data in
                        if let msg = data["message"] as? String {
                            Task { @MainActor in
                                if self?.isCleaning == true {
                                    self?.statusMessage = msg
                                }
                            }
                        }
                    }
                )
                self.isCleaning = false
                self.statusMessage = message
                self.scanNow()
            } catch {
                self.isCleaning = false
                self.statusMessage = "Cleanup failed: \(error.localizedDescription)"
            }
        }
    }

    // MARK: - Settings & Persistence

    func persistConfig(syncScheduler: Bool = false) {
        let cfg = config
        Task {
            do {
                let data = try JSONEncoder().encode(cfg)
                guard let dict = try JSONSerialization.jsonObject(with: data) as? [String: Any] else {
                    return
                }
                let (resp, _) = try await core.callDecoded(
                    SaveConfigResponsePayload.self,
                    op: "save_config",
                    params: [
                        "config": dict,
                        "syncScheduler": syncScheduler
                    ]
                )
                if syncScheduler {
                    if let err = resp.schedulerError {
                        notificationFeedback = (err, true)
                    } else if let msg = resp.schedulerMessage {
                        notificationFeedback = (msg, false)
                    }
                }
            } catch {
                if syncScheduler {
                    notificationFeedback = ("Save error: \(error.localizedDescription)", true)
                }
            }
        }
    }

    func chooseWatchedFolders() {
        let panel = NSOpenPanel()
        panel.canChooseFiles = false
        panel.canChooseDirectories = true
        panel.allowsMultipleSelection = true
        panel.prompt = "Add Folder"
        panel.message = "Choose a root folder containing your repositories (e.g. ~/code)."
        if panel.runModal() == .OK {
            var changed = false
            for url in panel.urls {
                let resolved = url.resolvingSymlinksInPath().path
                if !config.watchedFolders.contains(resolved) {
                    config.watchedFolders.append(resolved)
                    changed = true
                }
            }
            if changed {
                persistConfig()
                scanNow()
            }
        }
    }

    func addWatchedFolderPath(_ path: String) {
        guard !config.watchedFolders.contains(path) else { return }
        config.watchedFolders.append(path)
        persistConfig()
        scanNow()
    }

    func removeWatchedFolder(_ path: String) {
        config.watchedFolders.removeAll { $0 == path }
        persistConfig()
        scanNow()
    }

    func thresholdValue(for field: ThresholdField) -> Int {
        switch field {
        case .js: return config.thresholds.jsDays
        case .rust: return config.thresholds.rustDays
        case .android: return config.thresholds.androidDays
        case .swift: return config.thresholds.swiftDays
        case .python: return config.thresholds.pythonDays
        case .nixGc: return config.thresholds.nixGCDays
        }
    }

    func setThreshold(_ field: ThresholdField, days: Int) {
        let clamped = min(max(days, 1), 365)
        switch field {
        case .js: config.thresholds.jsDays = clamped
        case .rust: config.thresholds.rustDays = clamped
        case .android: config.thresholds.androidDays = clamped
        case .swift: config.thresholds.swiftDays = clamped
        case .python: config.thresholds.pythonDays = clamped
        case .nixGc: config.thresholds.nixGCDays = clamped
        }
        recomputeStaleness()
        persistConfig()
    }

    private func recomputeStaleness() {
        for i in repos.indices {
            for j in repos[i].artifacts.indices {
                let art = repos[i].artifacts[j]
                repos[i].artifacts[j].isStale = art.ageDays >= config.thresholds.maxAgeDays(for: art.kind)
            }
        }
        let nixDays = config.thresholds.nixGCDays
        for i in systemItems.indices where systemItems[i].id == "nixGc" {
            if systemItems[i].isAvailable {
                systemItems[i].subtitle = "Delete generations older than \(nixDays) days"
            }
            systemItems[i].commandDescription = "nix-collect-garbage --delete-older-than \(nixDays)d"
        }
    }

    func setShowStaleOnly(_ staleOnly: Bool) {
        guard config.showStaleOnly != staleOnly else { return }
        config.showStaleOnly = staleOnly
        persistConfig()
    }

    func setAutoCargoEnabled(_ enabled: Bool) {
        config.autoClean.cargoEnabled = enabled
        notificationFeedback = nil
        persistConfig(syncScheduler: true)
    }

    func setAutoCargoIntervalDays(_ days: Int) {
        config.autoClean.cargoIntervalDays = min(max(days, 1), 90)
        persistConfig()
    }

    func setNotificationsEnabled(_ enabled: Bool) {
        config.notifications.enabled = enabled
        lowDiskBannerDismissed = false
        notificationFeedback = nil
        persistConfig(syncScheduler: true)
    }

    func setLowDiskThresholdGB(_ gb: Int) {
        config.notifications.lowDiskThresholdGb = min(max(gb, 5), 500)
        lowDiskBannerDismissed = false
        persistConfig()
    }

    func setNotificationSchedule(_ schedule: NotificationSchedule) {
        config.notifications.schedule = schedule
        persistConfig()
    }

    func setCustomCron(_ expr: String) {
        config.notifications.customCron = expr
        Task {
            await validateCustomCron(expr)
            if customCronValid {
                persistConfig()
            }
        }
    }

    func validateCustomCron(_ expr: String) async {
        do {
            let (payload, _) = try await core.callDecoded(
                ValidateCronPayload.self,
                op: "validate_cron",
                params: ["expr": expr]
            )
            customCronValid = payload.valid
        } catch {
            customCronValid = false
        }
    }

    func setMinReclaimableGB(_ gb: Int) {
        config.notifications.minReclaimableGb = gb
        persistConfig()
    }

    func sendTestNotification() {
        var params: [String: Any] = ["reclaimableBytes": totalReclaimableStaleBytes]
        if let avail = diskSpace?.availableBytes {
            params["availableBytes"] = avail
        }
        Task {
            do {
                let resp = try await core.call(op: "send_test_notification", params: params)
                notificationFeedback = (resp.message, false)
            } catch {
                notificationFeedback = (error.localizedDescription, true)
            }
        }
    }

    // MARK: - OS Helpers

    func revealPath(_ path: String) {
        Task {
            _ = try? await core.call(op: "reveal_path", params: ["path": path])
        }
    }

    // MARK: - Software Updates

    func setAutoCheckUpdates(_ enabled: Bool) {
        config.updates.autoCheck = enabled
        persistConfig()
    }

    func openUpdateSheet() {
        updateCopiedCommand = false
        if installChannel == .nix {
            Task {
                if let (payload, _) = try? await core.callDecoded(NixUpdatePayload.self, op: "get_nix_update") {
                    nixUpdate = payload
                }
            }
        }
        showUpdateSheet = true
    }

    func checkForUpdates(manual: Bool) {
        guard !updateStatus.isBusy else { return }
        if manual && config.updates.skippedVersion != nil {
            config.updates.skippedVersion = nil
        }
        updateStatus = .checking

        Task {
            do {
                let (payload, _) = try await core.callDecoded(
                    CheckUpdatesPayload.self,
                    op: "check_updates",
                    params: ["manual": manual]
                )
                if payload.status == "available", let rel = payload.release {
                    updateStatus = .available(rel, canSelfInstall: payload.canSelfInstall ?? false)
                } else {
                    updateStatus = .upToDate(latestVersion: payload.latestVersion ?? appVersion)
                }
            } catch {
                if manual {
                    updateStatus = .error(release: nil, message: error.localizedDescription)
                } else {
                    updateStatus = .idle
                }
            }
        }
    }

    private var updateSession: URL?

    func startUpdateInstall() {
        guard !updateStatus.isBusy, canSelfInstallUpdate, let release = updateStatus.release else {
            return
        }
        let session = FileManager.default.temporaryDirectory.appendingPathComponent(UUID().uuidString)
        do {
            try FileManager.default.createDirectory(at: session, withIntermediateDirectories: false,
                                                    attributes: [.posixPermissions: 0o700])
        } catch {
            updateStatus = .error(release: release, message: error.localizedDescription)
            return
        }
        updateSession = session
        updateStatus = .downloading(release: release, downloadedBytes: 0, totalBytes: nil)
        Task {
            let monitor = Task { @MainActor in
                var previous = ""
                while !Task.isCancelled {
                    try? await Task.sleep(nanoseconds: 150_000_000)
                    guard !Task.isCancelled,
                          let phase = try? String(contentsOf: session.appendingPathComponent("phase"), encoding: .utf8),
                          phase != previous else { continue }
                    previous = phase
                    if phase == "verifying" { self.updateStatus = .verifying(release) }
                    if phase == "installing" { self.updateStatus = .installing(release) }
                }
            }
            defer {
                monitor.cancel()
                updateSession = nil
                try? FileManager.default.removeItem(at: session)
            }
            do {
                let (payload, _) = try await self.core.callDecoded(
                    InstallUpdatePayload.self,
                    op: "install_update",
                    params: ["release": ["version": release.version], "session": session.path,
                             "parentPid": Int(ProcessInfo.processInfo.processIdentifier)]
                )
                switch payload.outcome {
                case "restarting":
                    self.statusMessage = "Installing update and restarting..."
                    NSApp.terminate(nil)
                case "openedInstaller":
                    self.updateStatus = .openedInstaller(
                        release: release,
                        installerPath: payload.installerPath ?? ""
                    )
                case "cancelled":
                    self.updateStatus = .available(release, canSelfInstall: self.canSelfInstallUpdate)
                default:
                    break
                }
            } catch {
                self.updateStatus = .error(release: release, message: error.localizedDescription)
            }
        }
    }

    func cancelUpdateInstall() {
        guard let session = updateSession else { return }
        do { try Data().write(to: session.appendingPathComponent("cancel")) }
        catch { statusMessage = error.localizedDescription }
    }

    func skipAvailableUpdate() {
        if let rel = updateStatus.release {
            config.updates.skippedVersion = rel.version
            persistConfig()
        }
        showUpdateSheet = false
    }

    func openNixAppStore() {
        Task {
            do {
                _ = try await core.call(op: "open_nix_app_store")
            } catch {
                updateStatus = .error(release: updateStatus.release, message: error.localizedDescription)
            }
        }
    }

    func copyToClipboard(_ text: String) {
        let pb = NSPasteboard.general
        pb.clearContents()
        pb.setString(text, forType: .string)
        updateCopiedCommand = true
    }
}

private extension Optional where Wrapped == Bool {
    var unwrapOrFalse: Bool { self ?? false }
}
