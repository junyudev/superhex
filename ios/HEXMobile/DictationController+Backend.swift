import Foundation

extension DictationController {
    /// Settings › Dictation › Speech. Keeps the local engine selection for when dictation
    /// returns to this iPhone.
    func setBackend(_ next: SpeechBackend) {
        guard !capture.isBusy, next != backend else { return }
        let settings = keyboardBridge.buddy
        settings.choose(next)
        settings.dismiss()
        backend = settings.backend
        guard !usesRemote else { return prepareRemote() }
        isModelReady = false
        prepareModel()
    }

    func prepareRemote() {
        modelPrepGeneration &+= 1
        preparationTask?.cancel()
        preparationTask = nil
        multilingualDownload.dropLoad()
        languageNotice = nil
        languageOffer = nil
        isModelReady = true
        keyboardBridge.setModelInstalled(true)
        transition(model: .ready)
        publishKeyboardSnapshot()
        resumePendingHandoffIfReady()
    }
}
