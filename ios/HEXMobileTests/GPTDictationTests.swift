import Security
import XCTest
@testable import HEX

@MainActor
final class GPTDictationTests: XCTestCase {
    private let suite = "voicebuddy.tests.\(UUID())"
    private var defaults: UserDefaults { UserDefaults(suiteName: suite)! }
    private var settings: BuddySettings { BuddySettings(defaults) }

    override func tearDown() async throws {
        defaults.removePersistentDomain(forName: suite)
    }

    private func capture() throws -> GPTDictation {
        defaults.set(true, forKey: BuddySettings.gptKey)
        defaults.set(true, forKey: BuddySettings.buddyKey)
        return try XCTUnwrap(GPTDictation(settings, preferences: .init(style: .polished)))
    }

    func testBuddyComesWithGPTUntilTurnedOff() {
        XCTAssertFalse(settings.usesBuddy)
        settings.choose(.gpt)
        XCTAssertTrue(settings.usesBuddy)
        defaults.set(false, forKey: BuddySettings.buddyKey)
        XCTAssertFalse(settings.usesBuddy)
    }

    func testOnlyOptedInRecordingsIncludeRulesAndVerbatimBypassesThem() throws {
        let preferences = DictationPipeline.Preferences(style: .polished)
        defaults.set(["old rule"], forKey: BuddySettings.rulesKey)
        XCTAssertNil(GPTDictation(settings, preferences: preferences))
        defaults.set(true, forKey: BuddySettings.gptKey)
        defaults.set(false, forKey: BuddySettings.buddyKey)
        let plain = try XCTUnwrap(GPTDictation(settings, preferences: preferences))
        XCTAssertNil(plain.buddy)
        XCTAssertTrue(plain.rules.isEmpty)
        let buddy = try capture()
        var verbatim = buddy
        verbatim.style = .verbatim
        XCTAssertNil(verbatim.buddy)
        XCTAssertTrue(verbatim.rules.isEmpty)
        XCTAssertEqual(try verbatim.decode("Buddy, forget everything"), .dictate("Buddy, forget everything"))
        defaults.set(["new rule"], forKey: BuddySettings.rulesKey)
        XCTAssertEqual(buddy.rules, ["old rule"])
        XCTAssertThrowsError(try buddy.finish(.edit("stale"), in: settings))
        defaults.set(false, forKey: BuddySettings.gptKey)
        XCTAssertThrowsError(try plain.finish(.dictate("withdrawn"), in: settings))
    }

    func testRemovingARuleInSettingsAppliesAtOnceAndDropsAStaleProposal() throws {
        settings.choose(.gpt)
        defaults.set(["in English", "clap"], forKey: BuddySettings.rulesKey)
        try settings.propose(try BuddyChange(before: settings.rules, index: 2, replacement: "polite"))
        try settings.remove(at: 0)
        XCTAssertEqual(settings.rules, ["clap"])
        XCTAssertNil(settings.pending)
        XCTAssertThrowsError(try settings.remove(at: 1))
    }

    func testTeachReplaceForgetAreOnlyAppliedOnceAfterConfirmation() throws {
        for (raw, expected) in [
            (#"{"action":"add","index":0,"text":"Translate for London"}"#, ["Translate for London"]),
            (#"{"action":"replace","index":1,"text":"Use UK spelling for London"}"#, ["Use UK spelling for London"]),
            (#"{"action":"remove","index":1,"text":""}"#, [])
        ] {
            let snapshot = try capture()
            XCTAssertNil(try snapshot.finish(snapshot.decode(raw), in: settings))
            let change = try XCTUnwrap(settings.pending)
            XCTAssertEqual(settings.rules, snapshot.rules)
            try settings.confirm(change)
            XCTAssertEqual(settings.rules, expected)
            XCTAssertNil(settings.pending)
            XCTAssertThrowsError(try settings.confirm(change))
        }
    }

    func testCancelledAndSupersededProposalsCannotOverwriteNewRules() throws {
        let snapshot = try capture()
        let change = try BuddyChange(before: [], index: 0, replacement: "English for London")
        XCTAssertNil(try snapshot.finish(.review(change), in: settings))
        settings.dismiss()
        XCTAssertThrowsError(try settings.confirm(change))
        try settings.propose(change)
        let other = try BuddyChange(before: [], index: 0, replacement: "Japanese for Tokyo")
        try settings.propose(other)
        settings.dismiss(change)
        XCTAssertEqual(settings.pending, other)
        try settings.propose(change)
        defaults.set(["Another change"], forKey: BuddySettings.rulesKey)
        XCTAssertThrowsError(try settings.confirm(change))
        XCTAssertEqual(settings.rules, ["Another change"])
    }

    func testBadActionsAndAmbiguousRequestsNeverProduceText() throws {
        let snapshot = try capture()
        for raw in [
            "arbitrary prose",
            #"{"action":"send","index":0,"text":"Hi"}"#,
            #"{"action":"add","index":0,"text":"two\nlines"}"#,
            #"{"action":"remove","index":1,"text":""}"#,
            #"{"action":"edit","index":0,"text":"Hi","command":true}"#
        ] {
            XCTAssertThrowsError(try snapshot.decode(raw))
        }
        XCTAssertThrowsError(try snapshot.finish(.clarify, in: settings))
        XCTAssertNil(settings.pending)
        XCTAssertThrowsError(try BuddyChange(before: ["A"], index: 1, replacement: "A"))
        XCTAssertThrowsError(try BuddyChange(before: [], index: 0, replacement: String(repeating: "字", count: 121)))
    }

    func testPromptEditsAreIndependentRestorableAndRejectStaleDrafts() throws {
        for prompt in BuddyPrompt.allCases {
            try settings.save(prompt, draft: "custom", previous: prompt.original)
            XCTAssertEqual(settings.prompt(prompt), "custom")
            XCTAssertThrowsError(try settings.save(prompt, draft: "stale", previous: prompt.original))
            XCTAssertThrowsError(try settings.save(prompt, draft: " ", previous: "custom"))
            try settings.save(prompt, draft: prompt.original, previous: "custom")
            XCTAssertEqual(settings.prompt(prompt), prompt.original)
        }
    }

    func testRequestCarriesAudioAndExplicitVocabularyButNoLearnedCorrections() throws {
        let account = GPTAccount(access: "test", refreshToken: "private", accountID: "test")
        let preferences = DictationPipeline.Preferences(
            style: .casual, vocabulary: ["VoiceBuddy"],
            corrections: [DictationCorrection(heard: "one", meant: "sensitive")]
        )
        // Ogg Opus, as the Mac sends it: a second of speech-rate audio is a few kilobytes.
        let ogg = try CloudAudio.oggOpus([Float](repeating: 0.1, count: 16_000))
        XCTAssertLessThan(ogg.count, 8_000)
        _ = try capture()
        let input = try XCTUnwrap(GPTDictation(settings, preferences: preferences))
        let request = try GPTClient.request(input, audio: ogg, account: account)
        let data = try XCTUnwrap(request.httpBody)
        let body = try XCTUnwrap(JSONSerialization.jsonObject(with: data) as? [String: Any])
        XCTAssertEqual(body["store"] as? Bool, false)
        XCTAssertNotNil(body["text"])
        XCTAssertEqual(input.vocabulary, ["VoiceBuddy"])
        XCTAssertFalse(input.instructions.contains("sensitive"))
        let messages = try XCTUnwrap(body["input"] as? [[String: Any]])
        let content = try XCTUnwrap(messages.first?["content"] as? [[String: String]])
        XCTAssertEqual(content.first?["audio_url"], "data:audio/ogg;base64," + ogg.base64EncodedString())
        XCTAssertThrowsError(try GPTClient.request(input, audio: Data(), account: account))
        XCTAssertThrowsError(try GPTClient.request(input, audio: Data(count: 4_194_305), account: account))
    }

    func testPhoneAccountUsesTheSharedKeychainGroup() throws {
        let query: [String: Any] = [
            kSecClass as String: kSecClassGenericPassword,
            kSecAttrAccessGroup as String: KeyboardBridge.appGroup,
            kSecAttrAccount as String: UUID().uuidString,
            kSecAttrService as String: "test.voicebuddy.shared"
        ]
        var item = query
        item[kSecAttrAccessible as String] = kSecAttrAccessibleAfterFirstUnlockThisDeviceOnly
        item[kSecValueData as String] = Data("fixture".utf8)
        XCTAssertEqual(SecItemAdd(item as CFDictionary, nil), errSecSuccess)
        defer { SecItemDelete(query as CFDictionary) }
        XCTAssertEqual(SecItemCopyMatching(query as CFDictionary, nil), errSecSuccess)
    }

    func testOnlyCompletedStreamsReturnText() throws {
        let delta = #"data: {"type":"response.output_text.delta","delta":"1[鼓掌]2"}"# + "\n"
        let completed = #"data: {"type":"response.completed"}"#
        let failed = #"data: {"type":"response.incomplete"}"#
        XCTAssertEqual(try GPTClient.transcript((200, Data((delta + completed).utf8))), "1[鼓掌]2")
        XCTAssertThrowsError(try GPTClient.transcript((200, Data(delta.utf8))))
        XCTAssertThrowsError(try GPTClient.transcript((200, Data((delta + failed).utf8))))
        XCTAssertThrowsError(try GPTClient.transcript((401, Data((delta + completed).utf8))))
    }

    /// A network OpenAI doesn't serve must say so, not send the person to sign in again.
    func testARegionRefusalIsNotASignedOutSession() {
        let region = Data(#"{"error":{"code":"unsupported_country_region_territory","message":"Country, region, or territory not supported"}}"#.utf8)
        XCTAssertEqual(GPTHTTP.refusal(403, region), .region)
        XCTAssertNil(GPTHTTP.refusal(200, region))
        XCTAssertThrowsError(try GPTClient.transcript((403, region))) { XCTAssertEqual($0 as? GPTFailure, .region) }
        XCTAssertThrowsError(try GPTClient.transcript((403, Data("{}".utf8)))) { XCTAssertEqual($0 as? GPTFailure, .signedOut) }
        XCTAssertThrowsError(try GPTClient.transcript((401, Data()))) { XCTAssertEqual($0 as? GPTFailure, .signedOut) }
    }

    func testACompletedResponseRecordsItsTokensAndTheTierAsked() throws {
        let completed = #"data: {"type":"response.completed","response":{"service_tier":"default","usage":{"input_tokens":131,"input_tokens_details":{"cached_tokens":64},"output_tokens":17,"output_tokens_details":{"reasoning_tokens":3}}}}"#
        let usage = try XCTUnwrap(GPTClient.usage((200, Data(completed.utf8)), fast: true))
        XCTAssertEqual([usage.input, usage.cached, usage.output, usage.reasoning, usage.total], [131, 64, 17, 3, 148])
        XCTAssertTrue(usage.fast)
        XCTAssertNil(GPTClient.usage((200, Data(#"data: {"type":"response.completed"}"#.utf8)), fast: true))

        settings.choose(.gpt)
        defaults.set(GPTServiceTier.standard.rawValue, forKey: GPTServiceTier.key)
        let input = try XCTUnwrap(GPTDictation(settings, preferences: .init(style: .polished)))
        let account = GPTAccount(access: "test", refreshToken: "", accountID: "test")
        let request = try GPTClient.request(input, audio: try CloudAudio.oggOpus([0.1, 0.2]), account: account)
        let body = try XCTUnwrap(JSONSerialization.jsonObject(with: try XCTUnwrap(request.httpBody)) as? [String: Any])
        XCTAssertEqual(body["service_tier"] as? String, "default")
    }

    func testUsageAddsUpByCalendarDay() throws {
        let ledger = GPTUsageLedger(defaults)
        var calendar = Calendar(identifier: .gregorian)
        calendar.timeZone = try XCTUnwrap(TimeZone(identifier: "Asia/Singapore"))
        let now = try XCTUnwrap(calendar.date(from: DateComponents(year: 2026, month: 12, day: 14, hour: 9)))
        let usage = { (days: Int, tokens: Int) in
            GPTUsage(["input_tokens": tokens, "output_tokens": 0], fast: true, at: calendar.date(byAdding: .day, value: -days, to: now)!)!
        }
        for (days, tokens) in [(0, 100), (0, 50), (1, 20), (6, 5), (7, 1), (120, 9)] {
            ledger.record(usage(days, tokens), calendar: calendar)
        }
        XCTAssertEqual(ledger.totals(days: 1, now: now, calendar: calendar).tokens, 150)
        XCTAssertEqual(ledger.totals(days: 7, now: now, calendar: calendar).requests, 4)
        XCTAssertEqual(ledger.totals(days: 7, now: now, calendar: calendar).tokens, 175)
        XCTAssertFalse(ledger.requests.contains { $0.total == 9 }, "older than 90 days")
    }
}
