import Foundation
import Testing
@testable import OnZyCore

@Test func phonePairsOnceAndCanBeRemoved() throws {
    var access = PhoneAccess()
    func pair(_ code: String, _ date: Date) -> String? { access.pair(code, name: "iPhone", now: date) }
    let now = Date()
    #expect(pair("", now) == nil)
    access.newCode(now: now)
    let code = access.code!.text
    #expect(pair("wrong", now) == nil)
    #expect(pair(code, now.addingTimeInterval(301)) == nil)
    let key = try #require(pair(code, now))
    #expect(pair(code, now) == nil)
    #expect(access.device(key)?.name == "iPhone" && access.device("other") == nil && access.device(nil) == nil)

    let file = FileManager.default.temporaryDirectory.appendingPathComponent(UUID().uuidString)
    defer { try? FileManager.default.removeItem(at: file) }
    access.newCode()
    try access.save(file)
    let saved = try String(contentsOf: file, encoding: .utf8)
    #expect(!saved.contains(key) && !saved.contains(access.code!.text))
    var loaded = PhoneAccess.load(file)
    #expect(loaded.code == nil && !loaded.enabled)
    loaded.remove(try #require(loaded.device(key)).id)
    #expect(loaded.device(key) == nil)
}

@Test func phoneServerAnswersAndReadsRequests() async throws {
    let server = PhoneServer { request in
        .init(type: "text/plain", body: Data("\(request.method) \(request.path) \(request.query["thread"] ?? "-") \(String(decoding: request.body, as: UTF8.self))".utf8))
    }
    let port = try await server.start(host: "127.0.0.1", port: 0)
    defer { server.stop() }
    var request = URLRequest(url: URL(string: "http://127.0.0.1:\(port)/send?thread=abc")!)
    request.httpMethod = "POST"; request.httpBody = Data("čau".utf8)
    let (data, response) = try await URLSession.shared.data(for: request)
    #expect(String(decoding: data, as: UTF8.self) == "POST /send abc čau")
    #expect((response as? HTTPURLResponse)?.value(forHTTPHeaderField: "Content-Security-Policy")?.contains("default-src 'none'") == true)
}

@Test func onlyHomeAddressesAreUsed() {
    for address in ["10.0.0.2", "192.168.0.247", "172.20.10.3"] { #expect(PhoneServer.isPrivate(address)) }
    for address in ["8.8.8.8", "172.32.0.1", "169.254.1.1", "100.64.0.1", "x"] { #expect(!PhoneServer.isPrivate(address)) }
}
