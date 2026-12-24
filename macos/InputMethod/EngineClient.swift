import Foundation
import Darwin

/// Synchronous client for the Imee engine daemon over its newline-delimited
/// JSON Unix-domain socket protocol. The same protocol is used on Windows over
/// named pipes by the TSF bridge and Rune settings application.
final class EngineClient {
    private var fd: Int32 = -1
    private var readBuffer = Data()
    private let homeDirectory: URL

    init() {
        if let raw = ProcessInfo.processInfo.environment["IMEE_HOME"], !raw.isEmpty {
            homeDirectory = URL(fileURLWithPath: raw)
        } else {
            let base = FileManager.default.urls(for: .applicationSupportDirectory, in: .userDomainMask).first
                ?? URL(fileURLWithPath: NSHomeDirectory()).appendingPathComponent("Library/Application Support")
            homeDirectory = base.appendingPathComponent("Imee")
        }
    }

    var homePath: String { homeDirectory.path }

    private var socketPath: String {
        // Must match imee-core AppPaths::pipe_name on Unix (FNV-1a of lowercased home).
        var hash: UInt64 = 0xcbf29ce484222325
        for byte in homeDirectory.path.lowercased().utf8 {
            hash ^= UInt64(byte)
            hash = hash &* 0x100000001b3
        }
        return String(format: "/tmp/imee-engine-%016llx.sock", hash)
    }

    func close() {
        if fd >= 0 {
            Darwin.close(fd)
            fd = -1
        }
        readBuffer.removeAll()
    }

    deinit { close() }

    func request(_ payload: [String: Any], timeoutMs: Int32 = 2000) -> [String: Any]? {
        for attempt in 0..<2 {
            if !ensureConnected() {
                if attempt == 0 { continue }
                return nil
            }
            guard var data = try? JSONSerialization.data(withJSONObject: payload, options: []) else {
                return nil
            }
            data.append(0x0A)
            if writeAll(data) {
                if let response = readMessage(timeoutMs: timeoutMs) {
                    if let obj = try? JSONSerialization.jsonObject(with: response) as? [String: Any] {
                        return obj
                    }
                    return nil
                }
            }
            // Broken pipe or daemon restart: reconnect once and retry.
            close()
            if attempt == 0 {
                usleep(80_000)
            }
        }
        return nil
    }

    private func ensureConnected() -> Bool {
        if fd >= 0 { return true }
        if connectSocket(timeoutMs: 120) {
            if requestRaw(["op": "create_session"], timeoutMs: 1500) != nil {
                return true
            }
            close()
        }
        spawnEngine()
        let deadline = Date().addingTimeInterval(4.0)
        while Date() < deadline {
            if connectSocket(timeoutMs: 200) {
                if requestRaw(["op": "create_session"], timeoutMs: 1500) != nil {
                    return true
                }
                close()
            }
            usleep(100_000)
        }
        return false
    }

    /// Connect + one protocol exchange without recursively re-entering ensureConnected.
    private func requestRaw(_ payload: [String: Any], timeoutMs: Int32) -> [String: Any]? {
        guard var data = try? JSONSerialization.data(withJSONObject: payload, options: []) else {
            return nil
        }
        data.append(0x0A)
        guard writeAll(data), let response = readMessage(timeoutMs: timeoutMs) else {
            return nil
        }
        return (try? JSONSerialization.jsonObject(with: response)) as? [String: Any]
    }

    private func connectSocket(timeoutMs: Int32) -> Bool {
        let fd = Darwin.socket(AF_UNIX, SOCK_STREAM, 0)
        if fd < 0 { return false }
        var addr = sockaddr_un()
        addr.sun_family = sa_family_t(AF_UNIX)
        let path = socketPath
        let pathBytes = Array(path.utf8CString)
        let maxLen = MemoryLayout.size(ofValue: addr.sun_path)
        if pathBytes.count > maxLen {
            Darwin.close(fd)
            return false
        }
        withUnsafeMutableBytes(of: &addr.sun_path) { raw in
            pathBytes.withUnsafeBytes { src in
                raw.copyMemory(from: src)
            }
        }
        let len = socklen_t(MemoryLayout<sockaddr_un>.size)
        withUnsafePointer(to: &addr) { ptr in
            ptr.withMemoryRebound(to: sockaddr.self, capacity: 1) { sockPtr in
                // A local AF_UNIX connect is effectively immediate; set non-blocking
                // via poll only for safety on a stale socket path.
                _ = Darwin.connect(fd, sockPtr, len)
            }
        }
        var revents: Int16 = 0
        var pfd = pollfd(fd: fd, events: Int16(POLLOUT), revents: 0)
        let pr = Darwin.poll(&pfd, 1, timeoutMs)
        if pr <= 0 {
            Darwin.close(fd)
            return false
        }
        revents = pfd.revents
        if (revents & Int16(POLLERR)) != 0 || (revents & Int16(POLLHUP)) != 0 {
            Darwin.close(fd)
            return false
        }
        // Verify the connection actually succeeded (poll can report writable
        // for a failed AF_UNIX connect).
        var err: Int32 = 0
        var errLen = socklen_t(MemoryLayout<Int32>.size)
        if getsockopt(fd, SOL_SOCKET, SO_ERROR, &err, &errLen) != 0 || err != 0 {
            Darwin.close(fd)
            return false
        }
        self.fd = fd
        self.readBuffer.removeAll()
        return true
    }

    private func writeAll(_ data: Data) -> Bool {
        if fd < 0 { return false }
        var offset = 0
        return data.withUnsafeBytes { raw -> Bool in
            guard let base = raw.bindMemory(to: UInt8.self).baseAddress else { return false }
            while offset < data.count {
                let n = Darwin.send(fd, base + offset, data.count - offset, 0)
                if n < 0 {
                    if errno == EINTR { continue }
                    return false
                }
                if n == 0 { return false }
                offset += n
            }
            return true
        }
    }

    private func readMessage(timeoutMs: Int32) -> Data? {
        if fd < 0 { return nil }
        let deadline = Date().addingTimeInterval(Double(timeoutMs) / 1000.0)
        while true {
            if let nl = readBuffer.firstIndex(of: 0x0A) {
                let line = readBuffer.subdata(in: readBuffer.startIndex..<nl)
                readBuffer.removeSubrange(readBuffer.startIndex...nl)
                return line
            }
            let remaining = Int32(max(1, deadline.timeIntervalSinceNow * 1000.0))
            var pfd = pollfd(fd: fd, events: Int16(POLLIN), revents: 0)
            let pr = Darwin.poll(&pfd, 1, remaining)
            if pr <= 0 { return nil }
            var chunk = [UInt8](repeating: 0, count: 16 * 1024)
            let n = Darwin.recv(fd, &chunk, chunk.count, 0)
            if n <= 0 {
                if n < 0 && errno == EINTR { continue }
                close()
                return nil
            }
            readBuffer.append(contentsOf: chunk[0..<n])
        }
    }

    private func spawnEngine() {
        guard let exe = locateEngine() else { return }
        let task = Process()
        task.executableURL = exe
        task.arguments = ["--home", homeDirectory.path]
        task.currentDirectoryURL = homeDirectory
        task.standardInput = FileHandle.nullDevice
        task.standardOutput = FileHandle.nullDevice
        task.standardError = FileHandle.nullDevice
        do {
            try task.run()
        } catch {
            return
        }
    }

    private func locateEngine() -> URL? {
        let fm = FileManager.default
        if let raw = ProcessInfo.processInfo.environment["IMEE_ENGINE_EXE"], !raw.isEmpty {
            let url = URL(fileURLWithPath: raw)
            if fm.isExecutableFile(atPath: url.path) { return url }
        }
        var candidates: [URL] = []
        let bundle = Bundle.main.bundleURL
        candidates.append(bundle.appendingPathComponent("Contents/Helpers/imee-engine"))
        candidates.append(Bundle.main.executableURL?.deletingLastPathComponent().appendingPathComponent("imee-engine") ?? URL(fileURLWithPath: "/nonexistent"))
        candidates.append(bundle.deletingLastPathComponent().appendingPathComponent("imee-engine"))
        for url in candidates {
            if fm.isExecutableFile(atPath: url.path) { return url }
        }
        return nil
    }
}
