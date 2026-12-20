import CryptoKit
import Darwin
import Foundation
import Network
import Security

/// Phones allowed to control OnZy. Only a hash of each phone's key is kept on the Mac.
public struct PhoneAccess: Codable, Sendable, Equatable {
    public struct Device: Codable, Sendable, Equatable, Identifiable {
        public var id = UUID()
        public var name: String
        public var key: String
        public var paired: Date
    }
    public struct Code: Sendable, Equatable { public let text: String, expires: Date }
    public var enabled = false
    public private(set) var devices: [Device] = []
    /// Shown as a QR code; never saved.
    public private(set) var code: Code?
    private enum CodingKeys: CodingKey { case enabled, devices }
    public init() {}

    public static func load(_ file: URL) -> Self { (try? JSONDecoder().decode(Self.self, from: Data(contentsOf: file))) ?? .init() }
    public func save(_ file: URL) throws {
        try JSONEncoder().encode(self).write(to: file, options: .atomic)
        try FileManager.default.setAttributes([.posixPermissions: 0o600], ofItemAtPath: file.path)
    }

    private static func secret() -> String {
        SymmetricKey(size: .bits256).withUnsafeBytes { Data($0) }.map { String(format: "%02x", $0) }.joined()
    }
    private static func hash(_ text: String) -> String { SHA256.hash(data: Data(text.utf8)).map { String(format: "%02x", $0) }.joined() }

    public mutating func newCode(now: Date = Date()) { code = Code(text: Self.secret(), expires: now.addingTimeInterval(300)) }
    public mutating func dropCode() { code = nil }
    /// The code works once. Returns the key the phone keeps.
    public mutating func pair(_ text: String, name: String, now: Date = Date()) -> String? {
        guard let code, code.expires > now, Self.hash(code.text) == Self.hash(text) else { return nil }
        self.code = nil
        let key = Self.secret()
        devices.append(Device(name: name, key: Self.hash(key), paired: now))
        return key
    }
    public func device(_ key: String?) -> Device? { key.flatMap { key in let hash = Self.hash(key); return devices.first { $0.key == hash } } }
    public mutating func remove(_ id: UUID) { devices.removeAll { $0.id == id } }
}

/// Small web server for the phone page. Listens on one local address only.
public final class PhoneServer: @unchecked Sendable {
    public struct Reply: Sendable {
        public var status: String, type: String, body: Data, cookie: String?
        public init(_ status: String = "200 OK", type: String = "application/json", body: Data = Data(), cookie: String? = nil) {
            self.status = status; self.type = type; self.body = body; self.cookie = cookie
        }
    }
    public struct Request: Sendable {
        public var method: String, path: String, query: [String: String], headers: [String: String], body: Data
        public init(method: String, path: String, query: [String: String] = [:], headers: [String: String] = [:], body: Data = Data()) {
            self.method = method; self.path = path; self.query = query; self.headers = headers; self.body = body
        }
        public func cookie(_ name: String) -> String? {
            headers["cookie"]?.components(separatedBy: ";").map { $0.trimmingCharacters(in: .whitespaces) }
                .first { $0.hasPrefix(name + "=") }.map { String($0.dropFirst(name.count + 1)) }
        }
        public var json: [String: Any] { (try? JSONSerialization.jsonObject(with: body)) as? [String: Any] ?? [:] }
    }
    private let handler: @Sendable (Request) async -> Reply
    private let queue = DispatchQueue(label: "onzy.phone")
    private var listener: NWListener?
    private var open = 0
    public init(_ handler: @escaping @Sendable (Request) async -> Reply) { self.handler = handler }

    /// Returns the port really used.
    @discardableResult public func start(host: String, port: UInt16) async throws -> UInt16 {
        let parameters = NWParameters.tcp
        parameters.allowLocalEndpointReuse = true
        parameters.requiredLocalEndpoint = .hostPort(host: .init(host), port: .init(rawValue: port) ?? .any)
        let listener = try NWListener(using: parameters)
        self.listener = listener
        listener.newConnectionHandler = { [weak self] connection in
            guard let self, self.open < 32 else { connection.cancel(); return }
            self.open += 1
            connection.stateUpdateHandler = { [weak self] state in
                switch state {
                case .cancelled: connection.stateUpdateHandler = nil; self?.open -= 1
                case .failed: connection.cancel()
                default: break
                }
            }
            connection.start(queue: self.queue)
            self.queue.asyncAfter(deadline: .now() + 20) { connection.cancel() }
            self.receive(connection, Data())
        }
        return try await withCheckedThrowingContinuation { c in
            listener.stateUpdateHandler = { state in
                switch state {
                case .ready: listener.stateUpdateHandler = nil; c.resume(returning: listener.port?.rawValue ?? 0)
                case .failed(let e), .waiting(let e): listener.stateUpdateHandler = nil; listener.cancel(); c.resume(throwing: e)
                case .cancelled: listener.stateUpdateHandler = nil; c.resume(throwing: CancellationError())
                default: break
                }
            }
            listener.start(queue: queue)
        }
    }
    public func stop() { listener?.cancel(); listener = nil }

    private func receive(_ connection: NWConnection, _ buffer: Data) {
        connection.receive(minimumIncompleteLength: 1, maximumLength: 1 << 16) { data, _, done, error in
            var buffer = buffer
            if let data { buffer.append(data) }
            if buffer.count > 128 << 10 { connection.cancel(); return }
            if let request = Self.parse(buffer) {
                Task {
                    let reply = await self.handler(request)
                    var head = "HTTP/1.1 \(reply.status)\r\nContent-Length: \(reply.body.count)\r\nContent-Type: \(reply.type)\r\nConnection: close\r\nCache-Control: no-store\r\n"
                    head += "X-Content-Type-Options: nosniff\r\nReferrer-Policy: no-referrer\r\nX-Frame-Options: DENY\r\n"
                    head += "Content-Security-Policy: default-src 'none'; script-src 'unsafe-inline'; style-src 'unsafe-inline'; img-src 'self'; connect-src 'self'; base-uri 'none'; form-action 'none'; frame-ancestors 'none'\r\n"
                    if let cookie = reply.cookie { head += "Set-Cookie: \(cookie)\r\n" }
                    connection.send(content: Data((head + "\r\n").utf8) + reply.body, completion: .contentProcessed { _ in connection.cancel() })
                }
            } else if done || error != nil { connection.cancel() } else { self.receive(connection, buffer) }
        }
    }
    /// Nil until the whole request has arrived.
    static func parse(_ data: Data) -> Request? {
        guard let raw = ToolServer.Request(data), let line = String(decoding: data.prefix(4096), as: UTF8.self).components(separatedBy: "\r\n").first else { return nil }
        let words = line.components(separatedBy: " ")
        let parts = URLComponents(string: words.count > 1 ? words[1] : "/")
        var query: [String: String] = [:]
        for item in parts?.queryItems ?? [] { query[item.name] = item.value }
        return Request(method: raw.method, path: parts?.path ?? "/", query: query, headers: raw.headers, body: raw.body)
    }

    /// The Mac's address on the home network, Wi-Fi first.
    public static func localAddress() -> String? {
        var list: UnsafeMutablePointer<ifaddrs>?
        guard getifaddrs(&list) == 0 else { return nil }
        defer { freeifaddrs(list) }
        var found: [(name: String, address: String)] = []
        for entry in sequence(first: list, next: { $0?.pointee.ifa_next }) {
            guard let item = entry?.pointee, let address = item.ifa_addr, address.pointee.sa_family == UInt8(AF_INET),
                  item.ifa_flags & UInt32(IFF_UP | IFF_RUNNING) == UInt32(IFF_UP | IFF_RUNNING) else { continue }
            let name = String(cString: item.ifa_name)
            guard name.hasPrefix("en") else { continue }
            var text = [CChar](repeating: 0, count: Int(NI_MAXHOST))
            guard getnameinfo(address, socklen_t(address.pointee.sa_len), &text, socklen_t(text.count), nil, 0, NI_NUMERICHOST) == 0 else { continue }
            let value = String(cString: text)
            if isPrivate(value) { found.append((name, value)) }
        }
        return found.sorted { $0.name.localizedStandardCompare($1.name) == .orderedAscending }.first?.address
    }
    static func isPrivate(_ address: String) -> Bool {
        let n = address.split(separator: ".").compactMap { Int($0) }
        return n.count == 4 && (n[0] == 10 || n[0] == 192 && n[1] == 168 || n[0] == 172 && (16...31).contains(n[1]))
    }
}
