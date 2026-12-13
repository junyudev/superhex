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

    /// A cloud whose credentials are gone (removed, signed out, a restored backup) can't
    /// dictate: switch to the other cloud when it is set up, else to this iPhone.
    func reconcileBackend() {
        guard backend.isRemote, !capture.isBusy else { return }
        let cloud = (try? CloudAccount.load()) != nil
        let gpt = (try? GPTAccount.load()) != nil
        guard backend == .cloud ? !cloud : !gpt else { return }
        setBackend(cloud ? .cloud : gpt ? .gpt : .local)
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
