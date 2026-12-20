import Foundation
import LocalAuthentication
import Security

public struct Login: Sendable, Equatable { public var user: String; public var password: String }

/// Logins saved from OnZy, kept in the macOS keychain. Apple does not let other apps read what is in the Passwords app.
public struct PasswordStore: Sendable {
    let label: String
    public init(label: String = "OnZy 0.2") { self.label = label }

    private func query(_ host: String) -> [String: Any] {
        [kSecClass as String: kSecClassInternetPassword, kSecAttrServer as String: host, kSecAttrLabel as String: "\(label): \(host)"]
    }
    public func users(for host: String) -> [String] {
        var q = query(host); q[kSecMatchLimit as String] = kSecMatchLimitAll; q[kSecReturnAttributes as String] = true
        var out: CFTypeRef?
        guard SecItemCopyMatching(q as CFDictionary, &out) == errSecSuccess else { return [] }
        return (out as? [[String: Any]] ?? []).compactMap { $0[kSecAttrAccount as String] as? String }.sorted()
    }
    func password(for host: String, user: String) throws -> String {
        var q = query(host); q[kSecAttrAccount as String] = user; q[kSecReturnData as String] = true
        var out: CFTypeRef?
        try check(SecItemCopyMatching(q as CFDictionary, &out))
        return String(decoding: out as? Data ?? Data(), as: UTF8.self)
    }
    public func has(_ login: Login, host: String) -> Bool { users(for: host).contains(login.user) && (try? password(for: host, user: login.user)) == login.password }
    /// Touch ID or the Mac's password first, then the keychain.
    @MainActor public func unlock(host: String, user: String) async throws -> Login {
        try await LAContext().evaluatePolicy(.deviceOwnerAuthentication, localizedReason: "vyplnit přihlášení \(user) na webu \(host)")
        return Login(user: user, password: try password(for: host, user: user))
    }
    public func save(_ login: Login, host: String) throws {
        var q = query(host); q[kSecAttrAccount as String] = login.user
        let data = [kSecValueData as String: Data(login.password.utf8)]
        let status = SecItemUpdate(q as CFDictionary, data as CFDictionary)
        if status == errSecItemNotFound { try check(SecItemAdd(q.merging(data) { $1 } as CFDictionary, nil)) } else { try check(status) }
    }
    public func delete(host: String, user: String) throws {
        var q = query(host); q[kSecAttrAccount as String] = user
        try check(SecItemDelete(q as CFDictionary))
    }
    private func check(_ status: OSStatus) throws {
        if status != errSecSuccess { throw NSError(domain: NSOSStatusErrorDomain, code: Int(status), userInfo: [NSLocalizedDescriptionKey: SecCopyErrorMessageString(status, nil) as String? ?? "Klíčenka: chyba \(status)"]) }
    }
}
