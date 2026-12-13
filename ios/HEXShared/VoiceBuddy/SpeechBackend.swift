import Foundation

/// Where dictation audio is transcribed, shared by the app and keyboard through the App Group.
/// Cloud and GPT are chosen only once they are set up; dictation stays on this iPhone until then.
nonisolated enum SpeechBackend: String, CaseIterable, Identifiable, Sendable {
    case cloud, gpt, local

    static let key = "dictation.backend"
    var id: String { rawValue }

    var title: String {
        switch self {
        case .cloud: "VoiceBuddy Cloud"
        case .gpt: "GPT"
        case .local: VoiceBuddyText.value("On this iPhone", "本机")
        }
    }

    var isRemote: Bool { self != .local }
}

extension BuddySettings {
    var backend: SpeechBackend {
        if let raw = defaults?.string(forKey: SpeechBackend.key), let backend = SpeechBackend(rawValue: raw) {
            return backend
        }
        // Before Speech had three choices, GPT was the switch Labs › GPT dictation.
        return defaults?.bool(forKey: Self.gptKey) == true ? .gpt : .local
    }

    var usesGPT: Bool { backend == .gpt }
    var usesCloud: Bool { backend == .cloud }
    var usesRemote: Bool { backend.isRemote }

    /// The Mac's `gpt.live_words`: while a GPT dictation records, VoiceBuddy Cloud (when set up)
    /// shows the words heard so far. On until turned off.
    static let cloudLiveWordsKey = "gpt.liveWords"
    var showsCloudLiveWords: Bool { defaults?.object(forKey: Self.cloudLiveWordsKey) as? Bool ?? true }

    func choose(_ backend: SpeechBackend) {
        defaults?.set(backend.rawValue, forKey: SpeechBackend.key)
        defaults?.removeObject(forKey: Self.gptKey)
    }
}
