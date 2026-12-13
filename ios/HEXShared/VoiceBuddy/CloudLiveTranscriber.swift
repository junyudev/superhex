import Foundation
import VoiceBuddyFFI

/// VoiceBuddy Cloud's words for a recording GPT will write: fed the capture's PCM16 as it
/// arrives and asked for the words heard so far. It only shows them; GPT writes the text, and
/// a failure just stops the words.
@MainActor
final class CloudLiveTranscriber: LiveTranscriptSource {
    var onUpdate: ((LiveTranscript) -> Void)?
    var onFailure: ((String) -> Void)?
    private var session: OpaquePointer?
    private let resampler: StreamingAudioResampler
    private var poll: Task<Void, Never>?

    /// Words GPT will write, when VoiceBuddy Cloud is set up and allowed to show them
    /// (Settings › Dictation › Speech › Live words from VoiceBuddy Cloud); nil otherwise.
    init?(sampleRate: Double, settings: BuddySettings = BuddySettings()) {
        guard settings.usesGPT, settings.showsCloudLiveWords,
              let account = try? CloudAccount.load(),
              let resampler = try? StreamingAudioResampler(inputSampleRate: sampleRate) else { return nil }
        let cloud = CloudOptions(settings.defaults)
        let options = VBOptions(polish: false, traditional: cloud.traditional, paragraph: false, reduce_redundancy: false)
        let session = account.configuration.withUnsafeBytes {
            vb_session_start($0.bindMemory(to: UInt8.self).baseAddress, $0.count, options)
        }
        guard let session else { return nil }
        self.session = session
        self.resampler = resampler
        poll = Task { [weak self] in
            while !Task.isCancelled {
                try? await Task.sleep(for: .milliseconds(150))
                self?.check()
            }
        }
    }

    func append(_ pcm: Data) {
        guard let session else { return }
        let samples = stride(from: 0, to: pcm.count - 1, by: 2).map { index in
            Float(Int16(bitPattern: UInt16(pcm[pcm.startIndex + index]) | UInt16(pcm[pcm.startIndex + index + 1]) << 8)) / 32_768
        }
        try? samples.withUnsafeBufferPointer { floats in
            try resampler.append(floats: floats) { vb_session_feed(session, $0.baseAddress, $0.count) }
        }
    }

    func stop() {
        poll?.cancel()
        poll = nil
        onUpdate = nil
        guard let session else { return }
        self.session = nil
        vb_session_free(session)
    }

    private func check() {
        guard let session else { return }
        if let text = vb_session_take_text(session) {
            defer { vb_string_free(text) }
            onUpdate?(LiveTranscript(settled: String(cString: text)))
        }
        guard vb_session_failed(session) else { return }
        let failure = onFailure
        stop()
        failure?("VoiceBuddy Cloud stopped")
    }
}
