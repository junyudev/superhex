import Foundation
import Security

/// An independent device session. The app group grants the keyboard access
/// to the same Keychain item. No tokens are written to preference files.
nonisolated struct GPTAccount: Codable, Equatable, Sendable {
    let access: String
    let refreshToken: String
    let accountID: String

    private static var query: [String: Any] {
        [
            kSecClass as String: kSecClassGenericPassword,
            kSecAttrAccessGroup as String: KeyboardBridge.appGroup,
            kSecAttrService as String: "app.jyu.voicebuddy.mobile",
            kSecAttrAccount as String: "chatgpt"
        ]
    }

    static func load() throws -> Self? {
        var match = query
        match[kSecReturnData as String] = true
        var value: CFTypeRef?
        let status = SecItemCopyMatching(match as CFDictionary, &value)
        if status == errSecItemNotFound { return nil }
        guard status == errSecSuccess, let data = value as? Data,
              let result = try? JSONDecoder().decode(Self.self, from: data)
        else { throw GPTFailure.keychain }
        return result
    }

    private func store() throws {
        let values: [String: Any] = [
            kSecAttrAccessible as String: kSecAttrAccessibleAfterFirstUnlockThisDeviceOnly,
            kSecValueData as String: try JSONEncoder().encode(self)
        ]
        let status = SecItemUpdate(Self.query as CFDictionary, values as CFDictionary)
        if status == errSecSuccess { return }
        let new = Self.query.merging(values) { _, value in value }
        guard status == errSecItemNotFound, SecItemAdd(new as CFDictionary, nil) == errSecSuccess
        else { throw GPTFailure.keychain }
    }

    static func disconnect() throws {
        let lock = try lockAccount()
        defer { try? lock.close() }
        let status = SecItemDelete(query as CFDictionary)
        guard status == errSecSuccess || status == errSecItemNotFound else { throw GPTFailure.keychain }
    }

    /// A rotated refresh token must never be redeemed by both processes.
    private static func lockAccount() throws -> FileHandle {
        let name = KeyboardBridge.appGroup
        guard let group = FileManager.default.containerURL(forSecurityApplicationGroupIdentifier: name)
        else { throw GPTFailure.keychain }
        let descriptor = open(group.appendingPathComponent("chatgpt.lock").path, O_CREAT | O_RDWR | O_NOFOLLOW, 0o600)
        guard descriptor >= 0 else { throw GPTFailure.keychain }
        let file = FileHandle(fileDescriptor: descriptor, closeOnDealloc: true)
        guard flock(descriptor, LOCK_EX | LOCK_NB) == 0 else { throw GPTFailure.busy }
        return file
    }

    // Public Codex client identifier, as in codex-rs/login/src/auth/manager.rs.
    private static let client = "app_EMoamEEZ73f0CkXaXp7hrann"

    struct Code: Equatable, Sendable {
        let value: String
        let deviceID: String
        let interval: Int
        let deadline: Date
        static let verification = URL(string: "https://auth.openai.com/codex/device")!
    }

    static func start() async throws -> Code {
        let (status, data) = try await post("api/accounts/deviceauth/usercode", ["client_id": client])
        if let refusal = GPTHTTP.refusal(status, data) { throw refusal }
        guard status == 200, let json = try? JSONSerialization.jsonObject(with: data) as? [String: Any],
              let value = (json["user_code"] ?? json["usercode"]) as? String, !value.isEmpty,
              let id = json["device_auth_id"] as? String, !id.isEmpty else { throw GPTFailure.signInFailed(status) }
        let interval = Int(json["interval"] as? String ?? "") ?? json["interval"] as? Int ?? 5
        return Code(value: value, deviceID: id, interval: max(2, min(interval, 60)),
                    deadline: Date().addingTimeInterval(900))
    }

    static func finish(_ code: Code) async throws {
        while Date() < code.deadline {
            try await Task.sleep(for: .seconds(code.interval))
            let (status, data) = try await post("api/accounts/deviceauth/token", [
                "device_auth_id": code.deviceID, "user_code": code.value
            ])
            if let refusal = GPTHTTP.refusal(status, data) { throw refusal }
            // Still waiting for the code to be entered.
            if status == 403 || status == 404 { continue }
            guard status == 200, let reply = try? JSONSerialization.jsonObject(with: data) as? [String: Any],
                  let grant = reply["authorization_code"] as? String, let verifier = reply["code_verifier"] as? String
            else { throw GPTFailure.signInFailed(status) }
            let account = try await exchange([
                "grant_type": "authorization_code", "code": grant, "code_verifier": verifier,
                "redirect_uri": "https://auth.openai.com/deviceauth/callback", "client_id": client
            ])
            try Task.checkCancellation()
            let lock = try lockAccount()
            defer { try? lock.close() }
            try account.store()
            return
        }
        throw GPTFailure.expired
    }

    static func refresh(_ old: Self) async throws -> Self {
        let lock = try lockAccount()
        defer { try? lock.close() }
        guard let current = try load(), current.accountID == old.accountID else { throw GPTFailure.changed }
        if current != old { return current }
        let updated = try await exchange([
            "grant_type": "refresh_token", "refresh_token": old.refreshToken, "client_id": client
        ], previous: old)
        guard updated.accountID == old.accountID else { throw GPTFailure.changed }
        try updated.store()
        return updated
    }

    private static func post(_ path: String, _ fields: [String: String]) async throws -> (Int, Data) {
        var request = URLRequest(url: URL(string: "https://auth.openai.com/" + path)!)
        request.httpMethod = "POST"
        if path == "oauth/token" {
            let allowed = CharacterSet.alphanumerics.union(CharacterSet(charactersIn: "-._~"))
            let encoded = fields.map { key, value in
                key + "=" + (value.addingPercentEncoding(withAllowedCharacters: allowed) ?? "")
            }.joined(separator: "&")
            request.setValue("application/x-www-form-urlencoded", forHTTPHeaderField: "Content-Type")
            request.httpBody = Data(encoded.utf8)
        } else {
            request.setValue("application/json", forHTTPHeaderField: "Content-Type")
            request.httpBody = try JSONEncoder().encode(fields)
        }
        return try await GPTHTTP.send(request)
    }

    private static func exchange(_ fields: [String: String], previous: Self? = nil) async throws -> Self {
        let (status, data) = try await post("oauth/token", fields)
        if let refusal = GPTHTTP.refusal(status, data) { throw refusal }
        guard status == 200, let body = try? JSONSerialization.jsonObject(with: data) as? [String: Any],
              let access = body["access_token"] as? String, !access.isEmpty,
              let refresh = body["refresh_token"] as? String ?? previous?.refreshToken, !refresh.isEmpty,
              let id = accountID(from: access) ?? accountID(from: body["id_token"] as? String) ?? previous?.accountID
        else { throw GPTFailure.signInFailed(status) }
        return GPTAccount(access: access, refreshToken: refresh, accountID: id)
    }

    /// Only read the routing claim from the provider's token. The server verifies authorization.
    static func accountID(from token: String?) -> String? {
        guard let parts = token?.split(separator: "."), parts.count == 3 else { return nil }
        var base64 = parts[1].replacingOccurrences(of: "-", with: "+").replacingOccurrences(of: "_", with: "/")
        while !base64.count.isMultiple(of: 4) { base64.append("=") }
        guard let data = Data(base64Encoded: base64),
              let claims = try? JSONSerialization.jsonObject(with: data) as? [String: Any],
              let auth = claims["https://api.openai.com/auth"] as? [String: Any],
              let id = auth["chatgpt_account_id"] as? String, !id.isEmpty else { return nil }
        return id
    }
}
