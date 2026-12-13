import SwiftUI

/// Settings › Dictation › Speech › Prompts and Buddy rules: how GPT writes and what Buddy may
/// change. Choosing GPT and the ChatGPT session live on the Speech page.
struct GPTSettingsPage: View {
    let dictation: DictationController
    @AppStorage(BuddySettings.buddyKey, store: KeyboardBridge.sharedDefaults) private var buddy = true
    @State private var editing: BuddyPrompt?
    @State private var failure: String?
    @State private var rules = BuddySettings().rules
    @Environment(\.scenePhase) private var phase

    static var title: String { VoiceBuddyText.value("Prompts and Buddy rules", "提示词与 Buddy 规则") }

    var body: some View {
        SettingsPageScaffold(title: LocalizedStringKey(Self.title)) {
            SettingsCard {
                SettingsToggleRow(
                    title: BuddyPrompt.buddy.title,
                    detail: dictation.usesGPT
                        ? VoiceBuddyText.value("Includes your rules. Verbatim skips Buddy.", "已保存的规则也会发送。逐字模式跳过 Buddy。")
                        : VoiceBuddyText.value("Works when Speech is GPT.", "语音识别选 GPT 后可用。"),
                    isOn: $buddy
                )
                .disabled(!dictation.usesGPT || dictation.capture.isBusy)
            }
            if let failure { Text(failure).foregroundStyle(HexTheme.danger).font(.subheadline) }
            if dictation.usesGPT && buddy {
                ruleSection
            }
            SettingsSectionHeader(title: LocalizedStringKey(VoiceBuddyText.value("Prompts", "提示词")))
            SettingsCard {
                ForEach(BuddyPrompt.allCases) { prompt in
                    if prompt == .buddy { SettingsDivider() }
                    Button { editing = prompt } label: {
                        SettingsLinkLabel(title: prompt.title, icon: "text.alignleft")
                    }
                    .buttonStyle(.plain)
                }
            }
        }
        .sheet(item: $editing) { PromptEditor(prompt: $0) }
        .onAppear { rules = BuddySettings().rules }
        .onChange(of: phase) { _, phase in if phase == .active { rules = BuddySettings().rules } }
        .onChange(of: buddy) { _, enabled in if !enabled { BuddySettings().dismiss() } }
    }

    /// Saved rules, any pending change above them, and how to teach Buddy one: inside the card
    /// while there are none, under it after.
    @ViewBuilder
    private var ruleSection: some View {
        let hint = VoiceBuddyText.value(
            "Try “Buddy, remember to write it in English when I end with ‘in English’.”",
            "试试说「Buddy，记住，以后我用『写成英文』收尾，就把前面的话翻成地道的英文。」"
        )
        SettingsSectionHeader(title: LocalizedStringKey(BuddyPrompt.buddy.title))
        BuddyReviewPanel { rules = BuddySettings().rules }
        SettingsCard {
            if rules.isEmpty {
                Text(hint)
                    .font(.subheadline)
                    .foregroundStyle(HexTheme.textMuted)
                    .frame(maxWidth: .infinity, alignment: .leading)
                    .padding(16)
            }
            ForEach(Array(rules.enumerated()), id: \.offset) { index, rule in
                if index > 0 { SettingsDivider() }
                HStack(spacing: 8) {
                    Text(rule)
                        .font(.body)
                        .foregroundStyle(HexTheme.textBase)
                        .frame(maxWidth: .infinity, alignment: .leading)
                    Button {
                        do {
                            try BuddySettings().remove(at: index)
                            rules = BuddySettings().rules
                        } catch { failure = error.localizedDescription }
                    } label: {
                        Image(systemName: "trash")
                            .font(.subheadline)
                            .foregroundStyle(HexTheme.textMuted)
                            .frame(width: 44, height: 44)
                            .contentShape(Rectangle())
                    }
                    .buttonStyle(.plain)
                    .accessibilityLabel(VoiceBuddyText.value("Remove", "删除"))
                }
                .padding(.leading, 16).padding(.trailing, 6).padding(.vertical, 5)
            }
        }
        if !rules.isEmpty {
            Text(hint)
                .font(.footnote)
                .foregroundStyle(HexTheme.textFaint)
                .padding(.horizontal, 16)
        }
    }

}

struct BuddyReviewPanel: View {
    @AppStorage(BuddySettings.pendingKey, store: KeyboardBridge.sharedDefaults) private var data = Data()
    @Environment(\.scenePhase) private var phase
    @Environment(\.accessibilityReduceMotion) private var reduceMotion
    @State private var change: BuddyChange?
    var onFinish: () -> Void = {}

    var body: some View {
        Group {
            if let change {
                SettingsCard {
                    BuddyReviewCard(change: change) {
                        refresh()
                        onFinish()
                    }
                }
                .id(change.id)
                .transition(.opacity.combined(with: .scale(scale: 0.98)))
            }
        }
        .onChange(of: data, initial: true) { _, _ in refresh() }
        .onChange(of: phase) { _, phase in if phase == .active { refresh() } }
        .task(id: change?.id) {
            guard let proposal = change else { return }
            try? await Task.sleep(for: .seconds(max(0, proposal.expires.timeIntervalSinceNow)))
            guard !Task.isCancelled else { return }
            refresh()
        }
    }

    private func refresh() {
        let pending = BuddySettings().pending
        guard pending != change else { return }
        withAnimation(HexMotion.settleAnimation(reduceMotion: reduceMotion)) { change = pending }
    }
}

private struct PromptEditor: View {
    let prompt: BuddyPrompt
    let originalValue: String
    @State private var draft: String
    @State private var failure: String?
    @Environment(\.dismiss) private var dismiss

    init(prompt: BuddyPrompt) {
        self.prompt = prompt
        originalValue = BuddySettings().prompt(prompt)
        _draft = State(initialValue: originalValue)
    }

    var body: some View {
        NavigationStack {
            VStack(alignment: .leading) {
                TextEditor(text: $draft)
                    .font(.body.monospaced()).autocorrectionDisabled().textInputAutocapitalization(.never)
                    .scrollContentBackground(.hidden)
                if let failure { Text(failure).foregroundStyle(HexTheme.danger) }
                Button(VoiceBuddyText.value("Restore default", "恢复默认提示词")) { draft = prompt.original }
                    .disabled(draft == prompt.original)
            }
            .padding()
            .background(HexTheme.bgDeep)
            .navigationTitle(prompt.title)
            .navigationBarTitleDisplayMode(.inline)
            .toolbar {
                ToolbarItem(placement: .cancellationAction) {
                    Button(VoiceBuddyText.value("Cancel", "取消")) { dismiss() }
                }
                ToolbarItem(placement: .confirmationAction) {
                    Button(VoiceBuddyText.value("Save", "保存")) {
                        do {
                            try BuddySettings().save(prompt, draft: draft, previous: originalValue)
                            dismiss()
                        } catch { failure = error.localizedDescription }
                    }.disabled(draft == originalValue)
                }
            }
        }
    }
}
