import AppKit
import SwiftUI

struct ContentView: View {
    @ObservedObject var viewModel: MacCleanViewModel
    @FocusState private var searchFieldFocused: Bool

    var body: some View {
        VStack(spacing: 0) {
            ScrollView {
                VStack(spacing: 12) {
                    if viewModel.isDiskSpaceLow && !viewModel.lowDiskBannerDismissed {
                        lowDiskBanner
                    }
                    cleanupTargetsCard
                }
                .padding(.horizontal, 20)
                .padding(.top, 10)
                .padding(.bottom, 16)
            }

            Divider()

            footerBar
        }
        .frame(minWidth: 760, minHeight: 520)
        .background(Color(nsColor: .windowBackgroundColor))
        .navigationTitle("MacClean")
        .navigationSubtitle(viewModel.statusMessage)
        .toolbar {
            ToolbarItemGroup(placement: .primaryAction) {
                if viewModel.shouldShowToolbarUpdateButton {
                    toolbarUpdateButton
                }

                if viewModel.isSearchExpanded {
                    HStack(spacing: 6) {
                        Image(systemName: "magnifyingglass")
                            .foregroundStyle(.secondary)
                            .font(.caption)
                        TextField("Filter repos...", text: $viewModel.searchQuery)
                            .textFieldStyle(.plain)
                            .frame(width: 155)
                            .focused($searchFieldFocused)
                            .onExitCommand {
                                viewModel.searchQuery = ""
                                viewModel.isSearchExpanded = false
                            }
                        Button {
                            viewModel.searchQuery = ""
                            viewModel.isSearchExpanded = false
                        } label: {
                            Image(systemName: "xmark.circle.fill")
                                .foregroundStyle(.secondary)
                        }
                        .buttonStyle(.plain)
                        .help("Clear and close search")
                    }
                    .padding(.horizontal, 8)
                    .padding(.vertical, 4)
                    .background(
                        Capsule()
                            .fill(Color(nsColor: .controlBackgroundColor))
                            .overlay(Capsule().stroke(Color(nsColor: .separatorColor), lineWidth: 1))
                    )
                } else {
                    Button {
                        viewModel.isSearchExpanded = true
                        searchFieldFocused = true
                    } label: {
                        Image(systemName: "magnifyingglass")
                    }
                    .help("Filter repositories (⌘F)")
                }

                if viewModel.isScanning || viewModel.isCleaning {
                    HStack(spacing: 6) {
                        ProgressView()
                            .controlSize(.small)
                        Button("Cancel") {
                            viewModel.cancelActiveOperation()
                        }
                        .controlSize(.small)
                    }
                } else {
                    Button {
                        viewModel.scanNow()
                    } label: {
                        Image(systemName: "arrow.clockwise")
                    }
                    .disabled(viewModel.config.watchedFolders.isEmpty)
                    .help("Rescan watched folders (⌘R)")
                }

                Button {
                    viewModel.showSettings = true
                } label: {
                    Image(systemName: "gearshape")
                }
                .help("Settings (⌘,)")
            }
        }
        .sheet(isPresented: $viewModel.showSettings) {
            SettingsView(viewModel: viewModel)
        }
        .sheet(isPresented: $viewModel.showConfirmClean) {
            ConfirmCleanSheet(viewModel: viewModel)
        }
        .sheet(isPresented: $viewModel.showUpdateSheet) {
            UpdateSheet(viewModel: viewModel)
        }
        .alert(
            "Never clean this repo?",
            isPresented: Binding(
                get: { viewModel.pendingExcludeRepo != nil },
                set: { if !$0 { viewModel.pendingExcludeRepo = nil } }
            )
        ) {
            Button("Cancel", role: .cancel) {
                viewModel.pendingExcludeRepo = nil
            }
            Button("Add .noclean") {
                viewModel.confirmExcludeRepo()
            }
        } message: {
            Text(
                "MacClean will add an empty .noclean file to \(viewModel.pendingExcludeRepo?.rootPath ?? ""). Git may show it as untracked. MacClean will skip this repo until you remove the file and scan again."
            )
        }
        .alert(
            "Couldn't add .noclean",
            isPresented: Binding(
                get: { viewModel.excludeError != nil },
                set: { if !$0 { viewModel.excludeError = nil } }
            )
        ) {
            Button("OK") { viewModel.excludeError = nil }
        } message: {
            Text(viewModel.excludeError ?? "")
        }
        .onChange(of: viewModel.isSearchExpanded) { _, expanded in
            if expanded {
                searchFieldFocused = true
            }
        }
    }

    // MARK: - Toolbar Update Pill

    @ViewBuilder
    private var toolbarUpdateButton: some View {
        switch viewModel.updateStatus {
        case .available(let rel, _):
            let label = viewModel.canSelfInstallUpdate ? "Update v\(rel.version)" : "v\(rel.version) available"
            Button {
                viewModel.openUpdateSheet()
            } label: {
                Label(label, systemImage: "arrow.up.circle.fill")
                    .font(.caption.weight(.semibold))
            }
            .buttonStyle(.borderedProminent)
            .controlSize(.small)
        case .downloading, .verifying, .installing:
            let label: String = {
                switch viewModel.updateStatus {
                case .verifying: return "Verifying..."
                case .installing: return "Installing..."
                default: return "Updating..."
                }
            }()
            Button {
                viewModel.openUpdateSheet()
            } label: {
                HStack(spacing: 5) {
                    ProgressView().controlSize(.mini)
                    Text(label).font(.caption)
                }
            }
            .controlSize(.small)
        case .openedInstaller:
            Button {
                viewModel.openUpdateSheet()
            } label: {
                Label("Installer ready", systemImage: "checkmark.circle.fill")
                    .font(.caption.weight(.semibold))
                    .foregroundStyle(.green)
            }
            .controlSize(.small)
        default:
            EmptyView()
        }
    }

    // MARK: - Low Disk Banner

    private var lowDiskBanner: some View {
        let free = viewModel.diskSpace.map { formatBytes($0.availableBytes) } ?? ""
        let thresh = viewModel.config.notifications.lowDiskThresholdGb
        let reclaimable = viewModel.totalReclaimableStaleBytes
        let msg = reclaimable > 0
            ? "Low disk space: \(free) free (below \(thresh) GB threshold). \(formatBytes(reclaimable)) stale ready to clean."
            : "Low disk space: \(free) free (below \(thresh) GB threshold)."

        return HStack(spacing: 10) {
            Image(systemName: "exclamationmark.triangle.fill")
                .foregroundStyle(.orange)
            Text(msg)
                .font(.callout)
                .frame(maxWidth: .infinity, alignment: .leading)
            Button("Configure") {
                viewModel.showSettings = true
            }
            .controlSize(.small)
            Button {
                viewModel.lowDiskBannerDismissed = true
            } label: {
                Image(systemName: "xmark")
                    .foregroundStyle(.secondary)
            }
            .buttonStyle(.plain)
            .help("Dismiss low disk warning")
        }
        .padding(.horizontal, 12)
        .padding(.vertical, 9)
        .background(
            RoundedRectangle(cornerRadius: 10)
                .fill(Color.orange.opacity(0.12))
                .overlay(
                    RoundedRectangle(cornerRadius: 10)
                        .stroke(Color.orange.opacity(0.32), lineWidth: 1)
                )
        )
    }

    // MARK: - Targets Card

    private var cleanupTargetsCard: some View {
        let filtered = viewModel.filteredRepos
        let filteredTotal = viewModel.filteredReposTotalBytes
        let sysTotal = viewModel.systemTotalBytes
        let hasAvailableSys = !viewModel.availableSystemItems.isEmpty

        return VStack(spacing: 0) {
            // Root row
            HStack(spacing: 10) {
                DisclosureChevron(isExpanded: viewModel.isRootExpanded) {
                    viewModel.isRootExpanded.toggle()
                }
                TriStateCheckbox(
                    state: viewModel.rootCheckboxState,
                    disabled: filtered.isEmpty && !hasAvailableSys,
                    action: { viewModel.toggleAllTargetsSelection() }
                )
                Image(systemName: "sparkles")
                    .foregroundStyle(Color.accentColor)
                Text("All Cleanup Targets")
                    .font(.headline)
                Spacer()
                Text(formatBytes(filteredTotal + sysTotal))
                    .font(.subheadline.weight(.semibold).monospacedDigit())
                    .foregroundStyle(.secondary)
            }
            .padding(.horizontal, 14)
            .padding(.vertical, 12)
            .contentShape(Rectangle())
            .onTapGesture { viewModel.isRootExpanded.toggle() }

            if viewModel.isRootExpanded {
                Divider()
                repositoriesSection(filtered: filtered, totalBytes: filteredTotal)
                Divider().padding(.leading, 32)
                systemSection(totalBytes: sysTotal)
            }
        }
        .background(
            RoundedRectangle(cornerRadius: 12)
                .fill(Color(nsColor: .controlBackgroundColor))
                .overlay(
                    RoundedRectangle(cornerRadius: 12)
                        .stroke(Color(nsColor: .separatorColor), lineWidth: 1)
                )
        )
        .clipShape(RoundedRectangle(cornerRadius: 12))
    }

    // MARK: - Repositories Section

    @ViewBuilder
    private func repositoriesSection(filtered: [WorkerRepo], totalBytes: UInt64) -> some View {
        VStack(spacing: 0) {
            HStack(spacing: 10) {
                DisclosureChevron(isExpanded: viewModel.isReposSectionExpanded) {
                    viewModel.isReposSectionExpanded.toggle()
                }
                TriStateCheckbox(
                    state: viewModel.repositoriesCheckboxState,
                    disabled: filtered.isEmpty,
                    action: { viewModel.toggleAllFilteredReposSelection() }
                )
                Image(systemName: "folder.fill")
                    .foregroundStyle(Color.accentColor)
                Text("Repositories")
                    .font(.subheadline.weight(.semibold))
                CountPill(count: filtered.count)
                Spacer()

                Picker("", selection: Binding(
                    get: { viewModel.config.showStaleOnly },
                    set: { viewModel.setShowStaleOnly($0) }
                )) {
                    Text("Stale").tag(true)
                    Text("All").tag(false)
                }
                .pickerStyle(.segmented)
                .labelsHidden()
                .frame(width: 112)
                .controlSize(.small)

                Button {
                    viewModel.cycleRepoSort()
                } label: {
                    Label(viewModel.repoSort.rawValue, systemImage: "arrow.up.arrow.down")
                        .font(.caption)
                }
                .buttonStyle(.borderless)
                .help("Cycle sort order (Largest / Oldest / Name)")

                Button(viewModel.areAllFilteredReposExpanded ? "Collapse" : "Expand") {
                    viewModel.toggleExpandAllRepos()
                }
                .buttonStyle(.borderless)
                .font(.caption)
                .disabled(filtered.isEmpty)

                Text(formatBytes(totalBytes))
                    .font(.callout.monospacedDigit())
                    .foregroundStyle(.secondary)
                    .frame(minWidth: 68, alignment: .trailing)
            }
            .padding(.leading, 32)
            .padding(.trailing, 14)
            .padding(.vertical, 9)
            .contentShape(Rectangle())
            .onTapGesture { viewModel.isReposSectionExpanded.toggle() }

            if viewModel.isReposSectionExpanded {
                if filtered.isEmpty {
                    emptyReposView
                } else {
                    let maxRepoBytes = max(1, filtered.map(\.totalSizeBytes).max() ?? 1)
                    ForEach(Array(filtered.enumerated()), id: \.element.id) { idx, repo in
                        repoRow(repo, maxBytes: maxRepoBytes)
                        if idx < filtered.count - 1 {
                            Divider().padding(.leading, 50)
                        }
                    }
                }
            }
        }
    }

    @ViewBuilder
    private func repoRow(_ repo: WorkerRepo, maxBytes: UInt64) -> some View {
        let isExpanded = viewModel.expandedRepoIDs.contains(repo.id)
        let total = repo.totalSizeBytes
        let selected = repo.selectedSizeBytes
        let shared = repo.totalSharedCloneBytes
        let hasStale = repo.hasStaleArtifacts
        let sizeText = (selected > 0 && selected < total)
            ? "\(formatBytes(selected)) / \(formatBytes(total))"
            : formatBytes(total)

        VStack(spacing: 0) {
            HStack(spacing: 10) {
                DisclosureChevron(isExpanded: isExpanded) {
                    viewModel.toggleRepoExpanded(repo.id)
                }
                TriStateCheckbox(
                    state: viewModel.repoCheckboxState(repo),
                    disabled: false,
                    action: { viewModel.toggleRepoSelection(repo.id) }
                )

                VStack(alignment: .leading, spacing: 2) {
                    HStack(spacing: 6) {
                        Text(repo.displayName)
                            .font(.body.weight(.medium))
                        if repo.isPinned {
                            BadgePill(text: "Pinned", color: .orange)
                        }
                        if shared > 0 && !isExpanded {
                            BadgePill(text: "+\(formatBytes(shared)) cloned", color: .secondary)
                        }
                        if !isExpanded {
                            ForEach(uniqueKinds(in: repo.artifacts), id: \.self) { kind in
                                BadgePill(text: kind.displayName, color: .accentColor)
                            }
                            if repo.artifacts.count > 1 {
                                Text("\(repo.artifacts.count) folders")
                                    .font(.caption)
                                    .foregroundStyle(.secondary)
                            }
                        }
                    }
                    Text(abbreviateHome(repo.parentPath, homeDir: viewModel.homeDir))
                        .font(.caption)
                        .foregroundStyle(.secondary)
                }

                Spacer()

                Text("\(repo.daysSinceActivity)d ago")
                    .font(.caption.monospacedDigit())
                    .padding(.horizontal, 8)
                    .padding(.vertical, 2)
                    .background(
                        Capsule().fill(hasStale ? Color.orange.opacity(0.15) : Color.secondary.opacity(0.12))
                    )
                    .foregroundStyle(hasStale ? Color.orange : Color.secondary)

                SizeProportionBar(
                    ratio: Double(total) / Double(maxBytes),
                    tint: hasStale ? .accentColor : .secondary
                )

                Text(sizeText)
                    .font(.callout.weight(.medium).monospacedDigit())
                    .frame(minWidth: 74, alignment: .trailing)

                Button {
                    viewModel.requestExcludeRepo(repo)
                } label: {
                    Image(systemName: "eye.slash")
                        .foregroundStyle(.secondary)
                }
                .buttonStyle(.borderless)
                .disabled(viewModel.isScanning || viewModel.isCleaning)
                .help("Never clean (add .noclean file)")

                Button {
                    viewModel.togglePin(repo.id)
                } label: {
                    Image(systemName: repo.isPinned ? "pin.fill" : "pin")
                        .foregroundStyle(repo.isPinned ? Color.orange : Color.secondary)
                }
                .buttonStyle(.borderless)
                .help(repo.isPinned ? "Unpin repo" : "Pin repo (never auto-select)")
            }
            .padding(.leading, 50)
            .padding(.trailing, 14)
            .padding(.vertical, 9)
            .contentShape(Rectangle())
            .onTapGesture { viewModel.toggleRepoExpanded(repo.id) }

            if isExpanded {
                VStack(spacing: 0) {
                    ForEach(repo.artifacts) { art in
                        HStack(spacing: 9) {
                            TriStateCheckbox(
                                state: art.isSelected ? .checked : .unchecked,
                                disabled: false,
                                action: { viewModel.toggleArtifactSelection(repoID: repo.id, artifactID: art.id) }
                            )
                            Image(systemName: art.kind.symbolName)
                                .font(.caption)
                                .foregroundStyle(.secondary)
                            Text(art.relativePath)
                                .font(.system(.callout, design: .monospaced))
                            BadgePill(text: art.kindDisplayName, color: .accentColor)
                            if !art.isStale {
                                BadgePill(text: "Recent", color: .green)
                            }
                            if art.sharedCloneBytes > 0 {
                                BadgePill(text: "+\(formatBytes(art.sharedCloneBytes)) APFS cloned", color: .secondary)
                            }
                            Spacer()
                            Text(formatBytes(art.sizeBytes))
                                .font(.callout.monospacedDigit())
                                .foregroundStyle(.secondary)
                            Button {
                                viewModel.revealPath(art.path)
                            } label: {
                                Image(systemName: "arrow.up.right.square")
                                    .foregroundStyle(.secondary)
                            }
                            .buttonStyle(.borderless)
                            .help("Reveal in Finder")
                        }
                        .padding(.leading, 96)
                        .padding(.trailing, 14)
                        .padding(.vertical, 6)
                        .contentShape(Rectangle())
                        .onTapGesture {
                            viewModel.toggleArtifactSelection(repoID: repo.id, artifactID: art.id)
                        }
                    }
                }
                .padding(.bottom, 6)
            }
        }
    }

    private func uniqueKinds(in artifacts: [WorkerArtifact]) -> [ArtifactKind] {
        var seen: [ArtifactKind] = []
        for art in artifacts where !seen.contains(art.kind) {
            seen.append(art.kind)
        }
        return seen
    }

    // MARK: - Empty Repositories State

    private var emptyReposView: some View {
        let query = viewModel.searchQuery.trimmingCharacters(in: .whitespacesAndNewlines)
        let headline: String
        let hint: String
        if viewModel.isScanning {
            headline = "Scanning..."
            hint = "Inspecting repositories and caches..."
        } else if viewModel.config.watchedFolders.isEmpty {
            headline = "Choose folders to scan"
            hint = "Pick a parent folder containing your repositories to start."
        } else if !query.isEmpty {
            headline = "No repositories match your filter"
            hint = "Try clearing the search query."
        } else if viewModel.config.showStaleOnly && !viewModel.repos.isEmpty {
            headline = "All repositories are active"
            hint = "Switch to All to inspect recently active repositories."
        } else {
            headline = "No matching build artifacts found"
            hint = "Try adding another watched folder or rescanning."
        }

        return VStack(spacing: 8) {
            Image(systemName: viewModel.isScanning ? "magnifyingglass" : "checkmark.circle")
                .font(.title2)
                .foregroundStyle(.secondary)
            Text(headline)
                .font(.headline)
            Text(hint)
                .font(.callout)
                .foregroundStyle(.secondary)

            if !viewModel.isScanning {
                if viewModel.config.watchedFolders.isEmpty {
                    HStack(spacing: 8) {
                        Button {
                            viewModel.chooseWatchedFolders()
                        } label: {
                            Label("Add Folder...", systemImage: "plus")
                        }
                        .buttonStyle(.borderedProminent)
                        .controlSize(.small)

                        ForEach(Array(viewModel.suggestedFolders.prefix(3)), id: \.self) { folder in
                            Button("+ \(abbreviateHome(folder, homeDir: viewModel.homeDir))") {
                                viewModel.addWatchedFolderPath(folder)
                            }
                            .controlSize(.small)
                        }
                    }
                    .padding(.top, 4)
                } else if !query.isEmpty {
                    Button("Clear filter") {
                        viewModel.searchQuery = ""
                        viewModel.isSearchExpanded = false
                    }
                    .controlSize(.small)
                    .padding(.top, 4)
                } else if viewModel.config.showStaleOnly && !viewModel.repos.isEmpty {
                    Button("Show all repositories (\(viewModel.repos.count))") {
                        viewModel.setShowStaleOnly(false)
                    }
                    .controlSize(.small)
                    .padding(.top, 4)
                }
            }
        }
        .frame(maxWidth: .infinity)
        .padding(.vertical, 28)
        .padding(.horizontal, 20)
    }

    // MARK: - System Section

    @ViewBuilder
    private func systemSection(totalBytes: UInt64) -> some View {
        let available = viewModel.availableSystemItems

        VStack(spacing: 0) {
            HStack(spacing: 10) {
                DisclosureChevron(isExpanded: viewModel.isSystemSectionExpanded) {
                    viewModel.isSystemSectionExpanded.toggle()
                }
                TriStateCheckbox(
                    state: viewModel.systemCheckboxState,
                    disabled: available.isEmpty,
                    action: { viewModel.toggleAllSystemItemsSelection() }
                )
                Image(systemName: "wrench.and.screwdriver.fill")
                    .foregroundStyle(Color.accentColor)
                Text("System & Package Managers")
                    .font(.subheadline.weight(.semibold))
                CountPill(count: available.count)
                Spacer()
                if totalBytes > 0 {
                    Text(formatBytes(totalBytes))
                        .font(.callout.monospacedDigit())
                        .foregroundStyle(.secondary)
                }
            }
            .padding(.leading, 32)
            .padding(.trailing, 14)
            .padding(.vertical, 10)
            .contentShape(Rectangle())
            .onTapGesture { viewModel.isSystemSectionExpanded.toggle() }

            if viewModel.isSystemSectionExpanded {
                if available.isEmpty {
                    Text(
                        viewModel.isScanning
                            ? "Checking package manager caches..."
                            : "No package manager caches or cleanup tools detected."
                    )
                    .font(.callout)
                    .foregroundStyle(.secondary)
                    .frame(maxWidth: .infinity, alignment: .leading)
                    .padding(.leading, 78)
                    .padding(.trailing, 14)
                    .padding(.vertical, 14)
                } else {
                    let maxSysBytes = max(1, available.compactMap(\.estimatedSizeBytes).max() ?? 1)
                    ForEach(Array(available.enumerated()), id: \.element.id) { idx, item in
                        systemItemRow(item, maxBytes: maxSysBytes)
                        if idx < available.count - 1 {
                            Divider().padding(.leading, 78)
                        }
                    }
                }
            }
        }
    }

    private func systemItemRow(_ item: WorkerSystemItem, maxBytes: UInt64) -> some View {
        let showSubtitle = !item.subtitle.isEmpty && !item.commandDescription.contains(item.subtitle)
        return HStack(spacing: 10) {
            TriStateCheckbox(
                state: item.isSelected ? .checked : .unchecked,
                disabled: !item.isAvailable,
                action: { viewModel.toggleSystemItem(item.id) }
            )

            VStack(alignment: .leading, spacing: 2) {
                HStack(spacing: 6) {
                    Text(item.title)
                        .font(.body.weight(.medium))
                    if item.isCliTask {
                        BadgePill(text: "CLI", color: .orange)
                    }
                    if item.sharedCloneBytes > 0 {
                        BadgePill(text: "+\(formatBytes(item.sharedCloneBytes)) APFS cloned", color: .secondary)
                    }
                }
                if showSubtitle {
                    Text(item.subtitle)
                        .font(.caption)
                        .foregroundStyle(.secondary)
                }
                Text(item.commandDescription)
                    .font(.system(.caption, design: .monospaced))
                    .foregroundStyle(.secondary)
            }

            Spacer()

            if let size = item.estimatedSizeBytes {
                SizeProportionBar(ratio: Double(size) / Double(maxBytes), tint: .accentColor)
                Text(formatBytes(size))
                    .font(.callout.weight(.medium).monospacedDigit())
                    .frame(minWidth: 74, alignment: .trailing)
            } else {
                Text("CLI task")
                    .font(.caption)
                    .foregroundStyle(.secondary)
            }
        }
        .padding(.leading, 78)
        .padding(.trailing, 14)
        .padding(.vertical, 9)
        .contentShape(Rectangle())
        .onTapGesture { viewModel.toggleSystemItem(item.id) }
    }

    // MARK: - Footer Bar

    private var footerBar: some View {
        let selectedCount = viewModel.selectedArtifactCount + viewModel.selectedSystemCount
        let selectedBytes = viewModel.selectedBytes
        let summaryText = selectedCount > 0
            ? "\(formatBytes(selectedBytes)) selected (\(selectedCount) item\(selectedCount == 1 ? "" : "s"))"
            : "\(formatBytes(0)) selected"

        return HStack(spacing: 10) {
            Text(summaryText)
                .font(.headline.monospacedDigit())

            Button {
                let next: CleanMode = viewModel.config.cleanMode == .moveToTrash
                    ? .deletePermanently
                    : .moveToTrash
                viewModel.setCleanMode(next)
            } label: {
                BadgePill(
                    text: viewModel.config.cleanMode.displayName,
                    color: viewModel.config.cleanMode == .deletePermanently ? .orange : .secondary
                )
            }
            .buttonStyle(.plain)
            .help("Click to switch between Move to Trash and Delete Permanently")

            if let ds = viewModel.diskSpace {
                let diskText: String = {
                    if viewModel.config.cleanMode == .deletePermanently && selectedBytes > 0 {
                        return "\(formatBytes(ds.availableBytes)) -> \(formatBytes(ds.availableBytes + selectedBytes)) free"
                    }
                    return "\(formatBytes(ds.availableBytes)) free"
                }()
                Text(diskText)
                    .font(.caption.monospacedDigit())
                    .foregroundStyle(viewModel.isDiskSpaceLow ? Color.orange : Color.secondary)
            }

            if viewModel.config.notifications.enabled {
                let hint: String = {
                    switch viewModel.config.notifications.schedule {
                    case .off: return "· Low-disk alerts active"
                    case .daily: return "· Daily check active"
                    case .weekly: return "· Weekly check active"
                    case .custom: return "· Custom cron active"
                    }
                }()
                Text(hint)
                    .font(.caption)
                    .foregroundStyle(.secondary)
            }

            Spacer()

            if viewModel.lastCleanupTrashed && !viewModel.isCleaning {
                Button("Open Trash") {
                    viewModel.openTrash()
                }
            }

            Button {
                viewModel.showConfirmClean = true
            } label: {
                Label(
                    viewModel.isCleaning ? "Cleaning..." : "Clean Selected",
                    systemImage: "trash"
                )
            }
            .buttonStyle(.borderedProminent)
            .tint(viewModel.config.cleanMode == .deletePermanently ? .red : .accentColor)
            .disabled(!viewModel.hasSelection || viewModel.isCleaning || viewModel.isScanning)
        }
        .padding(.horizontal, 20)
        .padding(.vertical, 12)
        .background(Color(nsColor: .windowBackgroundColor))
    }
}

// MARK: - Reusable Native Controls

struct TriStateCheckbox: View {
    let state: TriState
    let disabled: Bool
    let action: () -> Void

    var body: some View {
        Button(action: action) {
            Image(systemName: symbolName)
                .font(.system(size: 15, weight: .medium))
                .foregroundStyle(foreground)
        }
        .buttonStyle(.plain)
        .disabled(disabled)
    }

    private var symbolName: String {
        switch state {
        case .unchecked: return "square"
        case .indeterminate: return "minus.square.fill"
        case .checked: return "checkmark.square.fill"
        }
    }

    private var foreground: Color {
        if disabled { return .secondary.opacity(0.4) }
        switch state {
        case .unchecked: return .secondary
        case .indeterminate, .checked: return .accentColor
        }
    }
}

struct DisclosureChevron: View {
    let isExpanded: Bool
    let action: () -> Void

    var body: some View {
        Button(action: action) {
            Image(systemName: isExpanded ? "chevron.down" : "chevron.right")
                .font(.system(size: 11, weight: .semibold))
                .foregroundStyle(.secondary)
                .frame(width: 16, height: 16)
        }
        .buttonStyle(.plain)
    }
}

struct CountPill: View {
    let count: Int

    var body: some View {
        Text("\(count)")
            .font(.caption2.weight(.semibold).monospacedDigit())
            .padding(.horizontal, 7)
            .padding(.vertical, 2)
            .background(Capsule().fill(Color.secondary.opacity(0.15)))
            .foregroundStyle(.secondary)
    }
}

struct BadgePill: View {
    let text: String
    let color: Color

    var body: some View {
        Text(text)
            .font(.caption2.weight(.medium))
            .padding(.horizontal, 6)
            .padding(.vertical, 2)
            .background(RoundedRectangle(cornerRadius: 5).fill(color.opacity(0.14)))
            .foregroundStyle(color)
    }
}

struct SizeProportionBar: View {
    let ratio: Double
    let tint: Color

    var body: some View {
        let clamped = min(max(ratio, 0.04), 1.0)
        ZStack(alignment: .leading) {
            Capsule()
                .fill(Color.secondary.opacity(0.18))
                .frame(width: 48, height: 4)
            Capsule()
                .fill(tint)
                .frame(width: max(3, 48 * clamped), height: 4)
        }
    }
}
