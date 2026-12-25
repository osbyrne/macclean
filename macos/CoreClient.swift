import Foundation

struct CoreError: LocalizedError {
    let message: String
    var errorDescription: String? { message }
}

struct CoreResponse {
    let op: String
    let message: String
    let dataJSON: Data?
}

final class CoreClient: @unchecked Sendable {
    private let lock = NSLock()
    private var process: Process?
    private var stdinHandle: FileHandle?
    private var nextRequestID: Int = 1
    private var pending: [String: CheckedContinuation<CoreResponse, Error>] = [:]
    private var progressHandlers: [String: @Sendable ([String: Any]) -> Void] = [:]
    private var readBuffer = Data()

    static func locateCoreExecutable() -> URL? {
        let fm = FileManager.default
        if let exeURL = Bundle.main.executableURL {
            let sibling = exeURL.deletingLastPathComponent().appendingPathComponent("macclean-core")
            if fm.isExecutableFile(atPath: sibling.path) {
                return sibling
            }
        }
        let argv0 = URL(fileURLWithPath: CommandLine.arguments[0]).resolvingSymlinksInPath()
        let argvSibling = argv0.deletingLastPathComponent().appendingPathComponent("macclean-core")
        if fm.isExecutableFile(atPath: argvSibling.path) {
            return argvSibling
        }
        for rel in ["target/macclean-core", "target/release/macclean-core", "target/debug/macclean-core"] {
            let candidate = URL(fileURLWithPath: fm.currentDirectoryPath).appendingPathComponent(rel)
            if fm.isExecutableFile(atPath: candidate.path) {
                return candidate
            }
        }
        return nil
    }

    func shutdown() {
        lock.lock()
        let proc = process
        process = nil
        stdinHandle = nil
        let waiters = pending
        pending.removeAll()
        progressHandlers.removeAll()
        lock.unlock()

        if let proc, proc.isRunning {
            proc.terminate()
        }
        for (_, cont) in waiters {
            cont.resume(throwing: CoreError(message: "Core worker stopped."))
        }
    }

    func call(
        op: String,
        params: [String: Any] = [:],
        onProgress: (@Sendable ([String: Any]) -> Void)? = nil
    ) async throws -> CoreResponse {
        try ensureStarted()

        let reqID: String = lock.withLock {
            let id = "req-\(nextRequestID)"
            nextRequestID += 1
            return id
        }
        var payload = params
        payload["op"] = op
        payload["reqId"] = reqID

        let lineData = try JSONSerialization.data(withJSONObject: payload, options: [])
        var framed = lineData
        framed.append(0x0A)

        return try await withCheckedThrowingContinuation { continuation in
            lock.lock()
            guard let writer = stdinHandle, let proc = process, proc.isRunning else {
                lock.unlock()
                continuation.resume(throwing: CoreError(message: "Core worker is not running."))
                return
            }
            pending[reqID] = continuation
            if let onProgress {
                progressHandlers[reqID] = onProgress
            }
            lock.unlock()

            do {
                try writer.write(contentsOf: framed)
            } catch {
                lock.lock()
                let removed = pending.removeValue(forKey: reqID)
                progressHandlers.removeValue(forKey: reqID)
                lock.unlock()
                removed?.resume(
                    throwing: CoreError(
                        message: "Failed to write to core worker: \(error.localizedDescription)"
                    )
                )
            }
        }
    }

    func callDecoded<T: Decodable>(
        _ type: T.Type,
        op: String,
        params: [String: Any] = [:],
        onProgress: (@Sendable ([String: Any]) -> Void)? = nil
    ) async throws -> (T, String) {
        let resp = try await call(op: op, params: params, onProgress: onProgress)
        guard let data = resp.dataJSON else {
            throw CoreError(message: "Core worker returned no data for \(op).")
        }
        let decoded = try JSONDecoder().decode(T.self, from: data)
        return (decoded, resp.message)
    }

    private func ensureStarted() throws {
        lock.lock()
        if let proc = process, proc.isRunning {
            lock.unlock()
            return
        }
        lock.unlock()

        guard let coreURL = Self.locateCoreExecutable() else {
            throw CoreError(message: "Could not locate macclean-core helper binary.")
        }

        let proc = Process()
        proc.executableURL = coreURL
        proc.arguments = ["--worker"]
        var env = ProcessInfo.processInfo.environment
        if env["MACCLEAN_LAUNCH_PATH"] == nil, let arg0 = CommandLine.arguments.first {
            env["MACCLEAN_LAUNCH_PATH"] = arg0
        }
        proc.environment = env

        let stdinPipe = Pipe()
        let stdoutPipe = Pipe()
        let stderrPipe = Pipe()
        proc.standardInput = stdinPipe
        proc.standardOutput = stdoutPipe
        proc.standardError = stderrPipe

        stdoutPipe.fileHandleForReading.readabilityHandler = { [weak self] handle in
            let chunk = handle.availableData
            if chunk.isEmpty {
                handle.readabilityHandler = nil
                self?.handleWorkerExit()
                return
            }
            self?.ingestStdout(chunk)
        }

        stderrPipe.fileHandleForReading.readabilityHandler = { handle in
            let chunk = handle.availableData
            if chunk.isEmpty {
                handle.readabilityHandler = nil
            }
        }

        proc.terminationHandler = { [weak self] _ in
            self?.handleWorkerExit()
        }

        try proc.run()

        lock.lock()
        self.process = proc
        self.stdinHandle = stdinPipe.fileHandleForWriting
        self.readBuffer.removeAll()
        lock.unlock()
    }

    private func ingestStdout(_ chunk: Data) {
        var lines: [Data] = []
        lock.lock()
        readBuffer.append(chunk)
        while let nlIndex = readBuffer.firstIndex(of: 0x0A) {
            let lineData = readBuffer.subdata(in: 0..<nlIndex)
            readBuffer.removeSubrange(0...nlIndex)
            if !lineData.isEmpty {
                lines.append(lineData)
            }
        }
        lock.unlock()

        for lineData in lines {
            handleLine(lineData)
        }
    }

    private func handleLine(_ lineData: Data) {
        guard let obj = try? JSONSerialization.jsonObject(with: lineData) as? [String: Any] else {
            return
        }

        let kind = obj["kind"] as? String ?? ""
        let op = obj["op"] as? String ?? ""
        let reqID = obj["reqId"] as? String ?? ""

        if kind == "progress" {
            lock.lock()
            let handler = progressHandlers[reqID]
            lock.unlock()
            if let data = obj["data"] as? [String: Any] {
                handler?(data)
            }
            return
        }

        lock.lock()
        let continuation = pending.removeValue(forKey: reqID)
        progressHandlers.removeValue(forKey: reqID)
        lock.unlock()

        guard let continuation else { return }

        if kind == "err" {
            let msg = obj["error"] as? String ?? "Operation \(op) failed."
            continuation.resume(throwing: CoreError(message: msg))
            return
        }

        let message = obj["message"] as? String ?? ""
        var dataBytes: Data? = nil
        if let payload = obj["data"], !(payload is NSNull) {
            dataBytes = try? JSONSerialization.data(withJSONObject: payload, options: [])
        }
        continuation.resume(returning: CoreResponse(op: op, message: message, dataJSON: dataBytes))
    }

    private func handleWorkerExit() {
        lock.lock()
        let waiters = pending
        pending.removeAll()
        progressHandlers.removeAll()
        process = nil
        stdinHandle = nil
        lock.unlock()

        for (_, cont) in waiters {
            cont.resume(throwing: CoreError(message: "Background core worker exited unexpectedly."))
        }
    }
}
