import AVFoundation
import Foundation
import Security
import VoiceBuddyFFI

/// This iPhone's VoiceBuddy Cloud identity: the configuration a registration or an imported
/// file produced. The app and keyboard share one device-only Keychain item through the App Group.
nonisolated struct CloudAccount: Equatable, Sendable {
    let configuration: Data

    /// Where dictation audio goes, to show the person.
    var host: String {
        let object = try? JSONSerialization.jsonObject(with: configuration) as? [String: Any]
        return object?["host"] as? String ?? ""
    }

    private static var query: [String: Any] {
        [
            kSecClass as String: kSecClassGenericPassword,
            kSecAttrAccessGroup as String: KeyboardBridge.appGroup,
            kSecAttrService as String: "app.jyu.voicebuddy.mobile",
            kSecAttrAccount as String: "voicebuddy-cloud"
        ]
    }

    static func load() throws -> Self? {
        var match = query
        match[kSecReturnData as String] = true
        var value: CFTypeRef?
        let status = SecItemCopyMatching(match as CFDictionary, &value)
        if status == errSecItemNotFound { return nil }
        guard status == errSecSuccess, let data = value as? Data else { throw GPTFailure.keychain }
        return Self(configuration: data)
    }

    func save() throws {
        let values: [String: Any] = [
            kSecAttrAccessible as String: kSecAttrAccessibleAfterFirstUnlockThisDeviceOnly,
            kSecValueData as String: configuration
        ]
        let status = SecItemUpdate(Self.query as CFDictionary, values as CFDictionary)
        if status == errSecSuccess { return }
        let new = Self.query.merging(values) { _, value in value }
        guard status == errSecItemNotFound, SecItemAdd(new as CFDictionary, nil) == errSecSuccess
        else { throw GPTFailure.keychain }
    }

    static func remove() throws {
        let status = SecItemDelete(query as CFDictionary)
        guard status == errSecSuccess || status == errSecItemNotFound else { throw GPTFailure.keychain }
    }
}

/// The service's voice options and whether GPT stands in, in the shared App Group.
nonisolated struct CloudOptions: Equatable, Sendable {
    static let polishKey = "cloud.polish"
    static let traditionalKey = "cloud.traditional"
    static let paragraphKey = "cloud.paragraph"
    static let repetitionKey = "cloud.reduceRepetition"
    static let fallbackKey = "cloud.gptFallback"

    var polish = true
    var traditional = false
    var paragraph = false
    var reduceRepetition = false
    /// When the service can't finish, GPT transcribes the same recording if signed in.
    var fallsBackToGPT = true

    init() {}

    init(_ defaults: UserDefaults?) {
        func read(_ key: String, _ fallback: Bool) -> Bool { defaults?.object(forKey: key) as? Bool ?? fallback }
        polish = read(Self.polishKey, true)
        traditional = read(Self.traditionalKey, false)
        paragraph = read(Self.paragraphKey, false)
        reduceRepetition = read(Self.repetitionKey, false)
        fallsBackToGPT = read(Self.fallbackKey, true)
    }

    /// An imported file's options replace the speech options; the GPT choice stays.
    func saveSpeechOptions(to defaults: UserDefaults?) {
        defaults?.set(polish, forKey: Self.polishKey)
        defaults?.set(traditional, forKey: Self.traditionalKey)
        defaults?.set(paragraph, forKey: Self.paragraphKey)
        defaults?.set(reduceRepetition, forKey: Self.repetitionKey)
    }
}

nonisolated enum CloudFailure: HexDescribedError, Equatable {
    case notSetUp, connection, timedOut, rejected, service, invalidFile

    /// Whether the same recording may succeed if sent again.
    var retryable: Bool { self == .connection || self == .timedOut || self == .service }

    var errorDescription: String? {
        switch self {
        case .notSetUp:
            VoiceBuddyText.value("Set up VoiceBuddy Cloud in VoiceBuddy → Settings → Dictation.",
                                 "请在 VoiceBuddy 的设置 › 听写中设置 VoiceBuddy Cloud。")
        case .connection:
            VoiceBuddyText.value("Couldn’t reach VoiceBuddy Cloud. Check your connection and try again.",
                                 "无法连接 VoiceBuddy Cloud，请检查网络后重试。")
        case .timedOut:
            VoiceBuddyText.value("VoiceBuddy Cloud didn’t answer in time. Try again.", "VoiceBuddy Cloud 响应超时，请重试。")
        case .rejected:
            VoiceBuddyText.value("VoiceBuddy Cloud refused this setup. Set it up again in Settings.",
                                 "VoiceBuddy Cloud 拒绝了当前配置，请在设置中重新设置。")
        case .service:
            VoiceBuddyText.value("VoiceBuddy Cloud couldn’t transcribe this. Try again.", "VoiceBuddy Cloud 未能完成识别，请重试。")
        case .invalidFile:
            VoiceBuddyText.value("This file isn’t a usable VoiceBuddy Cloud configuration.", "这个文件不是可用的 VoiceBuddy Cloud 配置。")
        }
    }
}

/// The Rust client (`crates/voice-buddy-ffi`), one blocking call per request on a background
/// thread. Task cancellation cancels the request.
nonisolated enum CloudClient {
    /// Creates and proves a new identity with the service. Reads no hardware identifier.
    static func register() async throws -> CloudAccount {
        let text = try await run { cancel in vb_register(cancel) }
        return CloudAccount(configuration: Data(text.utf8))
    }

    /// Validates a configuration file and returns the identity to store and the options it carried.
    static func parse(_ file: Data) throws -> (CloudAccount, CloudOptions) {
        var raw = VBOptions(polish: true, traditional: false, paragraph: false, reduce_redundancy: false)
        let result = file.withUnsafeBytes { vb_parse($0.bindMemory(to: UInt8.self).baseAddress, $0.count, &raw) }
        let (status, text) = take(result)
        guard status == VBStatusOk else { throw CloudFailure.invalidFile }
        var options = CloudOptions()
        options.polish = raw.polish
        options.traditional = raw.traditional
        options.paragraph = raw.paragraph
        options.reduceRepetition = raw.reduce_redundancy
        return (CloudAccount(configuration: Data(text.utf8)), options)
    }

    /// Connects and completes the key exchange without sending audio.
    static func check(_ account: CloudAccount) async throws {
        let configuration = account.configuration
        _ = try await run { _ in
            configuration.withUnsafeBytes { vb_check($0.bindMemory(to: UInt8.self).baseAddress, $0.count) }
        }
    }

    /// Sends a whole clip of 16 kHz mono samples and returns the final text.
    static func transcribe(_ samples: [Float], account: CloudAccount, options: VBOptions) async throws -> String {
        let configuration = account.configuration
        return try await run { cancel in
            configuration.withUnsafeBytes { config in
                samples.withUnsafeBufferPointer { audio in
                    vb_transcribe(
                        config.bindMemory(to: UInt8.self).baseAddress, config.count, options,
                        audio.baseAddress, audio.count, cancel, nil, nil
                    )
                }
            }
        }
    }

    /// Owns the native handle until both the call and any cancellation have let go of it.
    private final class Canceller: @unchecked Sendable {
        let handle = vb_canceller_new()
        func cancel() { vb_canceller_cancel(handle) }
        deinit { vb_canceller_free(handle) }
    }

    private static func run(_ call: @escaping @Sendable (OpaquePointer?) -> VBResult) async throws -> String {
        let canceller = Canceller()
        let (status, text) = try await withTaskCancellationHandler {
            try await withCheckedThrowingContinuation { continuation in
                DispatchQueue.global(qos: .userInitiated).async {
                    continuation.resume(returning: take(call(canceller.handle)))
                }
            }
        } onCancel: {
            canceller.cancel()
        }
        try Task.checkCancellation()
        switch status {
        case VBStatusOk: return text
        case VBStatusConnection: throw CloudFailure.connection
        case VBStatusTimedOut: throw CloudFailure.timedOut
        case VBStatusRejected: throw CloudFailure.rejected
        case VBStatusInvalid: throw CloudFailure.invalidFile
        default: throw CloudFailure.service
        }
    }

    private static func take(_ result: VBResult) -> (VBStatus, String) {
        defer { vb_string_free(result.text) }
        return (result.status, result.text.map { String(cString: $0) } ?? "")
    }
}

/// A recording as the services take it: 16 kHz mono floats for VoiceBuddy Cloud, and those as
/// Ogg Opus (24 kbps, about a twelfth of the WAV) for GPT, which the Mac sends too.
nonisolated enum CloudAudio {
    static func oggOpus(_ samples: [Float]) throws -> Data {
        let bytes = samples.withUnsafeBufferPointer { vb_ogg_opus($0.baseAddress, $0.count) }
        defer { vb_bytes_free(bytes) }
        guard let data = bytes.data, bytes.length > 0 else { throw GPTFailure.invalidResponse }
        return Data(bytes: data, count: bytes.length)
    }

    static func samples(_ url: URL) throws -> [Float] {
        let file = try AVAudioFile(forReading: url)
        let source = file.processingFormat
        guard let target = AVAudioFormat(commonFormat: .pcmFormatFloat32, sampleRate: 16_000, channels: 1, interleaved: false),
              let input = AVAudioPCMBuffer(pcmFormat: source, frameCapacity: AVAudioFrameCount(file.length))
        else { throw CloudFailure.service }
        try file.read(into: input)
        if source.sampleRate == target.sampleRate, source.channelCount == 1, let data = input.floatChannelData {
            return Array(UnsafeBufferPointer(start: data[0], count: Int(input.frameLength)))
        }
        guard let converter = AVAudioConverter(from: source, to: target),
              let output = AVAudioPCMBuffer(
                  pcmFormat: target,
                  frameCapacity: AVAudioFrameCount(Double(input.frameLength) * target.sampleRate / source.sampleRate) + 1024
              )
        else { throw CloudFailure.service }
        var consumed = false
        var failure: NSError?
        converter.convert(to: output, error: &failure) { _, status in
            if consumed {
                status.pointee = .endOfStream
                return nil
            }
            consumed = true
            status.pointee = .haveData
            return input
        }
        guard failure == nil, let data = output.floatChannelData else { throw CloudFailure.service }
        return Array(UnsafeBufferPointer(start: data[0], count: Int(output.frameLength)))
    }
}
