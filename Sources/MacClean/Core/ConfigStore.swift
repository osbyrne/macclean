import Foundation

public struct AppConfig: Codable, Equatable, Sendable {
    public var watchedFolders: [String]
    public var thresholds: ScanThresholds
    public var pinnedRepoPaths: Set<String>
    public var cleanMode: CleanMode
    public var showStaleOnly: Bool

    public init(
        watchedFolders: [String] = AppConfig.defaultWatchedFolders(),
        thresholds: ScanThresholds = ScanThresholds(),
        pinnedRepoPaths: Set<String> = [],
        cleanMode: CleanMode = .moveToTrash,
        showStaleOnly: Bool = true
    ) {
        self.watchedFolders = watchedFolders
        self.thresholds = thresholds
        self.pinnedRepoPaths = pinnedRepoPaths
        self.cleanMode = cleanMode
        self.showStaleOnly = showStaleOnly
    }

    public static func defaultWatchedFolders() -> [String] {
        let home = FileManager.default.homeDirectoryForCurrentUser
        let defaultCode = home.appendingPathComponent("code").path
        if FileManager.default.fileExists(atPath: defaultCode) {
            return [defaultCode]
        }
        return []
    }
}

public final class ConfigStore: Sendable {
    private let key = "com.osbyrne.macclean.config.v1"

    public init() {}

    public func load() -> AppConfig {
        guard let data = UserDefaults.standard.data(forKey: key),
              let config = try? JSONDecoder().decode(AppConfig.self, from: data)
        else {
            return AppConfig()
        }
        return config
    }

    public func save(_ config: AppConfig) {
        if let data = try? JSONEncoder().encode(config) {
            UserDefaults.standard.set(data, forKey: key)
        }
    }
}
