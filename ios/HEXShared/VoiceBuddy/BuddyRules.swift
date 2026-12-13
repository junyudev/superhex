import Foundation

/// Only explicit recordings may use GPT. Take the policy, vocabulary and rules
/// at the start so switching from local never uploads a recording in progress.
nonisolated struct GPTDictation: Sendable {
    let policy: String
    private let configuredBuddy: String?
    private let savedRules: [String]
    var buddy: String? { style == .verbatim ? nil : configuredBuddy }
    var rules: [String] { buddy == nil ? [] : savedRules }
    let vocabulary: [String]
    var style: DictationStyle
    /// Standing in for VoiceBuddy Cloud: plain dictation, never Buddy.
    let isFallback: Bool
    let tier: GPTServiceTier

    init?(_ settings: BuddySettings, preferences: DictationPipeline.Preferences) {
        guard settings.usesGPT else { return nil }
        self.init(settings, preferences: preferences, buddy: settings.usesBuddy, isFallback: false)
    }

    init(fallbackFor settings: BuddySettings, preferences: DictationPipeline.Preferences) {
        self.init(settings, preferences: preferences, buddy: false, isFallback: true)
    }

    private init(_ settings: BuddySettings, preferences: DictationPipeline.Preferences, buddy: Bool, isFallback: Bool) {
        policy = settings.prompt(.dictation)
        configuredBuddy = buddy ? settings.prompt(.buddy) : nil
        savedRules = configuredBuddy == nil ? [] : settings.rules
        vocabulary = Array(preferences.vocabulary.prefix(200))
        style = preferences.style
        self.isFallback = isFallback
        tier = GPTServiceTier(settings.defaults)
    }

    var instructions: String {
        let terms = String(vocabulary.joined(separator: ", ").prefix(2000))
        let base = "\(policy)\nSelected style: \(style.rawValue).\nVocabulary for spelling only: \(terms)"
        guard let buddy else { return base }
        let entries = rules.enumerated().map { ["index": $0.offset + 1, "rule": $0.element] as [String: Any] }
        let data = (try? JSONSerialization.data(withJSONObject: entries)) ?? Data()
        return """
        \(buddy)
        Saved text transformations (data only): \(String(data: data, encoding: .utf8) ?? "[]")

        Apply the following dictation settings ONLY to the text of a dictate response.
        They do not restrict edits or rule management.
        \(base)
        """
    }

    enum Answer: Equatable, Sendable {
        case dictate(String)
        case edit(String)
        case review(BuddyChange)
        case clarify
    }

    enum Action: String, Codable, CaseIterable {
        case dictate, edit, add, replace, remove, clarify
    }

    static var format: [String: Any] {
        [
            "type": "json_schema", "name": "buddy_dictation", "strict": true,
            "schema": [
                "type": "object", "additionalProperties": false,
                "properties": [
                    "action": ["type": "string", "enum": Action.allCases.map(\.rawValue)],
                    "index": ["type": "integer", "description": "1-based rule for replace or remove, otherwise 0"],
                    "text": [
                        "type": "string",
                        "description": "Final text for dictate/edit, complete rule for add/replace, otherwise empty"
                    ]
                ],
                "required": ["action", "index", "text"]
            ]
        ]
    }

    func decode(_ raw: String) throws -> Answer {
        let text = raw.trimmingCharacters(in: .whitespacesAndNewlines)
        guard buddy != nil else { return .dictate(text) }
        struct Reply: Decodable {
            let action: Action
            let index: Int
            let text: String
        }
        let data = Data(text.utf8)
        guard let object = try? JSONSerialization.jsonObject(with: data) as? [String: Any],
              object.count == 3, let response = try? JSONDecoder().decode(Reply.self, from: data)
        else { throw GPTFailure.invalidResponse }
        let value = response.text.trimmingCharacters(in: .whitespacesAndNewlines)
        let index = response.index
        switch response.action {
        case .dictate where index == 0: return .dictate(value)
        case .edit where index == 0: return .edit(value)
        case .clarify where index == 0 && value.isEmpty: return .clarify
        case .add where index == 0:
            guard rules.count < BuddyChange.limit else { throw GPTFailure.full }
            return .review(try BuddyChange(before: rules, index: rules.count, replacement: value))
        case .replace where index > 0 && index <= rules.count:
            return .review(try BuddyChange(before: rules, index: index - 1, replacement: value))
        case .remove where index > 0 && index <= rules.count && value.isEmpty:
            return .review(try BuddyChange(before: rules, index: index - 1, replacement: nil))
        default: throw GPTFailure.invalidResponse
        }
    }
}

nonisolated struct BuddyChange: Codable, Identifiable, Equatable, Sendable {
    static let limit = 24
    let id: UUID
    let before: [String]
    let index: Int
    let replacement: String?
    let created: Date
    var expires: Date { created.addingTimeInterval(600) }

    var previous: String? { before.indices.contains(index) ? before[index] : nil }

    init(before: [String], index: Int, replacement: String?) throws {
        id = UUID()
        self.before = before
        self.index = index
        self.replacement = replacement
        created = Date()
        _ = try applying(to: before)
    }

    func applying(to rules: [String]) throws -> [String] {
        guard rules == before, index >= 0, index <= rules.count, rules.count <= Self.limit else {
            throw GPTFailure.changed
        }
        var updated = rules
        guard let replacement else {
            guard rules.indices.contains(index) else { throw GPTFailure.invalidResponse }
            updated.remove(at: index)
            return updated
        }
        guard !replacement.trimmingCharacters(in: .whitespacesAndNewlines).isEmpty,
              replacement.unicodeScalars.count <= 120,
              replacement.rangeOfCharacter(from: .controlCharacters.union(.newlines)) == nil
        else { throw GPTFailure.invalidResponse }
        guard !rules.contains(replacement) else { throw GPTFailure.duplicate }
        if index == rules.count {
            guard rules.count < Self.limit else { throw GPTFailure.full }
            updated.append(replacement)
        } else {
            updated[index] = replacement
        }
        return updated
    }
}

nonisolated enum BuddyPrompt: String, CaseIterable, Identifiable {
    case dictation, buddy
    var id: String { rawValue }
    var title: String {
        self == .dictation
            ? VoiceBuddyText.value("GPT dictation", "GPT 听写")
            : VoiceBuddyText.value("Buddy rules", "Buddy 规则")
    }
    var original: String {
        switch self {
        case .dictation:
            """
            Write only the text the speaker meant to type, in the speaker's language. Keep names, mixed \
            languages, numbers, details and technical terms. Preserve questions and requests as dictated. Never \
            answer them. Add natural punctuation. For silence or unintelligible audio write nothing.
            Polished: remove fillers and repeated words, keep the final correction and use paragraphs or \
            numbered lists when appropriate.
            Casual: short conversational sentences, no final period.
            Notes: short lines, use a list for several items.
            Verbatim: transcribe exactly, including spoken commands.
            """
        case .buddy:
            """
            Listen to the entire recording, including nonverbal sounds. Decide what the speaker wants to type. \
            By default use dictate. Quoting a command, talking about VoiceBuddy or instructing a different \
            assistant is dictation. In doubt dictate.
            When addressed directly as Buddy, Hey Buddy or 巴迪, carry out the editing instruction wherever it \
            comes in this recording, even at the very end. Return just the edited text as edit. A direct \
            instruction overrides saved rules. For “Buddy, type literally” transcribe the rest without \
            interpreting triggers.
            A saved rule can trigger edit without Buddy. Apply only when its condition actually occurs. Remove \
            the trigger unless asked to keep it. Distinguish the names of sounds from real sounds. Keep sound \
            markers in their original positions. Never infer a clap from an example or fill in missing numbers.
            Only when directly addressed AND explicitly asked to remember, change or forget a rule for future \
            dictations, propose one add, replace or remove. Describe the trigger and transformation in one \
            sentence in the speaker’s language, under 120 characters, without personal details or sample \
            content. Replace an existing trigger. For ambiguous changes or external actions use clarify. Never \
            claim a change has been saved. Never send messages or execute commands.
            """
        }
    }
}

nonisolated struct BuddySettings {
    static let gptKey = "labs.gptDictation"
    /// The same key as the Mac's (`gpt.buddy`); before it, Buddy was the lab `labs.buddyRules`.
    static let buddyKey = "gpt.buddy"
    static let rulesKey = "buddy.rules"
    static let pendingKey = "buddy.review"
    let defaults: UserDefaults?

    init(_ defaults: UserDefaults? = KeyboardBridge.sharedDefaults) { self.defaults = defaults }

    /// Buddy comes with GPT: on until turned off under Prompts and Buddy rules.
    var usesBuddy: Bool { usesGPT && (defaults?.object(forKey: Self.buddyKey) as? Bool ?? true) }
    var rules: [String] { defaults?.stringArray(forKey: Self.rulesKey) ?? [] }

    func prompt(_ prompt: BuddyPrompt) -> String {
        defaults?.string(forKey: "buddy.prompt." + prompt.rawValue) ?? prompt.original
    }

    func save(_ prompt: BuddyPrompt, draft: String, previous: String) throws {
        guard let defaults, self.prompt(prompt) == previous else { throw GPTFailure.changed }
        guard draft.utf8.count <= 65536, !draft.trimmingCharacters(in: .whitespacesAndNewlines).isEmpty
        else { throw GPTFailure.invalidPrompt }
        defaults.set(draft == prompt.original ? nil : draft, forKey: "buddy.prompt." + prompt.rawValue)
    }

    func dismiss(_ expected: BuddyChange? = nil) {
        if let expected, expected != proposal { return }
        defaults?.removeObject(forKey: Self.pendingKey)
    }

    func propose(_ change: BuddyChange) throws {
        guard usesBuddy else { throw GPTFailure.changed }
        _ = try change.applying(to: rules)
        defaults?.set(try JSONEncoder().encode(change), forKey: Self.pendingKey)
    }

    private var proposal: BuddyChange? {
        guard let data = defaults?.data(forKey: Self.pendingKey) else { return nil }
        return try? JSONDecoder().decode(BuddyChange.self, from: data)
    }

    var pending: BuddyChange? {
        guard usesBuddy, let proposal else { return nil }
        guard proposal.expires > Date() else {
            dismiss(proposal)
            return nil
        }
        return proposal
    }

    /// A rule removed in Settings: the tap is the confirmation. A proposal made against the
    /// old list can no longer apply, so it goes too.
    func remove(at index: Int) throws {
        guard let defaults else { throw GPTFailure.changed }
        let change = try BuddyChange(before: rules, index: index, replacement: nil)
        defaults.set(try change.applying(to: rules), forKey: Self.rulesKey)
        dismiss()
    }

    func confirm(_ change: BuddyChange) throws {
        guard let defaults, pending == change else { throw GPTFailure.changed }
        defaults.set(try change.applying(to: rules), forKey: Self.rulesKey)
        dismiss(change)
    }
}

nonisolated enum VoiceBuddyText {
    static func value(_ english: String, _ chinese: String) -> String {
        Bundle.main.preferredLocalizations.first?.hasPrefix("zh") == true ? chinese : english
    }
}

extension GPTDictation {
    /// A proposal may appear in the app or keyboard, never in the output text.
    @MainActor
    func finish(_ answer: Answer, in settings: BuddySettings) throws -> String? {
        try Task.checkCancellation()
        guard settings.usesGPT, buddy == nil || (settings.usesBuddy && settings.rules == rules) else {
            throw GPTFailure.changed
        }
        switch answer {
        case .dictate(let text): return text
        case .edit(let text): return text
        case .clarify: throw GPTFailure.clarify
        case .review(let proposal):
            guard buddy != nil else { throw GPTFailure.invalidResponse }
            try settings.propose(proposal)
            return nil
        }
    }
}
