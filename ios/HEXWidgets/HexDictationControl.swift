import AppIntents
import SwiftUI
import WidgetKit

@available(iOS 18.0, *)
struct HexDictationControl: ControlWidget {
    static let kind = "app.jyu.voicebuddy.mobile.control.dictate"

    var body: some ControlWidgetConfiguration {
        StaticControlConfiguration(kind: Self.kind) {
            ControlWidgetButton(action: ToggleHexControlIntent()) {
                Label("Dictate", systemImage: "mic.fill")
                Text("VoiceBuddy")
            }
        }
        .displayName("Dictate with VoiceBuddy")
        .description("Starts or finishes dictation and copies the text.")
    }
}
