import Foundation

enum MacRemoval: Sendable {
    case standard, trashOnly, evict, truncate
}

struct MacExclusions {
    let paths: Set<String>

    func covers(_ path: String) -> Bool {
        paths.contains { rule in
            if rule == "/" { return true }
            if !rule.contains("*") && !rule.contains("?") {
                return path == rule || path.hasPrefix(rule + "/") || rule.hasPrefix(path + "/")
            }
            var part = path
            while part.count > 1 {
                if fnmatch(rule, part, FNM_PATHNAME) == 0 { return true }
                part = (part as NSString).deletingLastPathComponent
            }
            return false
        }
    }
}

enum MacSafety {
    static let protectedNames: Set<String> = [
        ".noclean", ".git", "cookies", "cookies-journal", "login data", "history", "bookmarks",
        "local storage", "indexeddb", "sessions", "session storage", "org.sparkle-project.sparkle",
        "keychains", "passwords", "logins.json", "key4.db", "cookies.sqlite", "places.sqlite",
        "extensions", "local extension settings", "sync extension settings", "web data", "wallets",
        "credentials", "auth.json", "conversations", "projects", "backups", "models"
    ]

    static func protectedBundle(_ id: String) -> Bool {
        let lower = id.lowercased()
        return ["1password", "agilebits", "bitwarden", "keepass", "keychain", "lastpass", "dashlane",
                "password", "vpn", "tailscale", "wireguard", "littlesnitch", "proxifier",
                "authenticator", "yubico", "wallet", "cryptomator", "com.osbyrne.macclean",
                "com.apple.intelligence", "com.apple.siri", "com.apple.akd"].contains { lower.contains($0) }
    }

    static func permitted(_ url: URL, home: URL) -> Bool {
        let path = url.path
        guard path == url.standardizedFileURL.path, url.resolvingSymlinksInPath().path == path else { return false }
        guard (try? url.resourceValues(forKeys: [.isSymbolicLinkKey]).isSymbolicLink) != true else { return false }
        var ancestor = url.deletingLastPathComponent()
        while ancestor.path.count > 1 {
            if FileManager.default.fileExists(atPath: ancestor.appendingPathComponent(".noclean").path) { return false }
            if ancestor.path == home.path { break }
            ancestor.deleteLastPathComponent()
        }
        return true
    }

    struct Contents {
        var bytes = 0
        var fingerprint = 0
    }

    static func measure(_ directory: URL, exclusions: MacExclusions) throws -> Contents? {
        let keys: [URLResourceKey] = [.linkCountKey, .fileAllocatedSizeKey, .fileResourceTypeKey, .isMountTriggerKey,
                                      .contentModificationDateKey, .fileResourceIdentifierKey, .volumeIdentifierKey]
        let volume = try directory.resourceValues(forKeys: [.volumeIdentifierKey]).volumeIdentifier
        var failure: Error?
        guard let files = FileManager.default.enumerator(at: directory, includingPropertiesForKeys: keys,
            errorHandler: { _, error in failure = error; return false }) else { throw CocoaError(.fileReadNoPermission) }
        var result = Contents()
        var hardLinks = Set<AnyHashable>()
        let patterns = MacExclusions(paths: exclusions.paths.filter { $0.contains("*") || $0.contains("?") })
        for case let file as URL in files {
            let info = try file.resourceValues(forKeys: Set(keys))
            guard info.isMountTrigger != true, info.volumeIdentifier?.isEqual(volume) == true,
                  !protectedNames.contains(file.lastPathComponent.lowercased()),
                  !["keychain-db", "kdbx", "pem", "p12", "app"].contains(file.pathExtension.lowercased()),
                  !patterns.covers(file.path) else { return nil }
            switch info.fileResourceType {
            case .directory, .symbolicLink: break
            case .regular:
                if (info.linkCount ?? 1) > 1, let id = info.fileResourceIdentifier as? AnyHashable {
                    if hardLinks.insert(id).inserted { result.bytes += info.fileAllocatedSize ?? 0 }
                } else { result.bytes += info.fileAllocatedSize ?? 0 }
            default: return nil
            }
            var hash = Hasher()
            hash.combine(file.path)
            hash.combine(info.contentModificationDate)
            hash.combine(info.fileResourceIdentifier?.hash)
            result.fingerprint ^= hash.finalize()
        }
        if let failure { throw failure }
        return result
    }

    static func canReadProtectedData() -> Bool? {
        let fd = open("/Library/Application Support/com.apple.TCC/TCC.db", O_RDONLY | O_CLOEXEC | O_NOFOLLOW)
        guard fd >= 0 else { return errno == EPERM || errno == EACCES ? false : nil }
        close(fd)
        return true
    }

    static func openFiles() -> Set<String>? {
        let task = Process()
        task.executableURL = URL(fileURLWithPath: "/usr/sbin/lsof")
        task.arguments = ["-nP", "-F0n"]
        let pipe = Pipe()
        task.standardOutput = pipe
        task.standardError = FileHandle.nullDevice
        do { try task.run() } catch { return nil }
        let data = pipe.fileHandleForReading.readDataToEndOfFile()
        task.waitUntilExit()
        guard task.terminationStatus == 0 else { return nil }
        var paths = Set<String>()
        for field in data.split(separator: 0) where field.starts(with: [110, 47]) {
            var path = String(decoding: field.dropFirst(), as: UTF8.self)
            if path.hasPrefix("/private/var/") { path.removeFirst(8) }
            while path.count > 1 && paths.insert(path).inserted {
                path = (path as NSString).deletingLastPathComponent
            }
        }
        return paths.isEmpty ? nil : paths
    }

    static func inUse(_ path: String, paths: Set<String>) -> Bool {
        paths.contains(path) || (path.hasPrefix("/private/var/") && paths.contains(String(path.dropFirst(8))))
    }
}
