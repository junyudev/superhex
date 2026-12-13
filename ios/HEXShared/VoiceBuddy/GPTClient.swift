import Foundation

nonisolated enum GPTFailure: HexDescribedError, Equatable {
    /// Dictation found no usable ChatGPT session on this iPhone.
    case signedOut
    /// The ChatGPT sign-in itself failed, with the HTTP status when there was one.
    case signInFailed(Int)
    /// OpenAI refuses requests from the network's country or region.
    case region
    case clarify, unavailable, keychain, changed, invalidResponse, tooLong, full, duplicate
    case invalidPrompt, expired, busy

    var errorDescription: String? {
        switch self {
        case .signedOut:
            VoiceBuddyText.value("Sign in to ChatGPT in VoiceBuddy → Settings → Dictation → Speech.",
                                 "请在 VoiceBuddy 的「设置 › 听写 › 语音识别」中登录 ChatGPT。")
        case .signInFailed(let status) where status > 0:
            VoiceBuddyText.value("ChatGPT sign-in didn’t work (HTTP \(status)). Try again.",
                                 "ChatGPT 登录未成功（HTTP \(status)），请重试。")
        case .signInFailed:
            VoiceBuddyText.value("ChatGPT sign-in didn’t work. Try again.", "ChatGPT 登录未成功，请重试。")
        case .region:
            VoiceBuddyText.value("OpenAI isn’t available in this network’s region. Try another network.",
                                 "OpenAI 不支持当前网络所在的地区，请换个网络再试。")
        case .clarify: VoiceBuddyText.value("Describe one trigger and what to type.", "请说明一个触发条件和对应的文字处理方式。")
        case .unavailable:
            VoiceBuddyText.value("GPT couldn’t finish. Check your connection and try again.", "GPT 未能完成听写，请检查网络后重试。")
        case .keychain: VoiceBuddyText.value("Couldn’t access the VoiceBuddy keychain.", "无法访问 VoiceBuddy 钥匙串。")
        case .changed: VoiceBuddyText.value("Settings changed. Please try again.", "设置已更改，请重试。")
        case .invalidResponse: VoiceBuddyText.value("Buddy couldn’t understand that. Try again.", "Buddy 没听明白，请再试一次。")
        case .tooLong: VoiceBuddyText.value("Try a shorter recording.", "请缩短录音再试。")
        case .full: VoiceBuddyText.value("Remove a rule before adding another.", "请先移除一条规则。")
        case .duplicate: VoiceBuddyText.value("This rule is already saved.", "这条规则已经保存。")
        case .invalidPrompt: VoiceBuddyText.value("Enter a prompt up to 64 KB.", "提示词不能为空，最大 64 KB。")
        case .expired: VoiceBuddyText.value("Sign-in code expired. Try again.", "登录码已过期，请重试。")
        case .busy: VoiceBuddyText.value("Sign-in is updating. Try again shortly.", "正在更新登录状态，请稍后重试。")
        }
    }
}

/// Neither credentials nor dictation payloads follow redirects or enter an HTTP cache.
private final class GPTSessionDelegate: NSObject, URLSessionTaskDelegate {
    func urlSession(
        _ session: URLSession, task: URLSessionTask, willPerformHTTPRedirection response: HTTPURLResponse,
        newRequest request: URLRequest, completionHandler: @escaping @Sendable (URLRequest?) -> Void
    ) {
        completionHandler(nil)
    }
}

nonisolated enum GPTHTTP {
    static let session: URLSession = {
        let config = URLSessionConfiguration.ephemeral
        config.urlCache = nil
        config.httpCookieStorage = nil
        config.urlCredentialStorage = nil
        // GPT reads the whole clip and streams its text back: a long dictation may take about as
        // long again as it lasted. A stalled connection still fails after a minute.
        config.timeoutIntervalForResource = 600
        return URLSession(configuration: config, delegate: GPTSessionDelegate(), delegateQueue: nil)
    }()

    static func send(_ request: URLRequest) async throws -> (Int, Data) {
        try Task.checkCancellation()
        do {
            let (data, reply) = try await session.data(for: request)
            try Task.checkCancellation()
            guard let status = (reply as? HTTPURLResponse)?.statusCode, data.count <= 8 * 1024 * 1024
            else { throw GPTFailure.unavailable }
            return (status, data)
        } catch {
            try Task.checkCancellation()
            throw GPTFailure.unavailable
        }
    }

    /// OpenAI turns away some countries and regions with a 403 before it looks at any
    /// credentials; nothing on this iPhone can fix that, so it must not read as signed out.
    static func refusal(_ status: Int, _ data: Data) -> GPTFailure? {
        guard status == 403, String(decoding: data.prefix(4096), as: UTF8.self).contains("unsupported_country")
        else { return nil }
        return .region
    }
}

nonisolated struct GPTClient: Sendable {
    typealias Transcribe = @Sendable (GPTDictation, URL) async throws -> GPTDictation.Answer

    static func transcribe(_ snapshot: GPTDictation, _ file: URL) async throws -> GPTDictation.Answer {
        let audio = try CloudAudio.oggOpus(try CloudAudio.samples(file))
        let account = try GPTAccount.load()
        guard let account else { throw GPTFailure.signedOut }
        var reply = try await exchange(snapshot, audio: audio, account: account)
        if reply.0 == 401 {
            let renewed: GPTAccount
            do {
                renewed = try await GPTAccount.refresh(account)
            } catch GPTFailure.signInFailed {
                throw GPTFailure.signedOut
            }
            reply = try await exchange(snapshot, audio: audio, account: renewed)
        }
        let text = try transcript(reply)
        if let usage = usage(reply, fast: snapshot.tier == .fast) { GPTUsageLedger().record(usage) }
        return try snapshot.decode(text)
    }

    private static func exchange(_ input: GPTDictation, audio: Data, account: GPTAccount) async throws -> (Int, Data) {
        let current = BuddySettings()
        guard input.isFallback ? current.usesCloud : current.usesGPT,
              input.buddy == nil || (current.usesBuddy && input.rules == current.rules),
              try GPTAccount.load() == account else { throw GPTFailure.changed }
        return try await GPTHTTP.send(request(input, audio: audio, account: account))
    }

    static func request(_ input: GPTDictation, audio: Data, account: GPTAccount) throws -> URLRequest {
        // Ogg Opus at 24 kbps: about 20 minutes of speech.
        guard audio.count <= 4 * 1024 * 1024 else { throw GPTFailure.tooLong }
        guard audio.starts(with: "OggS".utf8) else { throw GPTFailure.invalidResponse }
        var body: [String: Any] = [
            "model": "gpt-6.3-astra",
            "instructions": input.instructions,
            "input": [[
                "type": "message", "role": "user",
                "content": [[
                    "type": "input_audio", "audio_url": "data:audio/ogg;base64," + audio.base64EncodedString()
                ]]
            ]],
            "reasoning": ["effort": "low"], "service_tier": input.tier.requestValue, "stream": true, "store": false
        ]
        if input.buddy != nil { body["text"] = ["format": GPTDictation.format] }
        var request = URLRequest(url: URL(string: "https://chatgpt.com/backend-api/codex/responses")!)
        request.httpMethod = "POST"
        request.setValue("Bearer " + account.access, forHTTPHeaderField: "Authorization")
        request.setValue(account.accountID, forHTTPHeaderField: "chatgpt-account-id")
        request.setValue("responses=experimental", forHTTPHeaderField: "OpenAI-Beta")
        request.setValue("voicebuddy", forHTTPHeaderField: "originator")
        request.setValue("application/json", forHTTPHeaderField: "Content-Type")
        request.setValue("text/event-stream", forHTTPHeaderField: "Accept")
        request.httpBody = try JSONSerialization.data(withJSONObject: body)
        return request
    }

    /// What a completed response cost.
    static func usage(_ reply: (Int, Data), fast: Bool) -> GPTUsage? {
        guard reply.0 == 200, let events = String(data: reply.1, encoding: .utf8) else { return nil }
        for line in events.split(whereSeparator: \.isNewline).reversed() where line.hasPrefix("data:") {
            guard let event = try? JSONSerialization.jsonObject(with: Data(line.dropFirst(5).utf8)) as? [String: Any],
                  event["type"] as? String == "response.completed" else { continue }
            return GPTUsage((event["response"] as? [String: Any])?["usage"] as? [String: Any], fast: fast)
        }
        return nil
    }

    /// Never insert a partial stream, an API error or the rule-management envelope.
    static func transcript(_ reply: (Int, Data)) throws -> String {
        if let refusal = GPTHTTP.refusal(reply.0, reply.1) { throw refusal }
        if reply.0 == 401 || reply.0 == 403 { throw GPTFailure.signedOut }
        guard reply.0 == 200, let events = String(data: reply.1, encoding: .utf8) else {
            throw GPTFailure.unavailable
        }
        var result = ""
        for line in events.split(whereSeparator: \.isNewline) where line.hasPrefix("data:") {
            let data = Data(line.dropFirst(5).utf8)
            guard let event = try? JSONSerialization.jsonObject(with: data) as? [String: Any],
                  let type = event["type"] as? String else { throw GPTFailure.invalidResponse }
            switch type {
            case "response.output_text.delta": result += event["delta"] as? String ?? ""
            case "response.output_text.done":
                guard let text = event["text"] as? String else { throw GPTFailure.invalidResponse }
                result = text
            case "response.completed": return result
            case "response.failed", "response.incomplete", "error": throw GPTFailure.unavailable
            default: break
            }
        }
        throw GPTFailure.invalidResponse
    }
}
