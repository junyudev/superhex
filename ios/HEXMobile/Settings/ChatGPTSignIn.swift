import SwiftUI

/// This iPhone's ChatGPT session and its device-code sign-in, for Settings › Dictation ›
/// Speech: choosing GPT signs in where it is chosen, and the GPT section signs out.
@MainActor @Observable
final class ChatGPTSignIn {
    enum Phase: Equatable {
        case idle, starting
        case code(GPTAccount.Code)
    }

    private(set) var phase = Phase.idle
    private(set) var signedIn = false
    var failure: String?
    @ObservationIgnored private var task: Task<Void, Never>?

    func refresh() {
        do {
            signedIn = try GPTAccount.load() != nil
        } catch { failure = error.localizedDescription }
    }

    /// Requests a code, waits for it to be entered on auth.openai.com, then calls `done`.
    func start(then done: @escaping @MainActor () -> Void = {}) {
        guard task == nil else { return }
        failure = nil
        phase = .starting
        task = Task {
            defer {
                task = nil
                phase = .idle
            }
            do {
                let code = try await GPTAccount.start()
                phase = .code(code)
                try await GPTAccount.finish(code)
                signedIn = true
                done()
            } catch {
                guard !Task.isCancelled else { return }
                failure = error.localizedDescription
            }
        }
    }

    func cancel() {
        task?.cancel()
    }

    func signOut() {
        do {
            try GPTAccount.disconnect()
            signedIn = false
            failure = nil
        } catch { failure = error.localizedDescription }
    }
}

/// The code to enter on auth.openai.com, while a sign-in waits for it.
struct ChatGPTCodeCard: View {
    let code: GPTAccount.Code
    let cancel: () -> Void

    var body: some View {
        SettingsCard {
            VStack(spacing: 12) {
                Text(VoiceBuddyText.value("Enter this code on auth.openai.com", "在 auth.openai.com 输入此登录码"))
                    .font(.footnote)
                    .foregroundStyle(HexTheme.textMuted)
                Text(code.value)
                    .font(.title2.monospaced())
                    .foregroundStyle(HexTheme.textBase)
                    .textSelection(.enabled)
                Button(VoiceBuddyText.value("Copy code and open ChatGPT", "复制登录码并打开 ChatGPT")) {
                    UIPasteboard.general.setItems([["public.utf8-plain-text": code.value]],
                                                  options: [.localOnly: true, .expirationDate: code.deadline])
                    KeyboardClipboardTracker().markOwnedCopy()
                    SafariSheet.present(GPTAccount.Code.verification)
                }
                .buttonStyle(.borderedProminent)
                .tint(HexTheme.success)
                Button(VoiceBuddyText.value("Cancel", "取消"), action: cancel)
                    .foregroundStyle(HexTheme.textMuted)
            }
            .frame(maxWidth: .infinity)
            .padding(16)
        }
    }
}
