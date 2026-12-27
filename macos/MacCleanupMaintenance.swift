import AppKit

enum MacMaintenance {
    enum Operation: Identifiable {
        case emptyTrash, unifiedLogs
        case snapshot(String)
        case runtimes(String)
        case unavailable(String)

        var id: String { title }
        var title: String {
            switch self {
            case .unifiedLogs: return "Erase unified logs"
            case .emptyTrash: return "Empty Trash"
            case .snapshot(let date): return "Remove snapshot " + date
            case .runtimes: return "Remove unused simulator runtimes"
            case .unavailable: return "Delete unavailable simulators"
            }
        }
        var warning: String {
            switch self {
            case .unifiedLogs: return "This permanently erases stored system logs and diagnostic history for all users. You cannot undo this."
            case .emptyTrash: return "All items in Finder’s Trash, including connected volumes, will be lost."
            case .snapshot: return "This permanently removes the local restore point. Backup disks are unaffected."
            case .runtimes(let output): return "Xcode will remove runtimes unused for 60 days. You may need to download them again.\n" + output
            case .unavailable(let output): return "Xcode will permanently remove these devices and all their app data.\n" + output
            }
        }
    }

    static func command(_ path: String, _ arguments: [String]) -> String {
        let task = Process()
        task.executableURL = URL(fileURLWithPath: path)
        task.arguments = arguments
        let pipe = Pipe()
        task.standardOutput = pipe
        task.standardError = pipe
        do {
            try task.run()
            let output = String(decoding: pipe.fileHandleForReading.readDataToEndOfFile(), as: UTF8.self)
                .trimmingCharacters(in: .whitespacesAndNewlines)
            task.waitUntilExit()
            if task.terminationStatus != 0 { return "Failed · " + output }
            return output.isEmpty ? "Completed" : output
        } catch { return "Failed · " + error.localizedDescription }
    }

    static func simulatorPreview(runtimes: Bool) -> String {
        if runtimes {
            let output = command("/usr/bin/xcrun", ["simctl", "runtime", "delete", "--notUsedSinceDays", "60", "--dry-run"])
            return output.hasSuffix("No matching images found to delete") ? "No matching runtimes" : output
        }
        let output = command("/usr/bin/xcrun", ["simctl", "list", "-j", "devices", "unavailable"])
        guard let json = try? JSONSerialization.jsonObject(with: Data(output.utf8)) as? [String: Any],
              let devices = json["devices"] as? [String: [[String: Any]]] else { return "Failed · " + output }
        let names = devices.values.flatMap { $0 }.compactMap { device -> String? in
            guard let name = device["name"] as? String, let id = device["udid"] as? String,
                  UUID(uuidString: id) != nil, device["isAvailable"] as? Bool == false,
                  device["state"] as? String == "Shutdown" else { return nil }
            return name + " · " + id
        }
        return names.isEmpty ? "No unavailable simulators" : names.sorted().joined(separator: "\n")
    }

    static func canRemove(_ preview: String) -> Bool {
        !preview.isEmpty && !preview.hasPrefix("Failed") && !preview.hasPrefix("No ") && preview != "Completed"
    }

    static func perform(_ operation: Operation) -> String {
        switch operation {
        case .unifiedLogs:
            return command("/usr/bin/osascript", ["-e", "do shell script \"/usr/bin/log erase --all\" with administrator privileges"])
        case .emptyTrash:
            return command("/usr/bin/osascript", ["-e", "tell application id \"com.apple.finder\" to empty trash"])
        case .snapshot(let value):
            let snapshots = command("/usr/bin/tmutil", ["listlocalsnapshots", "/"])
            guard snapshots.components(separatedBy: .newlines).compactMap(MacCleanupView.snapshotDate).contains(value),
                  command("/usr/bin/tmutil", ["status"]).contains("Running = 0;") else {
                return "Skipped · snapshot changed or backup status unavailable or busy"
            }
            return command("/usr/bin/osascript", ["-e", "do shell script \"/usr/bin/tmutil deletelocalsnapshots \(value)\" with administrator privileges"])
        case .runtimes(let preview):
            guard canRemove(preview), simulatorPreview(runtimes: true) == preview,
                  !NSWorkspace.shared.runningApplications.contains(where: {
                      ["com.apple.dt.Xcode", "com.apple.iphonesimulator"].contains($0.bundleIdentifier ?? "")
                  }) else { return "Skipped · preview changed or Xcode or Simulator is running" }
            let booted = command("/usr/bin/xcrun", ["simctl", "list", "-j", "devices", "booted"])
            guard let json = try? JSONSerialization.jsonObject(with: Data(booted.utf8)) as? [String: Any],
                  let devices = json["devices"] as? [String: [[String: Any]]],
                  devices.values.allSatisfy(\.isEmpty) else { return "Skipped · check running simulators" }
            return command("/usr/bin/xcrun", ["simctl", "runtime", "delete", "--notUsedSinceDays", "60"])
        case .unavailable(let preview):
            guard canRemove(preview), simulatorPreview(runtimes: false) == preview else { return "Skipped · preview changed" }
            let identifiers = preview.components(separatedBy: .newlines).compactMap { UUID(uuidString: String($0.suffix(36)))?.uuidString }
            guard !identifiers.isEmpty else { return "Skipped · invalid simulator identifiers" }
            return command("/usr/bin/xcrun", ["simctl", "delete"] + identifiers)
        }
    }

    static func managedSizes(home: URL) -> [String: Int] {
        let paths = [
            "Device backups": "Library/Application Support/MobileSync/Backup",
            "Deleted user images": "/Users/Deleted Users",
            "Simulator imports": "/Library/Developer/CoreSimulator/Images/Inbox",
            "Diagnostic support files": "/var/db/uuidtext",
            "Downloaded models": ".cache/huggingface/hub",
            "Mail": "Library/Mail", "Claude virtual machines": "Library/Application Support/Claude/vm_bundles",
            "OrbStack": ".orbstack/data", "Docker": "Library/Containers/com.docker.docker/Data/vms",
            "Ollama models": ".ollama/models", "Apple sound library": "/Library/Application Support/Logic",
            "macOS install data": "/macOS Install Data", "System updates": "/Library/Updates",
            "iCloud Drive Trash": "Library/Mobile Documents/com~apple~CloudDocs/.Trash"
        ]
        var sizes = [String: Int]()
        for (label, path) in paths {
            let url = path.hasPrefix("/") ? URL(fileURLWithPath: path) : home.appendingPathComponent(path)
            guard FileManager.default.fileExists(atPath: url.path), url.resolvingSymlinksInPath().path == url.path else { continue }
            let output = command("/usr/bin/du", ["-sk", url.path])
            if let number = output.split(separator: "\t").first, let kb = Int(number) { sizes[label] = kb * 1024 }
        }
        return sizes
    }
}
