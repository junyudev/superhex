import AVFoundation
import XCTest
@testable import HEX

@MainActor
final class CloudDictationTests: XCTestCase {
    private let suite = "voicebuddy.cloud.tests.\(UUID())"
    private var defaults: UserDefaults { UserDefaults(suiteName: suite)! }
    private var settings: BuddySettings { BuddySettings(defaults) }

    override func tearDown() async throws {
        defaults.removePersistentDomain(forName: suite)
    }

    func testTheLabSwitchBecomesGPTUntilAnotherBackendIsChosen() {
        XCTAssertEqual(settings.backend, .local)
        defaults.set(true, forKey: BuddySettings.gptKey)
        XCTAssertEqual(settings.backend, .gpt)
        settings.choose(.cloud)
        XCTAssertEqual(settings.backend, .cloud)
        XCTAssertNil(defaults.object(forKey: BuddySettings.gptKey))
        XCTAssertNil(GPTDictation(settings, preferences: .init(style: .polished)))
        XCTAssertNotNil(CloudDictation(settings, preferences: .init(style: .polished)))
        settings.choose(.local)
        XCTAssertNil(CloudDictation(settings, preferences: .init(style: .polished)))
    }

    func testVerbatimAsksForTheWordsAsHeardAndKeepsOtherOptions() throws {
        settings.choose(.cloud)
        defaults.set(true, forKey: CloudOptions.traditionalKey)
        var dictation = try XCTUnwrap(CloudDictation(settings, preferences: .init(style: .polished)))
        XCTAssertTrue(dictation.serviceOptions.polish)
        dictation.style = .verbatim
        XCTAssertFalse(dictation.serviceOptions.polish)
        XCTAssertTrue(dictation.serviceOptions.traditional)
        defaults.set(false, forKey: CloudOptions.polishKey)
        let unpolished = try XCTUnwrap(CloudDictation(settings, preferences: .init(style: .casual)))
        XCTAssertFalse(unpolished.serviceOptions.polish)
    }

    func testOnlyAConfigurationFileIsAccepted() {
        for file in [Data(), Data("{}".utf8), Data(#"{"host": 7}"#.utf8), Data("not json".utf8)] {
            XCTAssertThrowsError(try CloudClient.parse(file)) { XCTAssertEqual($0 as? CloudFailure, .invalidFile) }
        }
    }

    /// The keyboard's web capture records at the device rate when 16 kHz isn't offered.
    func testRecordingsReachTheServiceAs16kHzMono() throws {
        let url = FileManager.default.temporaryDirectory.appendingPathComponent("cloud-\(UUID()).wav")
        defer { try? FileManager.default.removeItem(at: url) }
        let format = try XCTUnwrap(AVAudioFormat(standardFormatWithSampleRate: 48_000, channels: 2))
        let buffer = try XCTUnwrap(AVAudioPCMBuffer(pcmFormat: format, frameCapacity: 48_000))
        buffer.frameLength = 48_000
        for channel in 0..<2 {
            for frame in 0..<48_000 { buffer.floatChannelData![channel][frame] = sinf(Float(frame) * 0.05) * 0.5 }
        }
        let settings: [String: Any] = [
            AVFormatIDKey: kAudioFormatLinearPCM, AVSampleRateKey: 48_000, AVNumberOfChannelsKey: 2, AVLinearPCMBitDepthKey: 16
        ]
        try AVAudioFile(forWriting: url, settings: settings).write(from: buffer)

        let samples = try CloudAudio.samples(url)
        XCTAssertEqual(Double(samples.count), 16_000, accuracy: 200)
        XCTAssertGreaterThan(samples.map(abs).max() ?? 0, 0.3)
    }
}
