import Foundation

public enum ArtifactKind: String, CaseIterable, Codable, Identifiable, Sendable {
    case javascript
    case rust
    case android
    case swift
    case python

    public var id: String { rawValue }

    public var displayName: String {
        switch self {
        case .javascript: return "JS / Bun"
        case .rust: return "Rust"
        case .android: return "Android"
        case .swift: return "Swift"
        case .python: return "Python"
        }
    }

    public var defaultMaxAgeDays: Int {
        switch self {
        case .javascript: return 7
        case .rust: return 30
        case .android: return 14
        case .swift: return 14
        case .python: return 14
        }
    }

    public var symbolName: String {
        switch self {
        case .javascript: return "shippingbox"
        case .rust: return "gearshape.2"
        case .android: return "candybarphone"
        case .swift: return "swift"
        case .python: return "terminal"
        }
    }
}

public struct ArtifactItem: Identifiable, Hashable, Sendable {
    public let id: String
    public let url: URL
    public let relativePath: String
    public let kind: ArtifactKind
    public let sizeBytes: Int64
    public let isStale: Bool
    public var isSelected: Bool

    public init(
        url: URL,
        relativePath: String,
        kind: ArtifactKind,
        sizeBytes: Int64,
        isStale: Bool,
        isSelected: Bool
    ) {
        self.id = url.path
        self.url = url
        self.relativePath = relativePath
        self.kind = kind
        self.sizeBytes = sizeBytes
        self.isStale = isStale
        self.isSelected = isSelected
    }
}

public struct RepoGroup: Identifiable, Hashable, Sendable {
    public let id: String
    public let rootURL: URL
    public let displayName: String
    public let parentPath: String
    public let lastActivityDate: Date
    public var artifacts: [ArtifactItem]
    public var isPinned: Bool

    public init(
        rootURL: URL,
        displayName: String,
        parentPath: String,
        lastActivityDate: Date,
        artifacts: [ArtifactItem],
        isPinned: Bool
    ) {
        self.id = rootURL.path
        self.rootURL = rootURL
        self.displayName = displayName
        self.parentPath = parentPath
        self.lastActivityDate = lastActivityDate
        self.artifacts = artifacts
        self.isPinned = isPinned
    }

    public var totalSizeBytes: Int64 {
        artifacts.reduce(0) { $0 + $1.sizeBytes }
    }

    public var selectedSizeBytes: Int64 {
        artifacts.filter(\.isSelected).reduce(0) { $0 + $1.sizeBytes }
    }

    public var hasStaleArtifacts: Bool {
        artifacts.contains(where: \.isStale)
    }

    public var daysSinceActivity: Int {
        max(0, Calendar.current.dateComponents([.day], from: lastActivityDate, to: Date()).day ?? 0)
    }
}

public enum SystemCleanupKind: String, CaseIterable, Identifiable, Sendable {
    case bunCache
    case xcodeDerivedData
    case homebrew
    case nixGC
    case nixOptimise

    public var id: String { rawValue }
}

public struct SystemCleanupItem: Identifiable, Hashable, Sendable {
    public let id: SystemCleanupKind
    public let title: String
    public let subtitle: String
    public let commandDescription: String
    public let estimatedSizeBytes: Int64?
    public let isAvailable: Bool
    public var isSelected: Bool

    public init(
        id: SystemCleanupKind,
        title: String,
        subtitle: String,
        commandDescription: String,
        estimatedSizeBytes: Int64?,
        isAvailable: Bool,
        isSelected: Bool
    ) {
        self.id = id
        self.title = title
        self.subtitle = subtitle
        self.commandDescription = commandDescription
        self.estimatedSizeBytes = estimatedSizeBytes
        self.isAvailable = isAvailable
        self.isSelected = isSelected
    }
}

public enum CleanMode: String, CaseIterable, Codable, Identifiable, Sendable {
    case moveToTrash
    case deletePermanently

    public var id: String { rawValue }

    public var displayName: String {
        switch self {
        case .moveToTrash: return "Move to Trash"
        case .deletePermanently: return "Delete Permanently"
        }
    }
}

public struct CleanupLogEntry: Identifiable, Sendable {
    public let id = UUID()
    public let timestamp: Date
    public let target: String
    public let freedBytes: Int64?
    public let succeeded: Bool
    public let detail: String

    public init(
        timestamp: Date = Date(),
        target: String,
        freedBytes: Int64?,
        succeeded: Bool,
        detail: String
    ) {
        self.timestamp = timestamp
        self.target = target
        self.freedBytes = freedBytes
        self.succeeded = succeeded
        self.detail = detail
    }
}

public struct ScanThresholds: Codable, Equatable, Sendable {
    public var jsDays: Int
    public var rustDays: Int
    public var androidDays: Int
    public var swiftDays: Int
    public var pythonDays: Int
    public var nixGCDays: Int

    public init(
        jsDays: Int = ArtifactKind.javascript.defaultMaxAgeDays,
        rustDays: Int = ArtifactKind.rust.defaultMaxAgeDays,
        androidDays: Int = ArtifactKind.android.defaultMaxAgeDays,
        swiftDays: Int = ArtifactKind.swift.defaultMaxAgeDays,
        pythonDays: Int = ArtifactKind.python.defaultMaxAgeDays,
        nixGCDays: Int = 14
    ) {
        self.jsDays = jsDays
        self.rustDays = rustDays
        self.androidDays = androidDays
        self.swiftDays = swiftDays
        self.pythonDays = pythonDays
        self.nixGCDays = nixGCDays
    }

    public func maxAgeDays(for kind: ArtifactKind) -> Int {
        switch kind {
        case .javascript: return jsDays
        case .rust: return rustDays
        case .android: return androidDays
        case .swift: return swiftDays
        case .python: return pythonDays
        }
    }
}

public enum ByteFormatting {
    public static func string(from bytes: Int64) -> String {
        let formatter = ByteCountFormatter()
        formatter.allowedUnits = [.useBytes, .useKB, .useMB, .useGB, .useTB]
        formatter.countStyle = .file
        return formatter.string(fromByteCount: bytes)
    }
}
