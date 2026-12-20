import Foundation
import Network

/// Where a model finds OnZy's own tools. The token travels in the environment, never on a command line.
public struct ToolAccess: Sendable {
    public var url: String
    public var token: String
    public init(url: String, token: String) { self.url = url; self.token = token }
    static let variable = "ONZY_TOOL_TOKEN"
    var environment: [String: String] { [Self.variable: token, "MCP_TOOL_TIMEOUT": "900000"] }
}

public struct Tool: @unchecked Sendable {
    public var name: String, description: String
    /// JSON schema of the arguments.
    public var properties: [String: [String: Any]], required: [String]
    public init(_ name: String, _ description: String, properties: [String: [String: Any]] = [:], required: [String] = []) {
        self.name = name; self.description = description; self.properties = properties; self.required = required
    }
}

public struct ToolResult: Sendable {
    public var text: String, isError: Bool
    public init(_ text: String, isError: Bool = false) { self.text = text; self.isError = isError }
}

/// Minimal MCP server over HTTP. Listens on loopback only and answers only callers that know the token.
public final class ToolServer: @unchecked Sendable {
    public typealias Handler = @Sendable (_ tool: String, _ arguments: [String: Any]) async -> ToolResult
    private let tools: [Tool], handler: Handler
    private let token = (0..<2).map { _ in UUID().uuidString }.joined()
    private let queue = DispatchQueue(label: "onzy.tools")
    private var listener: NWListener?

    public init(tools: [Tool], handler: @escaping Handler) { self.tools = tools; self.handler = handler }

    public func start() async throws -> ToolAccess {
        let parameters = NWParameters.tcp
        parameters.requiredLocalEndpoint = .hostPort(host: .ipv4(.loopback), port: .any)
        let listener = try NWListener(using: parameters)
        self.listener = listener
        listener.newConnectionHandler = { [weak self] connection in
            guard let self else { connection.cancel(); return }
            connection.start(queue: self.queue)
            self.receive(connection, Data())
        }
        let port: UInt16 = try await withCheckedThrowingContinuation { c in
            listener.stateUpdateHandler = { state in
                switch state {
                case .ready: listener.stateUpdateHandler = nil; c.resume(returning: listener.port?.rawValue ?? 0)
                case .failed(let e): listener.stateUpdateHandler = nil; c.resume(throwing: e)
                default: break
                }
            }
            listener.start(queue: queue)
        }
        return ToolAccess(url: "http://127.0.0.1:\(port)/mcp", token: token)
    }
    public func stop() { listener?.cancel(); listener = nil }

    private func receive(_ connection: NWConnection, _ buffer: Data) {
        connection.receive(minimumIncompleteLength: 1, maximumLength: 1 << 16) { data, _, done, error in
            var buffer = buffer
            if let data { buffer.append(data) }
            if let request = Request(buffer) {
                Task {
                    let (status, body) = await self.respond(request)
                    var head = "HTTP/1.1 \(status)\r\nContent-Length: \(body.count)\r\nConnection: close\r\n"
                    if !body.isEmpty { head += "Content-Type: application/json\r\n" }
                    connection.send(content: Data((head + "\r\n").utf8) + body, completion: .contentProcessed { _ in connection.cancel() })
                }
            } else if done || error != nil || buffer.count > 4 << 20 { connection.cancel() } else { self.receive(connection, buffer) }
        }
    }

    struct Request {
        var method: String, headers: [String: String], body: Data
        /// Nil until the whole request has arrived.
        init?(_ data: Data) {
            guard let end = data.range(of: Data("\r\n\r\n".utf8)) else { return nil }
            let lines = String(decoding: data[data.startIndex..<end.lowerBound], as: UTF8.self).components(separatedBy: "\r\n")
            method = lines[0].components(separatedBy: " ")[0]
            headers = [:]
            for line in lines.dropFirst() {
                guard let colon = line.firstIndex(of: ":") else { continue }
                headers[line[..<colon].lowercased()] = line[line.index(after: colon)...].trimmingCharacters(in: .whitespaces)
            }
            let length = Int(headers["content-length"] ?? "0") ?? 0
            guard length >= 0, data.distance(from: end.upperBound, to: data.endIndex) >= length else { return nil }
            body = Data(data[end.upperBound...].prefix(length))
        }
    }

    func respond(_ request: Request) async -> (String, Data) {
        guard request.headers["authorization"] == "Bearer \(token)" else { return ("401 Unauthorized", Data()) }
        guard request.method == "POST" else { return ("405 Method Not Allowed", Data()) }
        guard let message = (try? JSONSerialization.jsonObject(with: request.body)) as? JSON, let method = message.str("method") else {
            return ("400 Bad Request", Data())
        }
        guard let id = message["id"] else { return ("202 Accepted", Data()) }
        var answer: JSON = ["jsonrpc": "2.0", "id": id]
        let params = message.obj("params") ?? [:]
        switch method {
        case "initialize":
            answer["result"] = ["protocolVersion": params.str("protocolVersion") ?? "2025-06-18", "capabilities": ["tools": JSON()],
                                "serverInfo": ["name": "onzy", "version": "1"]] as JSON
        case "ping": answer["result"] = JSON()
        case "tools/list":
            answer["result"] = ["tools": tools.map { t in
                ["name": t.name, "description": t.description,
                 "inputSchema": ["type": "object", "properties": t.properties, "required": t.required, "additionalProperties": false] as JSON] as JSON
            }]
        case "tools/call":
            let name = params.str("name") ?? ""
            let result = tools.contains { $0.name == name } ? await handler(name, params.obj("arguments") ?? [:]) : ToolResult("Neznámý nástroj.", isError: true)
            answer["result"] = ["content": [["type": "text", "text": result.text]], "isError": result.isError] as JSON
        default: answer["error"] = ["code": -32601, "message": "Method not found"] as JSON
        }
        return ("200 OK", (try? JSONSerialization.data(withJSONObject: answer)) ?? Data())
    }
}
