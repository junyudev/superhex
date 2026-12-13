import SwiftUI

/// Asks to save, change or remove one Buddy rule. The app shows it inside a card; the
/// keyboard (`compact`) shows it in place of its keys, on the keyboard's own glass, so its
/// colours follow the field's light or dark keyboard.
struct BuddyReviewCard: View {
    let change: BuddyChange
    var compact = false
    var onFinish: () -> Void = {}
    @State private var failure: String?
    @Environment(\.colorScheme) private var colorScheme

    private enum Kind { case add, replace, remove }

    private var kind: Kind {
        guard change.replacement != nil else { return .remove }
        return change.previous == nil ? .add : .replace
    }

    private var title: String {
        switch kind {
        case .add: VoiceBuddyText.value("New rule", "新规则")
        case .replace: VoiceBuddyText.value("Change rule", "修改规则")
        case .remove: VoiceBuddyText.value("Remove rule", "删除规则")
        }
    }

    private var action: String {
        switch kind {
        case .add: VoiceBuddyText.value("Save", "保存")
        case .replace: VoiceBuddyText.value("Replace", "替换")
        case .remove: VoiceBuddyText.value("Remove", "删除")
        }
    }

    private var isDark: Bool { colorScheme == .dark }
    private var ink: Color { isDark ? HexTheme.textBase : Color(red: 0x14 / 255.0, green: 0x16 / 255.0, blue: 0x1B / 255.0) }
    private var muted: Color { isDark ? HexTheme.textMuted : Color(red: 0x4E / 255.0, green: 0x54 / 255.0, blue: 0x61 / 255.0) }
    private var subtleFill: Color { isDark ? Color.white.opacity(0.09) : Color.black.opacity(0.07) }

    var body: some View {
        VStack(alignment: .leading, spacing: compact ? 6 : 10) {
            header
            if compact {
                ScrollView { rule }.scrollBounceBehavior(.basedOnSize)
            } else {
                rule
            }
            if let failure {
                Text(failure)
                    .font(.footnote)
                    .foregroundStyle(HexTheme.danger)
                    .lineLimit(2)
            }
            buttons.padding(.top, compact ? 2 : 6)
        }
        .padding(.horizontal, compact ? 12 : 16)
        .padding(.top, compact ? 10 : 14)
        .padding(.bottom, compact ? 6 : 16)
        .frame(maxWidth: .infinity, maxHeight: compact ? .infinity : nil, alignment: .topLeading)
    }

    private var header: some View {
        HStack(spacing: 6) {
            HexMarkView(size: compact ? 15 : 17, color: muted)
            Text(title)
                .font(.system(size: compact ? 13 : 14, weight: .medium))
                .foregroundStyle(muted)
        }
        .accessibilityElement(children: .combine)
        .accessibilityAddTraits(.isHeader)
    }

    /// The rule as it would be saved; a change also shows the one it replaces, struck through
    /// (one line in the keyboard, where the new rule needs the room).
    private var rule: some View {
        VStack(alignment: .leading, spacing: 4) {
            if kind == .replace, let previous = change.previous {
                Text(previous)
                    .font(compact ? .system(size: 13) : .subheadline)
                    .strikethrough(color: muted)
                    .foregroundStyle(muted)
                    .lineLimit(compact ? 1 : nil)
                    .accessibilityLabel(VoiceBuddyText.value("Replaces: ", "替换：") + previous)
            }
            Text(change.replacement ?? change.previous ?? "")
                .font(compact ? .system(size: 15) : .body)
                .foregroundStyle(ink)
                .lineSpacing(2)
        }
        .fixedSize(horizontal: false, vertical: true)
        .frame(maxWidth: .infinity, alignment: .leading)
    }

    private var buttons: some View {
        HStack(spacing: 8) {
            Button {
                BuddySettings().dismiss(change)
                onFinish()
            } label: {
                capsule(VoiceBuddyText.value("Cancel", "取消"), weight: .medium, fill: subtleFill, text: ink)
            }
            Button(role: kind == .remove ? .destructive : nil) {
                do {
                    try BuddySettings().confirm(change)
                    onFinish()
                } catch {
                    failure = error.localizedDescription
                }
            } label: {
                kind == .remove
                    ? capsule(action, weight: .semibold, fill: HexTheme.danger, text: .white)
                    : capsule(action, weight: .semibold, fill: ink, text: isDark ? HexTheme.textContrast : .white)
            }
        }
        .buttonStyle(.plain)
    }

    private func capsule(_ title: String, weight: Font.Weight, fill: Color, text: Color) -> some View {
        Text(title)
            .font(.system(size: compact ? 15 : 16, weight: weight))
            .foregroundStyle(text)
            .frame(maxWidth: .infinity, minHeight: compact ? 40 : 44)
            .background(fill, in: Capsule())
            .contentShape(Capsule())
    }
}
