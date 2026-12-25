import Foundation

enum ArtifactKind: String, Codable, CaseIterable, Hashable {
    case javascript
    case rust
    case android
    case swift
    case python

    var displayName: String {
        switch self {
        case .javascript: return "JS / Bun"
        case .rust: return "Rust"
        case .android: return "Android"
        case .swift: return "Swift"
        case .python: return "Python"
        }
    }

    var symbolName: String {
        switch self {
        case .javascript: return "shippingbox"
        case .rust: return "gearshape.2"
        case .android: return "smartphone"
        case .swift: return "swift"
        case .python: return "terminal"
        }
    }
}

enum CleanMode: String, Codable, CaseIterable, Hashable {
    case moveToTrash
    case deletePermanently

    var displayName: String {
        switch self {
        case .moveToTrash: return "Move to Trash"
        case .deletePermanently: return "Delete Permanently"
        }
    }
}

enum NotificationSchedule: String, Codable, CaseIterable, Hashable {
    case off
    case daily
    case weekly
    case custom

    var displayName: String {
        switch self {
        case .off: return "Off"
        case .daily: return "Daily"
        case .weekly: return "Weekly"
        case .custom: return "Custom"
        }
    }
}

enum InstallChannel: String, Codable, Hashable {
    case macOsApp
    case windowsMsi
    case nix
    case flatpak
    case dev
    case external
}

enum ThresholdField: String, CaseIterable, Identifiable {
    case js = "JS / Bun"
    case rust = "Rust"
    case android = "Android"
    case swift = "Swift"
    case python = "Python"
    case nixGc = "Nix GC"

    var id: String { rawValue }
}

enum TriState: Equatable {
    case unchecked
    case indeterminate
    case checked
}

enum RepoSort: String, CaseIterable {
    case sizeDesc = "Largest"
    case ageDesc = "Oldest"
    case nameAsc = "Name"

    func next() -> RepoSort {
        switch self {
        case .sizeDesc: return .ageDesc
        case .ageDesc: return .nameAsc
        case .nameAsc: return .sizeDesc
        }
    }
}

struct ScanThresholds: Codable, Equatable {
    var jsDays: Int = 7
    var rustDays: Int = 30
    var androidDays: Int = 14
    var swiftDays: Int = 14
    var pythonDays: Int = 14
    var nixGCDays: Int = 14

    func maxAgeDays(for kind: ArtifactKind) -> Int {
        switch kind {
        case .javascript: return jsDays
        case .rust: return rustDays
        case .android: return androidDays
        case .swift: return swiftDays
        case .python: return pythonDays
        }
    }
}

struct NotificationConfig: Codable, Equatable {
    var enabled: Bool = false
    var lowDiskThresholdGb: Int = 20
    var schedule: NotificationSchedule = .weekly
    var customCron: String = "0 9 * * 1"
    var minReclaimableGb: Int = 1

    var lowDiskThresholdBytes: UInt64 {
        UInt64(max(0, lowDiskThresholdGb)) * 1_000_000_000
    }
}

struct AutoCleanConfig: Codable, Equatable {
    var cargoEnabled: Bool = false
    var cargoIntervalDays: Int = 7
}

struct UpdateConfig: Codable, Equatable {
    var autoCheck: Bool = true
    var lastCheckedSecs: UInt64? = nil
    var skippedVersion: String? = nil
}

struct AppConfig: Codable, Equatable {
    var watchedFolders: [String] = []
    var thresholds: ScanThresholds = ScanThresholds()
    var pinnedRepoPaths: [String] = []
    var cleanMode: CleanMode = .moveToTrash
    var showStaleOnly: Bool = true
    var notifications: NotificationConfig = NotificationConfig()
    var autoClean: AutoCleanConfig = AutoCleanConfig()
    var updates: UpdateConfig = UpdateConfig()
}

struct DiskSpace: Codable, Equatable {
    let availableBytes: UInt64
    let totalBytes: UInt64
}

struct WorkerArtifact: Codable, Identifiable, Equatable {
    let id: String
    let path: String
    let relativePath: String
    let kind: ArtifactKind
    let kindDisplayName: String
    let sizeBytes: UInt64
    let sharedCloneBytes: UInt64
    let lastActivitySecs: UInt64?
    let ageDays: Int
    var isStale: Bool
    var isSelected: Bool
}

struct WorkerRepo: Codable, Identifiable, Equatable {
    let id: String
    let rootPath: String
    let displayName: String
    let parentPath: String
    let lastActivitySecs: UInt64
    let daysSinceActivity: Int
    var isPinned: Bool
    var artifacts: [WorkerArtifact]

    var totalSizeBytes: UInt64 {
        artifacts.reduce(0) { $0 + $1.sizeBytes }
    }

    var selectedSizeBytes: UInt64 {
        artifacts.filter(\.isSelected).reduce(0) { $0 + $1.sizeBytes }
    }

    var totalSharedCloneBytes: UInt64 {
        artifacts.reduce(0) { $0 + $1.sharedCloneBytes }
    }

    var selectedSharedCloneBytes: UInt64 {
        artifacts.filter(\.isSelected).reduce(0) { $0 + $1.sharedCloneBytes }
    }

    var hasStaleArtifacts: Bool {
        artifacts.contains(where: \.isStale)
    }
}

struct WorkerSystemItem: Codable, Identifiable, Equatable {
    let id: String
    let idStr: String
    let title: String
    var subtitle: String
    var commandDescription: String
    let estimatedSizeBytes: UInt64?
    let sharedCloneBytes: UInt64
    let isAvailable: Bool
    var isSelected: Bool
    let isCliTask: Bool
}

struct WorkerStatePayload: Codable {
    let config: AppConfig
    let suggestedFolders: [String]
    let appVersion: String
    let installChannel: InstallChannel
    let installChannelDisplayName: String
    let supportsInAppInstall: Bool
    let shouldAutoCheckUpdates: Bool
    let schedulerBackend: String
    let homeDir: String?
}

struct SaveConfigResponsePayload: Codable {
    let state: WorkerStatePayload
    let schedulerMessage: String?
    let schedulerError: String?
}

struct WorkerScanPayload: Codable {
    let repos: [WorkerRepo]
    let systemItems: [WorkerSystemItem]
    let diskSpace: DiskSpace?
    let cancelled: Bool
}

struct WorkerCleanupOutcome: Codable {
    let target: String
    let freedBytes: UInt64?
    let movedToTrash: Bool
    let succeeded: Bool
    let detail: String
}

struct WorkerCleanPayload: Codable {
    let outcomes: [WorkerCleanupOutcome]
    let anyTrashed: Bool
    let cancelled: Bool
    let failures: Int
    let freedBytes: UInt64
    let trashedBytes: UInt64
}

struct ValidateCronPayload: Codable {
    let valid: Bool
    let error: String?
}

struct ReleaseAssetInfo: Codable, Equatable {
    let name: String
    let downloadUrl: String
    let size: UInt64?
    let sha256Url: String?
}

struct ReleaseInfo: Codable, Equatable {
    let version: String
    let tag: String
    let htmlUrl: String
    let body: String
    let publishedAt: String?
    let asset: ReleaseAssetInfo?
}

struct CheckUpdatesPayload: Codable {
    let status: String
    let latestVersion: String?
    let release: ReleaseInfo?
    let canSelfInstall: Bool?
}

struct InstallUpdatePayload: Codable {
    let outcome: String
    let installerPath: String?
}

struct NixUpdatePayload: Codable, Equatable {
    let kind: String
    let heading: String
    let instructions: String
    let command: String?
}

enum UpdateStatus: Equatable {
    case idle
    case checking
    case upToDate(latestVersion: String)
    case available(ReleaseInfo, canSelfInstall: Bool)
    case downloading(release: ReleaseInfo, downloadedBytes: UInt64, totalBytes: UInt64?)
    case verifying(ReleaseInfo)
    case installing(ReleaseInfo)
    case openedInstaller(release: ReleaseInfo, installerPath: String)
    case error(release: ReleaseInfo?, message: String)

    var release: ReleaseInfo? {
        switch self {
        case .available(let r, _),
             .downloading(let r, _, _),
             .verifying(let r),
             .installing(let r),
             .openedInstaller(let r, _):
            return r
        case .error(let r, _):
            return r
        case .idle, .checking, .upToDate:
            return nil
        }
    }

    var isBusy: Bool {
        switch self {
        case .checking, .downloading, .verifying, .installing:
            return true
        default:
            return false
        }
    }
}

func formatBytes(_ bytes: UInt64) -> String {
    let kb = 1_000.0
    let mb = 1_000_000.0
    let gb = 1_000_000_000.0
    let tb = 1_000_000_000_000.0
    let b = Double(bytes)
    if bytes < 1_000 {
        return "\(bytes) B"
    } else if b < mb {
        return String(format: "%.1f KB", b / kb)
    } else if b < gb {
        return String(format: "%.1f MB", b / mb)
    } else if b < tb {
        return String(format: "%.2f GB", b / gb)
    } else {
        return String(format: "%.2f TB", b / tb)
    }
}

func abbreviateHome(_ path: String, homeDir: String?) -> String {
    guard let home = homeDir, !home.isEmpty else { return path }
    if path == home {
        return "~"
    }
    if path.hasPrefix(home + "/") {
        return "~" + path.dropFirst(home.count)
    }
    return path
}
