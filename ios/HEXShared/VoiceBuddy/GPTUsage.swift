import Foundation

/// OpenAI's service tier for GPT dictation, as on the Mac (`gpt.service_tier`). Fast (the priority
/// tier) answers about twice as quickly and uses more of the ChatGPT plan.
nonisolated enum GPTServiceTier: String, CaseIterable, Sendable {
    case fast, standard

    static let key = "gpt.serviceTier"

    init(_ defaults: UserDefaults?) {
        self = defaults?.string(forKey: Self.key).flatMap(Self.init(rawValue:)) ?? .fast
    }

    /// The request's `service_tier`, as Codex sends it.
    var requestValue: String { self == .fast ? "priority" : "default" }
    var title: String { self == .fast ? VoiceBuddyText.value("Fast", "快速") : VoiceBuddyText.value("Standard", "标准") }
}

/// One GPT request's tokens, as the Responses API reports them, and the tier it asked for (the
/// service reports `default` either way).
nonisolated struct GPTUsage: Codable, Equatable, Sendable {
    var at: Date
    var input: Int
    var cached: Int
    var output: Int
    var reasoning: Int
    var fast: Bool

    var total: Int { input + output }

    /// The `usage` of a completed response.
    init?(_ usage: [String: Any]?, fast: Bool, at: Date = Date()) {
        guard let usage, let input = usage["input_tokens"] as? Int, let output = usage["output_tokens"] as? Int else {
            return nil
        }
        self.at = at
        self.input = input
        self.output = output
        cached = (usage["input_tokens_details"] as? [String: Any])?["cached_tokens"] as? Int ?? 0
        reasoning = (usage["output_tokens_details"] as? [String: Any])?["reasoning_tokens"] as? Int ?? 0
        self.fast = fast
    }
}

/// What GPT dictation spent on this iPhone, shared by the app and keyboard through the App Group:
/// each request's counts (no text) for 90 days.
nonisolated struct GPTUsageLedger {
    static let key = "gpt.usage"
    private static let keepDays = 90
    private static let maxRequests = 5_000
    let defaults: UserDefaults?

    init(_ defaults: UserDefaults? = KeyboardBridge.sharedDefaults) { self.defaults = defaults }

    var requests: [GPTUsage] {
        guard let data = defaults?.data(forKey: Self.key) else { return [] }
        return (try? JSONDecoder().decode([GPTUsage].self, from: data)) ?? []
    }

    func record(_ usage: GPTUsage, calendar: Calendar = .current) {
        let all = requests + [usage]
        let newest = all.map(\.at).max() ?? usage.at
        guard let cutoff = calendar.date(byAdding: .day, value: -Self.keepDays, to: newest) else { return }
        let kept = all.filter { $0.at > cutoff }.suffix(Self.maxRequests)
        defaults?.set(try? JSONEncoder().encode(Array(kept)), forKey: Self.key)
    }

    /// Requests and tokens over the last `days` calendar days, today included.
    func totals(days: Int, now: Date = Date(), calendar: Calendar = .current) -> (requests: Int, tokens: Int) {
        guard let start = calendar.date(byAdding: .day, value: 1 - days, to: calendar.startOfDay(for: now)) else {
            return (0, 0)
        }
        let spent = requests.filter { $0.at >= start }
        return (spent.count, spent.reduce(0) { $0 + $1.total })
    }
}
