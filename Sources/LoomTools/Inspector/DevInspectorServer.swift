#if DEBUG
import Foundation

public final class DevInspectorServer {
    public typealias Handler = (DevInspectorRequest, @escaping (Data) -> Void) -> Void

    public let socketPath: String
    public let infoURL: URL
    public let token: String
    public var inputAllowed: () -> Bool = { false }

    private let handler: Handler
    private let queue = DispatchQueue(label: "loom.dev-inspector", attributes: .concurrent)
    private var listener: Int32 = -1
    private var source: DispatchSourceRead?

    public init(socketPath: String, infoURL: URL, token: String = DevInspectorToken.generate(), handler: @escaping Handler) {
        self.socketPath = socketPath
        self.infoURL = infoURL
        self.token = token
        self.handler = handler
    }

    public func start() throws {
        guard listener < 0 else { return }
        let bytes = socketPath.utf8
        guard !bytes.isEmpty, bytes.count < MemoryLayout.size(ofValue: sockaddr_un().sun_path), !bytes.contains(0) else {
            throw DevInspectorError("path_too_long", socketPath)
        }
        let directory = (socketPath as NSString).deletingLastPathComponent
        try FileManager.default.createDirectory(atPath: directory, withIntermediateDirectories: true, attributes: [.posixPermissions: 0o700])
        chmod(directory, 0o700)
        unlink(socketPath)
        let fd = socket(AF_UNIX, SOCK_STREAM, 0)
        guard fd >= 0 else { throw posixError("socket") }
        guard let socket = CFSocketCreateWithNative(nil, fd, 0, nil, nil) else {
            close(fd)
            throw posixError("socket")
        }
        CFSocketSetSocketFlags(socket, CFSocketGetSocketFlags(socket) & ~CFOptionFlags(kCFSocketCloseOnInvalidate))
        var address = Data([UInt8(2 + bytes.count), UInt8(AF_UNIX)])
        address.append(contentsOf: bytes)
        address.count = MemoryLayout<sockaddr_un>.size
        let previous = umask(0o177)
        let bound = CFSocketSetAddress(socket, address as CFData)
        umask(previous)
        CFSocketInvalidate(socket)
        guard bound == .success, listen(fd, 8) == 0 else {
            close(fd)
            throw posixError("bind")
        }
        chmod(socketPath, 0o600)
        _ = fcntl(fd, F_SETFL, fcntl(fd, F_GETFL) | O_NONBLOCK)
        listener = fd
        let source = DispatchSource.makeReadSource(fileDescriptor: fd, queue: queue)
        source.setEventHandler { [weak self] in self?.accept() }
        source.setCancelHandler { close(fd) }
        self.source = source
        source.resume()
        try writeInfo()
    }

    public func stop() {
        guard listener >= 0 else { return }
        source?.cancel()
        source = nil
        listener = -1
        unlink(socketPath)
        try? FileManager.default.removeItem(at: infoURL)
    }

    deinit {
        stop()
    }

    private func writeInfo() throws {
        let directory = infoURL.deletingLastPathComponent()
        try FileManager.default.createDirectory(at: directory, withIntermediateDirectories: true, attributes: [.posixPermissions: 0o700])
        let body: [String: Any] = ["socket": socketPath, "token": token, "pid": Int(getpid()), "version": 1]
        let data = try JSONSerialization.data(withJSONObject: body, options: [.sortedKeys])
        let temporary = directory.appendingPathComponent(".inspector-\(getpid()).json")
        unlink(temporary.path)
        let fd = open(temporary.path, O_WRONLY | O_CREAT | O_EXCL, 0o600)
        guard fd >= 0 else { throw posixError("open") }
        let written = Self.writeAll(data, to: fd)
        close(fd)
        guard written, rename(temporary.path, infoURL.path) == 0 else {
            unlink(temporary.path)
            throw posixError("write")
        }
    }

    private func accept() {
        while true {
            let client = Darwin.accept(listener, nil, nil)
            guard client >= 0 else { return }
            var peer = uid_t(0), group = gid_t(0)
            guard getpeereid(client, &peer, &group) == 0, peer == getuid() else {
                close(client)
                continue
            }
            queue.async { [weak self] in self?.serve(client) }
        }
    }

    private func serve(_ client: Int32) {
        _ = fcntl(client, F_SETFL, fcntl(client, F_GETFL) & ~O_NONBLOCK)
        var timeout = timeval(tv_sec: 10, tv_usec: 0)
        setsockopt(client, SOL_SOCKET, SO_RCVTIMEO, &timeout, socklen_t(MemoryLayout<timeval>.size))
        var noSigPipe: Int32 = 1
        setsockopt(client, SOL_SOCKET, SO_NOSIGPIPE, &noSigPipe, socklen_t(MemoryLayout<Int32>.size))
        var data = Data()
        var buffer = [UInt8](repeating: 0, count: 16 * 1024)
        while data.count <= DevInspectorRequest.maxSize {
            let count = read(client, &buffer, buffer.count)
            if count <= 0 { break }
            data.append(buffer, count: count)
            if buffer[count - 1] == 0x0A { break }
        }
        let token = self.token
        let inputAllowed = self.inputAllowed
        let handler = self.handler
        DispatchQueue.main.async {
            switch DevInspectorRequest.parse(data, token: token, inputAllowed: inputAllowed()) {
            case let .failure(error):
                Self.reply(client, DevInspectorResponse.failure(error))
            case let .success(request):
                handler(request) { response in Self.reply(client, response) }
            }
        }
    }

    private static func reply(_ client: Int32, _ data: Data) {
        DispatchQueue.global(qos: .userInitiated).async {
            _ = writeAll(data, to: client)
            close(client)
        }
    }

    private static func writeAll(_ data: Data, to fd: Int32) -> Bool {
        var remaining = data
        while !remaining.isEmpty {
            let chunk = Array(remaining.prefix(64 * 1024))
            let sent = write(fd, chunk, chunk.count)
            if sent < 0 && errno == EINTR { continue }
            guard sent > 0 else { return false }
            remaining = remaining.dropFirst(sent)
        }
        return true
    }

    private func posixError(_ call: String) -> DevInspectorError {
        DevInspectorError("posix", "\(call): \(String(cString: strerror(errno)))")
    }
}
#endif
