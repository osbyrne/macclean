import SwiftUI

// MARK: - Unified Tri-State Checkbox

private enum CheckboxState {
    case unchecked
    case indeterminate
    case checked
}

private struct TriStateCheckbox: View {
    let state: CheckboxState
    var isDisabled: Bool = false
    let action: () -> Void

    var body: some View {
        Button(action: action) {
            ZStack {
                RoundedRectangle(cornerRadius: 4.5, style: .continuous)
                    .fill(fillColor)
                    .frame(width: 16, height: 16)
                    .overlay(
                        RoundedRectangle(cornerRadius: 4.5, style: .continuous)
                            .strokeBorder(borderColor, lineWidth: state == .unchecked ? 1.2 : 0)
                    )

                if state == .checked {
                    Image(systemName: "checkmark")
                        .font(.system(size: 10, weight: .bold))
                        .foregroundStyle(.white)
                } else if state == .indeterminate {
                    Image(systemName: "minus")
                        .font(.system(size: 10, weight: .bold))
                        .foregroundStyle(.white)
                }
            }
            .contentShape(Rectangle())
        }
        .buttonStyle(.plain)
        .disabled(isDisabled)
        .opacity(isDisabled ? 0.35 : 1)
    }

    private var fillColor: Color {
        switch state {
        case .unchecked: return Color.primary.opacity(0.05)
        case .indeterminate, .checked: return Color.accentColor
        }
    }

    private var borderColor: Color {
        Color.primary.opacity(0.28)
    }
}

// MARK: - Liquid Glass Helpers

private struct ToolbarBubbleStyle: ButtonStyle {
    @Environment(\.isEnabled) private var isEnabled

    func makeBody(configuration: Configuration) -> some View {
        configuration.label
            .frame(width: 30, height: 30)
            .contentShape(Circle())
            .opacity(isEnabled ? 1 : 0.4)
            .liquidGlassCapsuleBar()
            .scaleEffect(configuration.isPressed ? 0.92 : 1)
    }
}

private extension View {

    @ViewBuilder
    func liquidGlassCard(cornerRadius: CGFloat = 14) -> some View {
        if #available(macOS 26.0, *) {
            self
                .glassEffect(.regular, in: .rect(cornerRadius: cornerRadius))
        } else {
            self
                .background(.ultraThinMaterial, in: RoundedRectangle(cornerRadius: cornerRadius, style: .continuous))
                .overlay(
                    RoundedRectangle(cornerRadius: cornerRadius, style: .continuous)
                        .strokeBorder(Color.primary.opacity(0.08), lineWidth: 1)
                )
        }
    }

    @ViewBuilder
    func liquidGlassCapsuleBar() -> some View {
        if #available(macOS 26.0, *) {
            self
                .glassEffect(.regular, in: .capsule)
        } else {
            self
                .background(.ultraThinMaterial, in: Capsule())
                .overlay(
                    Capsule()
                        .strokeBorder(Color.primary.opacity(0.1), lineWidth: 1)
                )
        }
    }

    @ViewBuilder
    func liquidGlassButton(prominent: Bool = false) -> some View {
        if #available(macOS 26.0, *) {
            if prominent {
                self.buttonStyle(.glassProminent)
            } else {
                self.buttonStyle(.glass)
            }
        } else {
            if prominent {
                self.buttonStyle(.borderedProminent)
            } else {
                self.buttonStyle(.bordered)
            }
        }
    }
}

// MARK: - Main Content View

public struct ContentView: View {
    @ObservedObject var vm: AppViewModel

    @EnvironmentObject private var delegate: AppDelegate
    @Environment(\.openSettings) private var openSettings

    public init(vm: AppViewModel) {
        self.vm = vm
    }

    public var body: some View {
        detailContent
        .navigationTitle("MacClean")
        .navigationSubtitle(vm.statusMessage)
        .toolbar {
            if #available(macOS 26.0, *) {
                ToolbarItem(placement: .primaryAction) { toolbarButtons }
                    .sharedBackgroundVisibility(.hidden)
            } else {
                ToolbarItem(placement: .primaryAction) { toolbarButtons }
            }
        }
        .frame(minWidth: 900, minHeight: 600)
        .onAppear {
            delegate.openSettings = openSettings
            if vm.repos.isEmpty && !vm.config.watchedFolders.isEmpty {
                vm.scanNow()
            }
        }
        .confirmationDialog(
            "Clean \(vm.selectedArtifactCount) folder(s) and \(vm.selectedSystemCount) system task(s)?",
            isPresented: $vm.showConfirmClean,
            titleVisibility: .visible
        ) {
            Button(
                vm.config.cleanMode == .moveToTrash ? "Move to Trash" : "Delete Permanently",
                role: .destructive
            ) {
                vm.cleanSelected()
            }
            Button("Cancel", role: .cancel) {}
        } message: {
            Text("Estimated space to free: \(ByteFormatting.string(from: vm.selectedBytes)). Mode: \(vm.config.cleanMode.displayName).")
        }
        .sheet(isPresented: $vm.showLogSheet) {
            ActivityLogSheet(entries: vm.logEntries)
        }
    }

    private var toolbarButtons: some View {
        HStack(spacing: 8) {
            RepoSearch(query: $vm.searchQuery, expanded: $vm.isSearchExpanded)

            Button {
                vm.selectAllStale()
            } label: {
                Label("Select Stale", systemImage: "checklist.checked")
            }
            .disabled(vm.isScanning || vm.isCleaning)
            .help("Select all stale artifacts")

            Button {
                vm.deselectAll()
            } label: {
                Label("Clear Selection", systemImage: "xmark.circle")
            }
            .disabled(!vm.hasSelection || vm.isCleaning)
            .help("Deselect everything")

            Button {
                vm.showLogSheet = true
            } label: {
                Label("Activity Log", systemImage: "list.bullet.rectangle")
            }
            .help("View cleanup log (\(vm.logEntries.count))")

            Button {
                vm.scanNow()
            } label: {
                if vm.isScanning {
                    ProgressView()
                        .controlSize(.small)
                } else {
                    Label("Rescan", systemImage: "arrow.clockwise")
                }
            }
            .disabled(vm.isScanning || vm.isCleaning || vm.config.watchedFolders.isEmpty)
            .help("Rescan watched folders")

            Button {
                openSettings()
            } label: {
                Label("Settings", systemImage: "gearshape")
            }
            .help("Settings (⌘,)")
        }
        .labelStyle(.iconOnly)
        .buttonStyle(ToolbarBubbleStyle())
    }

    // MARK: - Detail Content

    private var rootCheckboxState: CheckboxState {
        let allArtifacts = vm.filteredRepos.flatMap(\.artifacts)
        let availableSystem = vm.systemItems.filter(\.isAvailable)
        let totalCount = allArtifacts.count + availableSystem.count
        guard totalCount > 0 else { return .unchecked }

        let selectedCount = allArtifacts.filter(\.isSelected).count + availableSystem.filter(\.isSelected).count
        if selectedCount == 0 { return .unchecked }
        if selectedCount == totalCount { return .checked }
        return .indeterminate
    }

    private var detailContent: some View {
        ScrollView {
            VStack(spacing: 0) {
                // Level 0: Unified Root Dropdown
                HStack(spacing: 10) {
                    DisclosureChevron(isExpanded: vm.isRootExpanded) {
                        withAnimation(.snappy(duration: 0.2)) {
                            vm.isRootExpanded.toggle()
                        }
                    }

                    TriStateCheckbox(
                        state: rootCheckboxState,
                        isDisabled: vm.filteredRepos.isEmpty && !vm.systemItems.contains(where: \.isAvailable)
                    ) {
                        vm.toggleAllTargetsSelection()
                    }

                    Image(systemName: "sparkles.rectangle.stack")
                        .foregroundStyle(.tint)

                    Text("All Cleanup Targets")
                        .font(.headline)

                    Spacer()

                    Text(ByteFormatting.string(from: filteredReposTotalBytes + systemTotalBytes))
                        .font(.subheadline.monospacedDigit().weight(.semibold))
                        .foregroundStyle(.secondary)
                }
                .padding(.horizontal, 14)
                .padding(.vertical, 12)
                .contentShape(Rectangle())
                .onTapGesture {
                    withAnimation(.snappy(duration: 0.2)) {
                        vm.isRootExpanded.toggle()
                    }
                }

                if vm.isRootExpanded {
                    Divider().opacity(0.5)
                    repositoriesDropdownSection
                    Divider().padding(.leading, 30).opacity(0.45)
                    systemDropdownSection
                }
            }
            .liquidGlassCard(cornerRadius: 14)
            .padding(20)
            .padding(.bottom, 84)
        }
        .safeAreaInset(edge: .bottom) {
            floatingActionBar
                .padding(.horizontal, 20)
                .padding(.bottom, 16)
        }
    }

    // MARK: - Level 1: Repositories Dropdown

    private var repositoriesCheckboxState: CheckboxState {
        let allArtifacts = vm.filteredRepos.flatMap(\.artifacts)
        guard !allArtifacts.isEmpty else { return .unchecked }
        let selected = allArtifacts.filter(\.isSelected).count
        if selected == 0 { return .unchecked }
        if selected == allArtifacts.count { return .checked }
        return .indeterminate
    }

    private var filteredReposTotalBytes: Int64 {
        vm.filteredRepos.reduce(0) { $0 + $1.totalSizeBytes }
    }

    private var repositoriesDropdownSection: some View {
        VStack(spacing: 0) {
            // Section header row
            HStack(spacing: 10) {
                DisclosureChevron(isExpanded: vm.isReposSectionExpanded) {
                    withAnimation(.snappy(duration: 0.2)) {
                        vm.isReposSectionExpanded.toggle()
                    }
                }

                TriStateCheckbox(
                    state: repositoriesCheckboxState,
                    isDisabled: vm.filteredRepos.isEmpty
                ) {
                    vm.toggleAllFilteredReposSelection()
                }

                Image(systemName: "folder.badge.gearshape")
                    .foregroundStyle(.tint)

                Text("Repositories")
                    .font(.body.weight(.semibold))

                Text("\(vm.filteredRepos.count)")
                    .font(.caption.monospacedDigit().weight(.medium))
                    .padding(.horizontal, 7)
                    .padding(.vertical, 2)
                    .background(Color.primary.opacity(0.08), in: Capsule())
                    .foregroundStyle(.secondary)

                Spacer()

                Text(ByteFormatting.string(from: filteredReposTotalBytes))
                    .font(.subheadline.monospacedDigit().weight(.medium))
                    .foregroundStyle(.secondary)
            }
            .padding(.leading, 30)
            .padding(.trailing, 14)
            .padding(.vertical, 10)
            .contentShape(Rectangle())
            .onTapGesture {
                withAnimation(.snappy(duration: 0.2)) {
                    vm.isReposSectionExpanded.toggle()
                }
            }

            if vm.isReposSectionExpanded {
                if vm.filteredRepos.isEmpty {
                    emptyReposView
                } else {
                    VStack(spacing: 0) {
                        ForEach(vm.filteredRepos) { repo in
                            RepoDropdownRow(repo: repo, vm: vm)
                            if repo.id != vm.filteredRepos.last?.id {
                                Divider().padding(.leading, 48).opacity(0.4)
                            }
                        }
                    }
                }
            }
        }
    }

    // MARK: - Level 1: System & Package Managers Dropdown

    private var systemCheckboxState: CheckboxState {
        let available = vm.systemItems.filter(\.isAvailable)
        guard !available.isEmpty else { return .unchecked }
        let selected = available.filter(\.isSelected).count
        if selected == 0 { return .unchecked }
        if selected == available.count { return .checked }
        return .indeterminate
    }

    private var systemTotalBytes: Int64 {
        vm.systemItems.compactMap(\.estimatedSizeBytes).reduce(0, +)
    }

    private var systemDropdownSection: some View {
        VStack(spacing: 0) {
            HStack(spacing: 10) {
                DisclosureChevron(isExpanded: vm.isSystemSectionExpanded) {
                    withAnimation(.snappy(duration: 0.2)) {
                        vm.isSystemSectionExpanded.toggle()
                    }
                }

                TriStateCheckbox(
                    state: systemCheckboxState,
                    isDisabled: !vm.systemItems.contains(where: \.isAvailable)
                ) {
                    vm.toggleAllSystemItemsSelection()
                }

                Image(systemName: "wrench.and.screwdriver")
                    .foregroundStyle(.tint)

                Text("System & Package Managers")
                    .font(.body.weight(.semibold))

                Text("\(vm.systemItems.filter(\.isAvailable).count)")
                    .font(.caption.monospacedDigit().weight(.medium))
                    .padding(.horizontal, 7)
                    .padding(.vertical, 2)
                    .background(Color.primary.opacity(0.08), in: Capsule())
                    .foregroundStyle(.secondary)

                Spacer()

                if systemTotalBytes > 0 {
                    Text(ByteFormatting.string(from: systemTotalBytes))
                        .font(.subheadline.monospacedDigit().weight(.medium))
                        .foregroundStyle(.secondary)
                }
            }
            .padding(.leading, 30)
            .padding(.trailing, 14)
            .padding(.vertical, 10)
            .contentShape(Rectangle())
            .onTapGesture {
                withAnimation(.snappy(duration: 0.2)) {
                    vm.isSystemSectionExpanded.toggle()
                }
            }

            if vm.isSystemSectionExpanded {
                VStack(spacing: 0) {
                    ForEach(vm.systemItems) { item in
                        SystemItemRow(item: item, vm: vm)
                        if item.id != vm.systemItems.last?.id {
                            Divider().padding(.leading, 56).opacity(0.4)
                        }
                    }
                }
            }
        }
    }

    private var emptyReposView: some View {
        VStack(spacing: 6) {
            Image(systemName: vm.isScanning ? "magnifyingglass" : "checkmark.circle")
                .font(.title2)
                .foregroundStyle(.secondary)
            Text(vm.isScanning ? "Scanning…" : "No matching build artifacts found")
                .font(.subheadline.weight(.medium))
            Text(vm.config.showStaleOnly
                 ? "Uncheck \"Stale repos only\" in Settings to see active repos."
                 : "Add a folder in Settings to start scanning.")
                .font(.caption)
                .foregroundStyle(.secondary)
        }
        .frame(maxWidth: .infinity)
        .padding(.vertical, 28)
    }

    // MARK: - Floating Liquid Glass Action Bar

    private var floatingActionBar: some View {
        HStack(spacing: 14) {
            VStack(alignment: .leading, spacing: 1) {
                Text(ByteFormatting.string(from: vm.selectedBytes))
                    .font(.headline.monospacedDigit())
                Text("\(vm.selectedArtifactCount) folder(s), \(vm.selectedSystemCount) system task(s)")
                    .font(.caption)
                    .foregroundStyle(.secondary)
            }

            Spacer()

            Picker("Mode", selection: Binding(
                get: { vm.config.cleanMode },
                set: { vm.config.cleanMode = $0; vm.saveConfig() }
            )) {
                ForEach(CleanMode.allCases) { mode in
                    Text(mode.displayName).tag(mode)
                }
            }
            .labelsHidden()
            .frame(width: 165)

            Button {
                vm.showConfirmClean = true
            } label: {
                if vm.isCleaning {
                    ProgressView()
                        .controlSize(.small)
                } else {
                    Label("Clean Selected", systemImage: vm.config.cleanMode == .moveToTrash ? "trash" : "flame")
                }
            }
            .liquidGlassButton(prominent: true)
            .tint(vm.config.cleanMode == .deletePermanently ? .red : .accentColor)
            .disabled(!vm.hasSelection || vm.isCleaning || vm.isScanning)
        }
        .padding(.horizontal, 18)
        .padding(.vertical, 11)
        .liquidGlassCapsuleBar()
    }

}

private struct RepoSearch: View {
    @Binding var query: String
    @Binding var expanded: Bool
    @StateObject private var search = SearchFieldController()

    var body: some View {
        HStack(spacing: expanded ? 6 : 0) {
            Button {
                expanded = true
                search.field?.focus()
            } label: {
                Image(systemName: "magnifyingglass")
                    .frame(width: 24, height: 24)
                    .contentShape(Circle())
            }
            .keyboardShortcut("f", modifiers: .control)
            .accessibilityLabel("Search repos")
            .help("Search repos (⌃F)")

            if expanded {
                RepoSearchField(query: $query, controller: search, expanded: $expanded)
                    .frame(width: 160, height: 22)

                Button(action: close) {
                    Image(systemName: "xmark.circle.fill")
                        .foregroundStyle(.secondary)
                }
                .accessibilityLabel("Clear and close search")
            }
        }
        .buttonStyle(.plain)
        .padding(.horizontal, expanded ? 8 : 3)
        .frame(height: 30)
        .liquidGlassCapsuleBar()
        .animation(.snappy(duration: 0.18), value: expanded)
    }

    private func close() {
        query = ""
        expanded = false
    }
}

@MainActor
private final class SearchFieldController: NSObject, ObservableObject, NSTextFieldDelegate {
    weak var field: SearchTextField?
    var query: Binding<String>?
    var expanded: Binding<Bool>?

    func controlTextDidChange(_ notification: Notification) {
        if let field { query?.wrappedValue = field.stringValue }
    }

    func controlTextDidEndEditing(_ notification: Notification) {
        if field?.stringValue.isEmpty == true { expanded?.wrappedValue = false }
    }

    func control(_ control: NSControl, textView: NSTextView, doCommandBy selector: Selector) -> Bool {
        guard selector == #selector(NSResponder.cancelOperation(_:)) else { return false }
        query?.wrappedValue = ""
        expanded?.wrappedValue = false
        return true
    }
}

private final class SearchTextField: NSTextField {
    override func viewDidMoveToWindow() {
        super.viewDidMoveToWindow()
        focus()
    }

    func focus() {
        guard let window, currentEditor() == nil else { return }
        window.makeFirstResponder(self)
    }
}

private struct RepoSearchField: NSViewRepresentable {
    @Binding var query: String
    let controller: SearchFieldController
    @Binding var expanded: Bool

    func makeNSView(context: Context) -> SearchTextField {
        let field = SearchTextField()
        field.placeholderString = "Filter repos"
        field.isBordered = false
        field.drawsBackground = false
        field.focusRingType = .none
        field.delegate = controller
        controller.field = field
        return field
    }

    func updateNSView(_ field: SearchTextField, context: Context) {
        controller.query = $query
        controller.expanded = $expanded
        if field.stringValue != query { field.stringValue = query }
    }
}

struct SettingsView: View {
    @ObservedObject var vm: AppViewModel

    var body: some View {
        Form {
            Section("Watched folders") {
                if vm.config.watchedFolders.isEmpty {
                    Text("No folders selected")
                        .foregroundStyle(.secondary)
                        .font(.callout)
                } else {
                    ForEach(vm.config.watchedFolders, id: \.self) { folder in
                        HStack(spacing: 8) {
                            Image(systemName: "folder.fill")
                                .foregroundStyle(.tint)
                            Text(abbreviateHome(folder))
                                .lineLimit(1)
                                .truncationMode(.middle)
                                .help(folder)
                            Spacer()
                            Button {
                                vm.removeWatchedFolder(folder)
                            } label: {
                                Image(systemName: "minus.circle.fill")
                                    .foregroundStyle(.secondary)
                            }
                            .buttonStyle(.plain)
                            .help("Remove folder")
                        }
                    }
                }
                Button {
                    vm.addWatchedFolder()
                } label: {
                    Label("Add folder…", systemImage: "plus")
                }
                .buttonStyle(.borderless)
            }

            Section("Age thresholds") {
                thresholdRow("JS / Bun", value: Binding(
                    get: { vm.config.thresholds.jsDays },
                    set: { vm.config.thresholds.jsDays = $0; vm.saveConfig() }
                ))
                thresholdRow("Rust", value: Binding(
                    get: { vm.config.thresholds.rustDays },
                    set: { vm.config.thresholds.rustDays = $0; vm.saveConfig() }
                ))
                thresholdRow("Android", value: Binding(
                    get: { vm.config.thresholds.androidDays },
                    set: { vm.config.thresholds.androidDays = $0; vm.saveConfig() }
                ))
                thresholdRow("Swift", value: Binding(
                    get: { vm.config.thresholds.swiftDays },
                    set: { vm.config.thresholds.swiftDays = $0; vm.saveConfig() }
                ))
                thresholdRow("Python", value: Binding(
                    get: { vm.config.thresholds.pythonDays },
                    set: { vm.config.thresholds.pythonDays = $0; vm.saveConfig() }
                ))
                thresholdRow("Nix GC", value: Binding(
                    get: { vm.config.thresholds.nixGCDays },
                    set: { vm.config.thresholds.nixGCDays = $0; vm.saveConfig() }
                ))
            }

            Section("Filter") {
                Toggle("Stale repos only", isOn: Binding(
                    get: { vm.config.showStaleOnly },
                    set: { vm.config.showStaleOnly = $0; vm.saveConfig() }
                ))
            }
        }
        .formStyle(.grouped)
        .frame(width: 460, height: 540)
    }

    private func thresholdRow(_ label: String, value: Binding<Int>) -> some View {
        Stepper(value: value, in: 1...365) {
            HStack {
                Text(label)
                Spacer()
                Text("\(value.wrappedValue)d")
                    .font(.callout.monospacedDigit())
                    .foregroundStyle(.secondary)
            }
        }
    }

    private func abbreviateHome(_ path: String) -> String {
        let home = FileManager.default.homeDirectoryForCurrentUser.path
        if path.hasPrefix(home) {
            return "~" + path.dropFirst(home.count)
        }
        return path
    }
}

// MARK: - Disclosure Chevron

private struct DisclosureChevron: View {
    let isExpanded: Bool
    let action: () -> Void

    var body: some View {
        Button(action: action) {
            Image(systemName: "chevron.right")
                .font(.system(size: 11, weight: .semibold))
                .foregroundStyle(.secondary)
                .rotationEffect(.degrees(isExpanded ? 90 : 0))
                .frame(width: 16, height: 16)
                .contentShape(Rectangle())
        }
        .buttonStyle(.plain)
    }
}

// MARK: - Level 1: Repo Dropdown Row

private struct RepoDropdownRow: View {
    let repo: RepoGroup
    @ObservedObject var vm: AppViewModel

    private final class RowState: ObservableObject {
        @Published var isHovered = false
        @Published var confirmExclusion = false
        @Published var exclusionError: String?
    }

    @StateObject private var row = RowState()

    private var isExpanded: Bool {
        !vm.collapsedRepoIDs.contains(repo.id)
    }

    private var checkboxState: CheckboxState {
        let selected = repo.artifacts.filter(\.isSelected).count
        if selected == 0 { return .unchecked }
        if selected == repo.artifacts.count { return .checked }
        return .indeterminate
    }

    var body: some View {
        VStack(spacing: 0) {
            HStack(spacing: 10) {
                DisclosureChevron(isExpanded: isExpanded) {
                    toggleExpanded()
                }

                TriStateCheckbox(state: checkboxState) {
                    vm.toggleRepoSelection(repoID: repo.id)
                }

                VStack(alignment: .leading, spacing: 1) {
                    HStack(spacing: 6) {
                        Text(repo.displayName)
                            .font(.body.weight(.medium))
                        if repo.isPinned {
                            Text("Pinned")
                                .font(.caption2.weight(.semibold))
                                .padding(.horizontal, 6)
                                .padding(.vertical, 1.5)
                                .background(Color.orange.opacity(0.16), in: Capsule())
                                .foregroundStyle(.orange)
                        }
                    }
                    Text(repo.parentPath)
                        .font(.caption)
                        .foregroundStyle(.secondary)
                        .lineLimit(1)
                        .truncationMode(.middle)
                }

                Spacer()

                if row.isHovered {
                    Button("Never clean this repo") {
                        row.confirmExclusion = true
                    }
                    .controlSize(.small)
                    .disabled(vm.isScanning || vm.isCleaning)
                }

                Text("\(repo.daysSinceActivity)d ago")
                    .font(.caption.monospacedDigit())
                    .foregroundStyle(.secondary)
                    .padding(.horizontal, 8)
                    .padding(.vertical, 2.5)
                    .background(Color.primary.opacity(0.06), in: Capsule())

                Text(ByteFormatting.string(from: repo.totalSizeBytes))
                    .font(.callout.monospacedDigit().weight(.medium))
                    .frame(minWidth: 72, alignment: .trailing)

                Button {
                    vm.togglePin(repoID: repo.id)
                } label: {
                    Image(systemName: repo.isPinned ? "pin.fill" : "pin")
                        .font(.caption)
                        .foregroundStyle(repo.isPinned ? .orange : .secondary)
                        .frame(width: 20, height: 20)
                }
                .buttonStyle(.plain)
                .help(repo.isPinned ? "Unpin repo" : "Pin repo (never auto-select)")
            }
            .padding(.leading, 48)
            .padding(.trailing, 14)
            .padding(.vertical, 9)
            .contentShape(Rectangle())
            .onTapGesture {
                toggleExpanded()
            }
            .onHover { row.isHovered = $0 }
            .alert("Never clean this repo?", isPresented: $row.confirmExclusion) {
                Button("Cancel", role: .cancel) {}
                Button("Add .noclean") {
                    do {
                        try vm.excludeRepo(repo)
                    } catch {
                        row.exclusionError = error.localizedDescription
                    }
                }
            } message: {
                Text("MacClean will add an empty .noclean file to \(repo.rootURL.path). Git may show it as untracked. MacClean will skip this repo until you remove the file and scan again.")
            }
            .alert("Couldn’t add .noclean", isPresented: Binding(
                get: { row.exclusionError != nil },
                set: { if !$0 { row.exclusionError = nil } }
            )) {
                Button("OK") {}
            } message: {
                Text(row.exclusionError ?? "")
            }

            // Level 2: Artifact leaf rows
            if isExpanded {
                VStack(spacing: 0) {
                    ForEach(repo.artifacts) { artifact in
                        HStack(spacing: 10) {
                            TriStateCheckbox(state: artifact.isSelected ? .checked : .unchecked) {
                                vm.toggleArtifactSelection(repoID: repo.id, artifactID: artifact.id)
                            }

                            Image(systemName: artifact.kind.symbolName)
                                .font(.caption)
                                .foregroundStyle(.secondary)
                                .frame(width: 14)

                            Text(artifact.relativePath)
                                .font(.system(.callout, design: .monospaced))
                                .lineLimit(1)
                                .truncationMode(.middle)

                            Text(artifact.kind.displayName)
                                .font(.caption2.weight(.medium))
                                .padding(.horizontal, 6)
                                .padding(.vertical, 1.5)
                                .background(Color.accentColor.opacity(0.12), in: Capsule())
                                .foregroundStyle(Color.accentColor)

                            if !artifact.isStale {
                                Text("Recent")
                                    .font(.caption2.weight(.medium))
                                    .padding(.horizontal, 6)
                                    .padding(.vertical, 1.5)
                                    .background(Color.green.opacity(0.14), in: Capsule())
                                    .foregroundStyle(.green)
                            }

                            Spacer()

                            Text(ByteFormatting.string(from: artifact.sizeBytes))
                                .font(.callout.monospacedDigit())
                                .foregroundStyle(.secondary)

                            Button {
                                vm.revealInFinder(artifact.url)
                            } label: {
                                Image(systemName: "arrow.up.forward.square")
                                    .font(.caption)
                                    .foregroundStyle(.secondary)
                                    .frame(width: 20, height: 20)
                            }
                            .buttonStyle(.plain)
                            .help("Reveal in Finder")
                        }
                        .padding(.leading, 76)
                        .padding(.trailing, 14)
                        .padding(.vertical, 6)
                        .contentShape(Rectangle())
                        .onTapGesture {
                            vm.toggleArtifactSelection(repoID: repo.id, artifactID: artifact.id)
                        }
                    }
                }
                .padding(.bottom, 6)
            }
        }
    }

    private func toggleExpanded() {
        withAnimation(.snappy(duration: 0.2)) {
            if vm.collapsedRepoIDs.contains(repo.id) {
                vm.collapsedRepoIDs.remove(repo.id)
            } else {
                vm.collapsedRepoIDs.insert(repo.id)
            }
        }
    }
}

// MARK: - Level 1: System Item Row

private struct SystemItemRow: View {
    let item: SystemCleanupItem
    @ObservedObject var vm: AppViewModel

    var body: some View {
        HStack(spacing: 10) {
            TriStateCheckbox(
                state: item.isSelected ? .checked : .unchecked,
                isDisabled: !item.isAvailable
            ) {
                vm.toggleSystemItem(item.id)
            }

            VStack(alignment: .leading, spacing: 2) {
                Text(item.title)
                    .font(.body.weight(.medium))
                    .foregroundStyle(item.isAvailable ? .primary : .secondary)
                Text(item.commandDescription)
                    .font(.system(.caption, design: .monospaced))
                    .foregroundStyle(.secondary)
            }

            Spacer()

            if let size = item.estimatedSizeBytes {
                Text(ByteFormatting.string(from: size))
                    .font(.callout.monospacedDigit())
                    .foregroundStyle(.secondary)
            } else {
                Text(item.isAvailable ? "CLI task" : "Unavailable")
                    .font(.caption)
                    .foregroundStyle(.tertiary)
            }
        }
        .padding(.leading, 56)
        .padding(.trailing, 14)
        .padding(.vertical, 9)
        .contentShape(Rectangle())
        .onTapGesture {
            if item.isAvailable {
                vm.toggleSystemItem(item.id)
            }
        }
    }
}

// MARK: - Activity Log Sheet

private struct ActivityLogSheet: View {
    let entries: [CleanupLogEntry]
    @Environment(\.dismiss) private var dismiss

    var body: some View {
        VStack(spacing: 0) {
            HStack {
                Text("Cleanup Activity Log")
                    .font(.headline)
                Spacer()
                Button("Done") { dismiss() }
                    .liquidGlassButton()
            }
            .padding()

            Divider()

            if entries.isEmpty {
                VStack(spacing: 8) {
                    Text("No cleanup actions run yet.")
                        .foregroundStyle(.secondary)
                }
                .frame(maxWidth: .infinity, maxHeight: .infinity)
            } else {
                List(entries) { entry in
                    HStack(alignment: .top, spacing: 10) {
                        Image(systemName: entry.succeeded ? "checkmark.circle.fill" : "exclamationmark.triangle.fill")
                            .foregroundStyle(entry.succeeded ? .green : .red)
                        VStack(alignment: .leading, spacing: 2) {
                            Text(entry.target)
                                .font(.system(.body, design: .monospaced))
                            Text(entry.detail)
                                .font(.caption)
                                .foregroundStyle(.secondary)
                        }
                        Spacer()
                        if let freed = entry.freedBytes {
                            Text(ByteFormatting.string(from: freed))
                                .font(.caption.monospacedDigit())
                                .foregroundStyle(.secondary)
                        }
                    }
                }
            }
        }
        .frame(width: 640, height: 420)
    }
}
