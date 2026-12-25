import AppKit
import SwiftUI

struct ConfirmCleanSheet: View {
    @ObservedObject var viewModel: MacCleanViewModel
    @Environment(\.dismiss) private var dismiss

    var body: some View {
        let selectedArtifacts = viewModel.filteredRepos.flatMap { $0.artifacts.filter(\.isSelected) }
        let selectedSystem = viewModel.systemItems.filter { $0.isAvailable && $0.isSelected }
        let isPermanent = viewModel.config.cleanMode == .deletePermanently
        let modeTag = isPermanent ? "Delete" : "Trash"
        let sharedClones = viewModel.selectedSharedCloneBytes

        VStack(alignment: .leading, spacing: 14) {
            VStack(alignment: .leading, spacing: 4) {
                Text("Clean \(selectedArtifacts.count) folder(s) and \(selectedSystem.count) system task(s)?")
                    .font(.headline)
                Text("Estimated size: \(formatBytes(viewModel.selectedBytes)). Mode: \(viewModel.config.cleanMode.displayName).")
                    .font(.callout)
                    .foregroundStyle(.secondary)
            }

            ScrollView {
                VStack(alignment: .leading, spacing: 6) {
                    ForEach(Array(selectedArtifacts.prefix(16))) { art in
                        HStack(spacing: 8) {
                            BadgePill(text: modeTag, color: isPermanent ? .orange : .secondary)
                            Text(abbreviateHome(art.path, homeDir: viewModel.homeDir))
                                .font(.system(.caption, design: .monospaced))
                                .lineLimit(1)
                                .truncationMode(.middle)
                            Spacer()
                            Text(formatBytes(art.sizeBytes))
                                .font(.caption.monospacedDigit())
                                .foregroundStyle(.secondary)
                        }
                    }
                    if selectedArtifacts.count > 16 {
                        Text("... and \(selectedArtifacts.count - 16) more folder(s)")
                            .font(.caption)
                            .foregroundStyle(.secondary)
                    }
                    ForEach(selectedSystem) { item in
                        HStack(spacing: 8) {
                            BadgePill(
                                text: item.isCliTask ? "CLI" : modeTag,
                                color: (item.isCliTask || isPermanent) ? .orange : .secondary
                            )
                            Text(item.isCliTask ? item.commandDescription : item.title)
                                .font(item.isCliTask ? .system(.caption, design: .monospaced) : .callout)
                            Spacer()
                            Text(item.estimatedSizeBytes.map(formatBytes) ?? "CLI")
                                .font(.caption.monospacedDigit())
                                .foregroundStyle(.secondary)
                        }
                    }
                }
                .padding(10)
            }
            .frame(maxHeight: 220)
            .background(
                RoundedRectangle(cornerRadius: 8)
                    .fill(Color(nsColor: .controlBackgroundColor))
                    .overlay(
                        RoundedRectangle(cornerRadius: 8)
                            .stroke(Color(nsColor: .separatorColor), lineWidth: 1)
                    )
            )

            Text(
                isPermanent
                    ? "Permanent deletion cannot be undone."
                    : "Folders and directory caches move to Trash (empty Trash to reclaim disk space). CLI tasks run immediately."
            )
            .font(.callout)
            .foregroundStyle(.secondary)

            if sharedClones > 0 {
                Text(
                    "Note: \(formatBytes(sharedClones)) of selected data is shared via APFS copy-on-write clones and will only be freed once all clones (such as ~/.bun/install/cache or other repos) are also removed."
                )
                .font(.caption)
                .foregroundStyle(.secondary)
            }

            HStack {
                Spacer()
                Button("Cancel") {
                    dismiss()
                }
                .keyboardShortcut(.cancelAction)

                Button(viewModel.config.cleanMode.displayName, role: .destructive) {
                    viewModel.cleanSelected()
                }
                .buttonStyle(.borderedProminent)
                .tint(.red)
                .keyboardShortcut(.defaultAction)
            }
        }
        .padding(20)
        .frame(width: 520)
    }
}

struct UpdateSheet: View {
    @ObservedObject var viewModel: MacCleanViewModel
    @Environment(\.dismiss) private var dismiss

    var body: some View {
        let release = viewModel.updateStatus.release
        let releaseURL = release?.htmlUrl ?? "https://github.com/osbyrne/macclean/releases/latest"

        VStack(alignment: .leading, spacing: 14) {
            Text(release.map { "MacClean v\($0.version) is available" } ?? "Software Update")
                .font(.title3.weight(.semibold))

            if let rel = release {
                HStack(spacing: 8) {
                    BadgePill(text: "v\(viewModel.appVersion) -> v\(rel.version)", color: .accentColor)
                    BadgePill(text: viewModel.installChannelDisplayName, color: .secondary)
                }

                VStack(alignment: .leading, spacing: 6) {
                    Text("Release notes")
                        .font(.caption.weight(.semibold))
                        .foregroundStyle(.secondary)
                    ScrollView {
                        Text(rel.body)
                            .font(.callout)
                            .frame(maxWidth: .infinity, alignment: .leading)
                    }
                    .frame(maxHeight: 150)
                }
                .padding(10)
                .background(
                    RoundedRectangle(cornerRadius: 8)
                        .fill(Color(nsColor: .controlBackgroundColor))
                        .overlay(
                            RoundedRectangle(cornerRadius: 8)
                                .stroke(Color(nsColor: .separatorColor), lineWidth: 1)
                        )
                )
            }

            statusDetailsView(release: release)

            Divider()

            footerActions(releaseURL: releaseURL)
        }
        .padding(20)
        .frame(width: 520)
    }

    @ViewBuilder
    private func statusDetailsView(release: ReleaseInfo?) -> some View {
        switch viewModel.updateStatus {
        case .downloading(let rel, let downloaded, let total):
            let name = rel.asset?.name ?? "installer"
            VStack(alignment: .leading, spacing: 8) {
                if let total, total > 0 {
                    Text("Downloading \(name) (\(formatBytes(downloaded)) / \(formatBytes(total)))")
                        .font(.callout.monospacedDigit())
                    ProgressView(value: Double(downloaded), total: Double(total))
                } else {
                    Text("Downloading \(name) (\(formatBytes(downloaded)))")
                        .font(.callout.monospacedDigit())
                    ProgressView()
                }
            }
        case .verifying:
            HStack(spacing: 8) {
                ProgressView().controlSize(.small)
                Text("Verifying Ed25519 signature and SHA-256 checksum...")
                    .font(.callout)
            }
        case .installing:
            HStack(spacing: 8) {
                ProgressView().controlSize(.small)
                Text("Installing update and restarting MacClean...")
                    .font(.callout)
            }
        case .openedInstaller(_, let path):
            HStack(spacing: 8) {
                Image(systemName: "checkmark.circle.fill")
                    .foregroundStyle(.green)
                Text("Verified installer opened (\(abbreviateHome(path, homeDir: viewModel.homeDir))). Finish installing from Finder.")
                    .font(.callout)
            }
            .padding(10)
            .background(RoundedRectangle(cornerRadius: 8).fill(Color.green.opacity(0.12)))
        case .error(_, let message):
            HStack(spacing: 8) {
                Image(systemName: "exclamationmark.triangle.fill")
                    .foregroundStyle(.red)
                Text(message)
                    .font(.callout)
                    .foregroundStyle(.red)
            }
            .padding(10)
            .background(RoundedRectangle(cornerRadius: 8).fill(Color.red.opacity(0.12)))
        case .available(let rel, _):
            if viewModel.canSelfInstallUpdate {
                let assetSummary: String = {
                    guard let asset = rel.asset else { return "installer" }
                    if let sz = asset.size {
                        return "\(asset.name) (\(formatBytes(sz)))"
                    }
                    return asset.name
                }()
                Text("MacClean will download \(assetSummary), verify its Ed25519 signature and SHA-256 checksum, and install the update.")
                    .font(.callout)
                    .foregroundStyle(.secondary)
            } else if viewModel.installChannel == .nix {
                nixInstructionsView
            } else {
                Text("In-app installation is not enabled for \(viewModel.installChannelDisplayName) builds. Open GitHub Releases to download v\(rel.version).")
                    .font(.callout)
                    .foregroundStyle(.secondary)
            }
        default:
            EmptyView()
        }
    }

    @ViewBuilder
    private var nixInstructionsView: some View {
        let info = viewModel.nixUpdate ?? NixUpdatePayload(
            kind: "unknown",
            heading: "Managed by Nix",
            instructions: "Update MacClean through Nix App Store, your Nix profile, or your flake configuration.",
            command: nil
        )
        VStack(alignment: .leading, spacing: 8) {
            Text(info.heading)
                .font(.callout.weight(.semibold))
            Text(info.instructions)
                .font(.callout)
                .foregroundStyle(.secondary)
            if info.kind == "store" {
                Button("Open Nix App Store") {
                    viewModel.openNixAppStore()
                }
                .controlSize(.small)
            }
            if let cmd = info.command {
                HStack {
                    Text(cmd)
                        .font(.system(.callout, design: .monospaced))
                        .textSelection(.enabled)
                    Spacer()
                    Button(viewModel.updateCopiedCommand ? "Copied" : "Copy") {
                        viewModel.copyToClipboard(cmd)
                    }
                    .controlSize(.small)
                }
                .padding(8)
                .background(
                    RoundedRectangle(cornerRadius: 6)
                        .fill(Color(nsColor: .textBackgroundColor))
                        .overlay(RoundedRectangle(cornerRadius: 6).stroke(Color(nsColor: .separatorColor), lineWidth: 1))
                )
            }
        }
        .padding(10)
        .background(
            RoundedRectangle(cornerRadius: 8)
                .fill(Color(nsColor: .controlBackgroundColor))
                .overlay(RoundedRectangle(cornerRadius: 8).stroke(Color(nsColor: .separatorColor), lineWidth: 1))
        )
    }

    @ViewBuilder
    private func footerActions(releaseURL: String) -> some View {
        switch viewModel.updateStatus {
        case .downloading:
            HStack {
                Spacer()
                Button("Hide") { dismiss() }
                Button("Cancel", role: .destructive) {
                    viewModel.cancelUpdateInstall()
                }
                .buttonStyle(.borderedProminent)
                .tint(.red)
            }
        case .verifying, .installing:
            HStack {
                Spacer()
                Button("Installing...") {}
                    .disabled(true)
            }
        case .openedInstaller:
            HStack {
                Spacer()
                Button("Done") { dismiss() }
                    .buttonStyle(.borderedProminent)
            }
        default:
            if viewModel.canSelfInstallUpdate {
                let isRetry = {
                    if case .error = viewModel.updateStatus { return true }
                    return false
                }()
                HStack {
                    Button("Release notes") {
                        if let url = URL(string: releaseURL) {
                            NSWorkspace.shared.open(url)
                        }
                    }
                    .buttonStyle(.borderless)
                    .font(.callout)

                    Button("Skip") {
                        viewModel.skipAvailableUpdate()
                    }
                    .buttonStyle(.borderless)
                    .font(.callout)

                    Spacer()

                    Button("Later") { dismiss() }
                    Button(isRetry ? "Retry Install" : "Download & Install") {
                        viewModel.startUpdateInstall()
                    }
                    .buttonStyle(.borderedProminent)
                    .keyboardShortcut(.defaultAction)
                }
            } else {
                HStack {
                    Button("Skip this version") {
                        viewModel.skipAvailableUpdate()
                    }
                    .buttonStyle(.borderless)
                    .font(.callout)

                    Spacer()

                    Button("Close") { dismiss() }
                    Button("Open Release Page") {
                        if let url = URL(string: releaseURL) {
                            NSWorkspace.shared.open(url)
                        }
                    }
                    .buttonStyle(.borderedProminent)
                }
            }
        }
    }
}
