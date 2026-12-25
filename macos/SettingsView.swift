import SwiftUI

struct SettingsView: View {
    @ObservedObject var viewModel: MacCleanViewModel
    @Environment(\.dismiss) private var dismiss

    var body: some View {
        VStack(spacing: 0) {
            HStack {
                Text("Settings")
                    .font(.title2.weight(.semibold))
                Spacer()
            }
            .padding(.horizontal, 20)
            .padding(.top, 16)
            .padding(.bottom, 10)

            Divider()

            Form {
                watchedFoldersSection
                thresholdsSection
                cleanupSection
                proactiveAlertsSection
                updatesSection
            }
            .formStyle(.grouped)

            Divider()

            HStack {
                Button("Send test notification") {
                    viewModel.sendTestNotification()
                }
                .controlSize(.small)

                if let fb = viewModel.notificationFeedback {
                    Text(fb.message)
                        .font(.caption)
                        .foregroundStyle(fb.isError ? .red : .green)
                }

                Spacer()

                Button("Done") {
                    viewModel.notificationFeedback = nil
                    dismiss()
                }
                .keyboardShortcut(.defaultAction)
                .buttonStyle(.borderedProminent)
            }
            .padding(.horizontal, 20)
            .padding(.vertical, 12)
        }
        .frame(width: 600, height: 620)
    }

    // MARK: - Watched Folders

    private var watchedFoldersSection: some View {
        Section("Watched Folders") {
            if viewModel.config.watchedFolders.isEmpty {
                Text("No folders selected")
                    .foregroundStyle(.secondary)
            } else {
                ForEach(viewModel.config.watchedFolders, id: \.self) { folder in
                    HStack {
                        Image(systemName: "folder.fill")
                            .foregroundStyle(Color.accentColor)
                        Text(abbreviateHome(folder, homeDir: viewModel.homeDir))
                            .font(.system(.callout, design: .monospaced))
                        Spacer()
                        Button {
                            viewModel.removeWatchedFolder(folder)
                        } label: {
                            Image(systemName: "minus.circle")
                                .foregroundStyle(.secondary)
                        }
                        .buttonStyle(.plain)
                        .help("Remove folder")
                    }
                }
            }
            Button {
                viewModel.chooseWatchedFolders()
            } label: {
                Label("Add Folder...", systemImage: "plus")
            }
        }
    }

    // MARK: - Age Thresholds

    private var thresholdsSection: some View {
        Section("Age Thresholds") {
            ForEach(ThresholdField.allCases) { field in
                let days = viewModel.thresholdValue(for: field)
                HStack {
                    Text(field.rawValue)
                    Spacer()
                    HStack(spacing: 4) {
                        ForEach([7, 14, 30, 90], id: \.self) { preset in
                            Button("\(preset)d") {
                                viewModel.setThreshold(field, days: preset)
                            }
                            .buttonStyle(.bordered)
                            .tint(days == preset ? .accentColor : .secondary)
                            .controlSize(.mini)
                        }
                    }
                    Stepper(
                        value: Binding(
                            get: { viewModel.thresholdValue(for: field) },
                            set: { viewModel.setThreshold(field, days: $0) }
                        ),
                        in: 1...365
                    ) {
                        Text("\(days)d")
                            .font(.callout.monospacedDigit())
                            .frame(width: 38, alignment: .trailing)
                    }
                }
            }
        }
    }

    // MARK: - Cleanup Behavior

    private var cleanupSection: some View {
        Section("Cleanup") {
            Picker("Mode", selection: Binding(
                get: { viewModel.config.cleanMode },
                set: { viewModel.setCleanMode($0) }
            )) {
                Text("Move to Trash").tag(CleanMode.moveToTrash)
                Text("Delete Permanently").tag(CleanMode.deletePermanently)
            }
            .pickerStyle(.segmented)

            Toggle(isOn: Binding(
                get: { viewModel.config.showStaleOnly },
                set: { viewModel.setShowStaleOnly($0) }
            )) {
                VStack(alignment: .leading, spacing: 2) {
                    Text("Stale repos only")
                    Text("Hide repositories with no stale artifacts")
                        .font(.caption)
                        .foregroundStyle(.secondary)
                }
            }

            Toggle(isOn: Binding(
                get: { viewModel.config.autoClean.cargoEnabled },
                set: { viewModel.setAutoCargoEnabled($0) }
            )) {
                VStack(alignment: .leading, spacing: 2) {
                    Text("Automatically clean Cargo builds")
                    Text("Every \(viewModel.config.autoClean.cargoIntervalDays) day(s), only stale target/ folders; always moves to Trash")
                        .font(.caption)
                        .foregroundStyle(.secondary)
                }
            }

            HStack {
                Text("Cargo cleanup interval")
                    .foregroundStyle(viewModel.config.autoClean.cargoEnabled ? .primary : .secondary)
                Spacer()
                ForEach([1, 7, 14, 30], id: \.self) { days in
                    Button("\(days)d") {
                        viewModel.setAutoCargoIntervalDays(days)
                    }
                    .buttonStyle(.bordered)
                    .tint(viewModel.config.autoClean.cargoIntervalDays == days ? .accentColor : .secondary)
                    .controlSize(.small)
                    .disabled(!viewModel.config.autoClean.cargoEnabled)
                }
            }
        }
    }

    // MARK: - Proactive Alerts

    private var proactiveAlertsSection: some View {
        let notif = viewModel.config.notifications
        return Section {
            Toggle(isOn: Binding(
                get: { notif.enabled },
                set: { viewModel.setNotificationsEnabled($0) }
            )) {
                VStack(alignment: .leading, spacing: 2) {
                    Text("Enable background checks")
                    Text("Runs a lightweight background check and sends native notifications")
                        .font(.caption)
                        .foregroundStyle(.secondary)
                }
            }

            HStack {
                VStack(alignment: .leading, spacing: 2) {
                    Text("Low disk space alert")
                    Text("Notify when free space drops below threshold")
                        .font(.caption)
                        .foregroundStyle(.secondary)
                }
                Spacer()
                ForEach([10, 20, 50], id: \.self) { gb in
                    Button("\(gb) GB") {
                        viewModel.setLowDiskThresholdGB(gb)
                    }
                    .buttonStyle(.bordered)
                    .tint(notif.lowDiskThresholdGb == gb ? .accentColor : .secondary)
                    .controlSize(.mini)
                    .disabled(!notif.enabled)
                }
                Stepper(
                    value: Binding(
                        get: { notif.lowDiskThresholdGb },
                        set: { viewModel.setLowDiskThresholdGB($0) }
                    ),
                    in: 5...500,
                    step: 5
                ) {
                    Text("\(notif.lowDiskThresholdGb) GB")
                        .font(.callout.monospacedDigit())
                        .frame(width: 48, alignment: .trailing)
                }
                .disabled(!notif.enabled)
            }

            Picker("Periodic reminder", selection: Binding(
                get: { notif.schedule },
                set: { viewModel.setNotificationSchedule($0) }
            )) {
                ForEach(NotificationSchedule.allCases, id: \.self) { sched in
                    Text(sched.displayName).tag(sched)
                }
            }
            .pickerStyle(.segmented)
            .disabled(!notif.enabled)

            if notif.schedule == .custom {
                HStack {
                    Text(
                        viewModel.customCronValid
                            ? "Cron (min hour day month weekday)"
                            : "Invalid 5-field cron (e.g. 0 9 * * 1)"
                    )
                    .font(.caption)
                    .foregroundStyle(viewModel.customCronValid ? Color.secondary : Color.red)
                    Spacer()
                    TextField("0 9 * * 1", text: Binding(
                        get: { notif.customCron },
                        set: { viewModel.setCustomCron($0) }
                    ))
                    .textFieldStyle(.roundedBorder)
                    .font(.system(.callout, design: .monospaced))
                    .frame(width: 140)
                    .disabled(!notif.enabled)
                }
            }

            Picker("Ignore small cleanups", selection: Binding(
                get: { notif.minReclaimableGb },
                set: { viewModel.setMinReclaimableGB($0) }
            )) {
                Text("Any").tag(0)
                Text("1 GB").tag(1)
                Text("5 GB").tag(5)
            }
            .pickerStyle(.segmented)
            .disabled(!notif.enabled)
        } header: {
            HStack {
                Text("Proactive Alerts")
                Spacer()
                if !notif.enabled {
                    BadgePill(text: "Paused", color: .secondary)
                } else if notif.schedule == .custom && !viewModel.customCronValid {
                    BadgePill(text: "Invalid cron", color: .red)
                } else {
                    BadgePill(text: "\(viewModel.schedulerBackend) active", color: .green)
                }
            }
        }
    }

    // MARK: - Updates

    private var updatesSection: some View {
        let autoSubtitle: String = {
            if viewModel.installChannel == .nix {
                return "Notify when a new GitHub release is available (never modifies /nix/store)"
            } else if viewModel.supportsInAppInstall {
                return "Check GitHub Releases in the background and show an Update button when available"
            }
            return "Notify when a new GitHub release is available"
        }()

        let statusInfo: (String, Color) = {
            switch viewModel.updateStatus {
            case .idle:
                return ("Current version: v\(viewModel.appVersion)", .secondary)
            case .checking:
                return ("Checking GitHub Releases...", .secondary)
            case .upToDate(let v):
                return ("Up to date (v\(v))", .green)
            case .available(let r, _):
                return ("MacClean v\(r.version) is available", .accentColor)
            case .downloading:
                return ("Downloading update...", .accentColor)
            case .verifying:
                return ("Verifying SHA-256 checksum...", .accentColor)
            case .installing:
                return ("Installing update...", .accentColor)
            case .openedInstaller:
                return ("Verified installer opened", .green)
            case .error(_, let msg):
                return ("Update check failed: \(msg)", .red)
            }
        }()

        return Section {
            Toggle(isOn: Binding(
                get: { viewModel.config.updates.autoCheck },
                set: { viewModel.setAutoCheckUpdates($0) }
            )) {
                VStack(alignment: .leading, spacing: 2) {
                    Text("Check for updates automatically")
                    Text(autoSubtitle)
                        .font(.caption)
                        .foregroundStyle(.secondary)
                }
            }

            HStack {
                Text(statusInfo.0)
                    .font(.callout)
                    .foregroundStyle(statusInfo.1)
                Spacer()
                if viewModel.updateStatus.release != nil {
                    Button("View update") {
                        dismiss()
                        viewModel.openUpdateSheet()
                    }
                    .buttonStyle(.borderedProminent)
                    .controlSize(.small)
                }
                Button(viewModel.updateStatus == .checking ? "Checking..." : "Check now") {
                    viewModel.checkForUpdates(manual: true)
                }
                .controlSize(.small)
                .disabled(viewModel.updateStatus.isBusy)
            }
        } header: {
            HStack {
                Text("Updates")
                Spacer()
                BadgePill(
                    text: "v\(viewModel.appVersion) · \(viewModel.installChannelDisplayName)",
                    color: .secondary
                )
            }
        }
    }
}
