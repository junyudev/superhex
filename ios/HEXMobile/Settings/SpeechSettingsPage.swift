import SwiftUI
import UniformTypeIdentifiers

/// Settings › Dictation › Speech: where dictation is transcribed, and each cloud's setup.
/// Choosing a cloud that isn't set up sets it up (registers with VoiceBuddy Cloud, signs in to
/// ChatGPT) and chooses it once that succeeds; until then dictation stays local.
struct SpeechSettingsPage: View {
    @Bindable var dictation: DictationController
    @AppStorage(CloudOptions.polishKey, store: KeyboardBridge.sharedDefaults) private var polish = true
    @AppStorage(CloudOptions.repetitionKey, store: KeyboardBridge.sharedDefaults) private var repetition = false
    @AppStorage(CloudOptions.paragraphKey, store: KeyboardBridge.sharedDefaults) private var paragraph = false
    @AppStorage(CloudOptions.traditionalKey, store: KeyboardBridge.sharedDefaults) private var traditional = false
    @AppStorage(CloudOptions.fallbackKey, store: KeyboardBridge.sharedDefaults) private var fallback = true
    @AppStorage(BuddySettings.cloudLiveWordsKey, store: KeyboardBridge.sharedDefaults) private var cloudLiveWords = true
    @AppStorage(GPTServiceTier.key, store: KeyboardBridge.sharedDefaults) private var tier = GPTServiceTier.fast.rawValue
    @State private var spent: Spent?
    @State private var cloud: CloudAccount?
    @State private var chatGPT = ChatGPTSignIn()
    @State private var working: Work?
    @State private var reachable: Bool?
    @State private var failure: String?
    @State private var importing = false
    @State private var removing = false
    @Environment(\.scenePhase) private var phase

    private enum Work { case registering, checking }

    var body: some View {
        SettingsPageScaffold(title: LocalizedStringKey(VoiceBuddyText.value("Speech", "语音识别"))) {
            SettingsCard {
                ForEach(SpeechBackend.allCases) { backend in
                    if backend != SpeechBackend.allCases.first { SettingsDivider() }
                    Button { choose(backend) } label: { row(backend) }
                        .buttonStyle(.plain)
                        .disabled(dictation.capture.isBusy || working != nil || chatGPT.phase != .idle)
                }
            }
            if let failure = failure ?? chatGPT.failure {
                Text(failure).font(.subheadline).foregroundStyle(HexTheme.danger).padding(.horizontal, 16)
            }
            if case .code(let code) = chatGPT.phase {
                ChatGPTCodeCard(code: code) { chatGPT.cancel() }
            }

            SettingsSectionHeader(title: "VoiceBuddy Cloud")
            if let cloud {
                cloudOptions(cloud)
            } else {
                SettingsCard {
                    Button { importing = true } label: {
                        SettingsLinkLabel(title: VoiceBuddyText.value("Use a configuration file…", "使用配置文件…"), icon: "doc")
                    }
                    .buttonStyle(.plain)
                    .disabled(working != nil)
                }
            }

            SettingsSectionHeader(title: "GPT")
            SettingsCard {
                if chatGPT.signedIn {
                    action("ChatGPT", icon: "checkmark.circle.fill", iconTint: HexTheme.success) {
                        Button(VoiceBuddyText.value("Sign out", "退出登录")) {
                            chatGPT.signOut()
                            dictation.reconcileBackend()
                        }
                        .disabled(dictation.capture.isBusy)
                    }
                } else {
                    Button { start() } label: {
                        action(VoiceBuddyText.value("Sign in with ChatGPT", "使用 ChatGPT 登录"), icon: "person.crop.circle") {
                            if chatGPT.phase == .starting { ProgressView() }
                        }
                    }
                    .buttonStyle(.plain)
                    .disabled(chatGPT.phase != .idle)
                }
                if chatGPT.signedIn {
                    SettingsDivider()
                    SettingsAdaptiveRow(
                        title: VoiceBuddyText.value("Service tier", "服务等级"),
                        detail: VoiceBuddyText.value("Fast answers about twice as quickly and uses more of your ChatGPT plan.",
                                                     "快速档大约快一倍，消耗更多 ChatGPT 套餐额度。")
                    ) {
                        SettingsSegments(
                            items: GPTServiceTier.allCases,
                            selected: GPTServiceTier(rawValue: tier) ?? .fast,
                            label: \.title,
                            onSelect: { tier = $0.rawValue }
                        )
                    }
                    .padding(.horizontal, 16)
                    .padding(.vertical, 10)
                    .frame(minHeight: 50)
                }
                if let spent {
                    SettingsDivider()
                    HStack(spacing: 12) {
                        SettingsRowLabel(title: VoiceBuddyText.value("Usage", "用量"), detail: spent.last)
                        Spacer(minLength: 8)
                        Text(spent.totals)
                            .font(.subheadline)
                            .foregroundStyle(HexTheme.textMuted)
                            .multilineTextAlignment(.trailing)
                    }
                    .padding(.horizontal, 16)
                    .padding(.vertical, 10)
                    .frame(minHeight: 54)
                }
                if cloud != nil {
                    SettingsDivider()
                    SettingsToggleRow(
                        title: VoiceBuddyText.value("Live words from VoiceBuddy Cloud", "VoiceBuddy Cloud 实时字幕"),
                        detail: VoiceBuddyText.value("Shows the words as you speak in the keyboard. GPT still writes the text.",
                                                     "在键盘里边说边显示文字，最终文字仍由 GPT 写出。"),
                        isOn: $cloudLiveWords
                    )
                }
                SettingsDivider()
                NavigationLink {
                    GPTSettingsPage(dictation: dictation)
                } label: {
                    SettingsLinkLabel(title: GPTSettingsPage.title, icon: "text.alignleft")
                }
                .buttonStyle(.plain)
            }
        }
        .fileImporter(isPresented: $importing, allowedContentTypes: [.json, .data]) { importFile($0) }
        .confirmationDialog(
            VoiceBuddyText.value("Remove VoiceBuddy Cloud from this iPhone?", "要从这台 iPhone 移除 VoiceBuddy Cloud 吗？"),
            isPresented: $removing, titleVisibility: .visible
        ) {
            Button(VoiceBuddyText.value("Remove", "移除"), role: .destructive) { remove() }
        }
        .onAppear { refresh() }
        .onChange(of: phase) { _, phase in if phase == .active { refresh() } }
        .task(id: working) { await perform() }
    }

    private func row(_ backend: SpeechBackend) -> some View {
        HStack(spacing: 12) {
            SettingsRowLabel(title: backend.title, detail: detail(backend))
            Spacer(minLength: 8)
            if backend == .cloud && working == .registering || backend == .gpt && chatGPT.phase != .idle {
                ProgressView()
            } else if dictation.backend == backend {
                Image(systemName: "checkmark")
                    .font(.body.weight(.semibold))
                    .foregroundStyle(HexTheme.success)
            }
        }
        .padding(.horizontal, 16)
        .padding(.vertical, 10)
        .frame(minHeight: 54)
        .contentShape(Rectangle())
        .accessibilityAddTraits(dictation.backend == backend ? .isSelected : [])
    }

    private func detail(_ backend: SpeechBackend) -> String {
        switch backend {
        case .cloud:
            guard let cloud else { return VoiceBuddyText.value("Tap to set up", "轻点以设置") }
            return VoiceBuddyText.value("Sends audio to \(cloud.host)", "录音发送至 \(cloud.host)")
        case .gpt:
            return chatGPT.signedIn
                ? VoiceBuddyText.value("Sends audio to OpenAI", "录音发送至 OpenAI")
                : VoiceBuddyText.value("Tap to sign in with ChatGPT", "轻点以登录 ChatGPT")
        case .local:
            return VoiceBuddyText.value("Audio stays on this iPhone", "录音不离开本机")
        }
    }

    @ViewBuilder
    private func cloudOptions(_ cloud: CloudAccount) -> some View {
        SettingsCard {
            SettingsToggleRow(title: VoiceBuddyText.value("Polish text", "润色文字"), isOn: $polish)
            SettingsDivider()
            SettingsToggleRow(title: VoiceBuddyText.value("Remove repetition", "去除重复"), isOn: $repetition)
            SettingsDivider()
            SettingsToggleRow(title: VoiceBuddyText.value("Paragraph breaks", "自动分段"), isOn: $paragraph)
            SettingsDivider()
            SettingsToggleRow(title: VoiceBuddyText.value("Traditional Chinese", "繁体中文"), isOn: $traditional)
            if chatGPT.signedIn {
                SettingsDivider()
                SettingsToggleRow(
                    title: VoiceBuddyText.value("Fall back to GPT", "失败时改用 GPT"),
                    detail: VoiceBuddyText.value("Sends the recording to OpenAI when VoiceBuddy Cloud can’t finish",
                                                 "VoiceBuddy Cloud 未能完成时，把录音发给 OpenAI"),
                    isOn: $fallback
                )
            }
        }
        SettingsCard {
            Button { working = .checking } label: {
                action(VoiceBuddyText.value("Test connection", "测试连接"), icon: "antenna.radiowaves.left.and.right") {
                    if working == .checking {
                        ProgressView()
                    } else if let reachable {
                        Image(systemName: reachable ? "checkmark.circle.fill" : "xmark.circle.fill")
                            .foregroundStyle(reachable ? HexTheme.success : HexTheme.danger)
                    }
                }
            }
            .buttonStyle(.plain)
            SettingsDivider()
            Button { importing = true } label: {
                action(VoiceBuddyText.value("Replace with a file…", "换用配置文件…"), icon: "doc") { EmptyView() }
            }
            .buttonStyle(.plain)
            SettingsDivider()
            Button { removing = true } label: {
                action(VoiceBuddyText.value("Remove", "移除"), icon: "trash", tint: HexTheme.danger) { EmptyView() }
            }
            .buttonStyle(.plain)
            .disabled(dictation.capture.isBusy)
        }
        .disabled(working != nil)
    }

    private func action(
        _ title: String, icon: String, tint: Color = HexTheme.textBase, iconTint: Color? = nil,
        @ViewBuilder trailing: () -> some View
    ) -> some View {
        HStack(spacing: 12) {
            Image(systemName: icon).font(.body)
                .foregroundStyle(iconTint ?? (tint == HexTheme.textBase ? HexTheme.textMuted : tint))
                .frame(width: 24)
            Text(title).font(.body).foregroundStyle(tint)
            Spacer(minLength: 8)
            trailing()
        }
        .padding(.horizontal, 16)
        .padding(.vertical, 10)
        .frame(minHeight: 54)
        .contentShape(Rectangle())
    }

    private func choose(_ backend: SpeechBackend) {
        failure = nil
        switch backend {
        case .cloud where cloud == nil: working = .registering
        case .gpt where !chatGPT.signedIn: start { dictation.setBackend(.gpt) }
        default: dictation.setBackend(backend)
        }
    }

    private func start(then done: @escaping @MainActor () -> Void = {}) {
        failure = nil
        chatGPT.start(then: done)
    }

    private func perform() async {
        guard let work = working else { return }
        do {
            switch work {
            case .registering:
                let account = try await CloudClient.register()
                try account.save()
                cloud = account
                dictation.setBackend(.cloud)
            case .checking:
                reachable = nil
                guard let cloud else { break }
                try await CloudClient.check(cloud)
                reachable = true
            }
        } catch {
            guard !Task.isCancelled else { return }
            if work == .checking { reachable = false }
            failure = error.localizedDescription
        }
        working = nil
    }

    private func importFile(_ result: Result<URL, any Error>) {
        failure = nil
        do {
            let url = try result.get()
            let scoped = url.startAccessingSecurityScopedResource()
            defer { if scoped { url.stopAccessingSecurityScopedResource() } }
            let data = try Data(contentsOf: url)
            guard data.count <= 1_048_576 else { throw CloudFailure.invalidFile }
            let (account, options) = try CloudClient.parse(data)
            try account.save()
            options.saveSpeechOptions(to: KeyboardBridge.sharedDefaults)
            cloud = account
            reachable = nil
            dictation.setBackend(.cloud)
        } catch {
            failure = (error as? CloudFailure ?? .invalidFile).localizedDescription
        }
    }

    private func remove() {
        do {
            try CloudAccount.remove()
            dictation.reconcileBackend()
            cloud = nil
            reachable = nil
        } catch { failure = error.localizedDescription }
    }

    private func refresh() {
        chatGPT.refresh()
        spent = Spent(GPTUsageLedger())
        do {
            cloud = try CloudAccount.load()
        } catch { failure = error.localizedDescription }
    }
}

/// GPT's spending as the Speech page shows it: today and the last seven days, and the last
/// dictation's tokens and tier. Nil before the first GPT dictation.
private struct Spent: Equatable {
    let totals: String
    let last: String

    init?(_ ledger: GPTUsageLedger) {
        guard let last = ledger.requests.last else { return nil }
        let today = ledger.totals(days: 1)
        let week = ledger.totals(days: 7)
        let tokens = { (count: Int) in count.formatted(.number.notation(.compactName)) }
        totals = VoiceBuddyText.value(
            "Today \(tokens(today.tokens)) tokens\n7 days \(tokens(week.tokens)) tokens",
            "今天 \(tokens(today.tokens)) token\n7 天 \(tokens(week.tokens)) token"
        )
        let tier = last.fast ? GPTServiceTier.fast.title : GPTServiceTier.standard.title
        self.last = VoiceBuddyText.value(
            "Last dictation: \(last.total.formatted()) tokens · \(tier)",
            "上次听写：\(last.total.formatted()) token · \(tier)"
        )
    }
}
