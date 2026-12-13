import Foundation
import NaturalLanguage
import VoiceBuddyFFI

/// A VoiceBuddy Cloud recording, decided when it starts so switching away never uploads a
/// recording in progress. The service only hears; the text then goes through the same steps as
/// a local transcript (style, vocabulary, corrections, translation).
nonisolated struct CloudDictation: Sendable {
    typealias Transcribe = @Sendable (CloudDictation, URL) async throws -> Heard

    let options: CloudOptions
    /// GPT's stand-in when the service can't finish, if this iPhone is signed in to ChatGPT.
    private(set) var fallback: GPTDictation?
    var style: DictationStyle {
        didSet { fallback?.style = style }
    }

    struct Heard: Equatable, Sendable {
        let text: String
        /// The language the text is in, when recognisable.
        let language: Locale?
        let engine: String
    }

    init?(_ settings: BuddySettings, preferences: DictationPipeline.Preferences) {
        guard settings.usesCloud else { return nil }
        options = CloudOptions(settings.defaults)
        style = preferences.style
        fallback = options.fallsBackToGPT && (try? GPTAccount.load()) != nil
            ? GPTDictation(fallbackFor: settings, preferences: preferences)
            : nil
    }

    /// Verbatim asks the service for its words as heard, without polishing.
    var serviceOptions: VBOptions {
        VBOptions(
            polish: options.polish && style != .verbatim, traditional: options.traditional,
            paragraph: options.paragraph, reduce_redundancy: options.reduceRepetition
        )
    }

    /// A transient failure goes to GPT when it stands in, else to the service once more.
    static func transcribe(_ dictation: CloudDictation, _ file: URL) async throws -> Heard {
        guard BuddySettings().usesCloud else { throw GPTFailure.changed }
        guard let account = try CloudAccount.load() else { throw CloudFailure.notSetUp }
        let samples = try CloudAudio.samples(file)
        let attempt = { try await CloudClient.transcribe(samples, account: account, options: dictation.serviceOptions) }
        do {
            return heard(try await attempt(), engine: "VoiceBuddy Cloud")
        } catch let failure as CloudFailure where failure.retryable {
            try Task.checkCancellation()
            guard let gpt = dictation.fallback else { return heard(try await attempt(), engine: "VoiceBuddy Cloud") }
            guard case .dictate(let text) = try await GPTClient.transcribe(gpt, file) else {
                throw GPTFailure.invalidResponse
            }
            return heard(text, engine: "GPT (VoiceBuddy Cloud fallback)")
        }
    }

    private static func heard(_ text: String, engine: String) -> Heard {
        let language = NLLanguageRecognizer.dominantLanguage(for: text).map { Locale(identifier: $0.rawValue) }
        return Heard(text: text, language: language, engine: engine)
    }
}
