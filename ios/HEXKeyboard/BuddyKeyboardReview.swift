import SwiftUI

extension KeyboardViewController {
    /// Reuse the keyboard's normal refresh cycle for proposals made by either process. The
    /// review takes the keys' place on the keyboard's glass until it is answered or expires.
    func syncBuddyReview(visible: Bool, inset: CGFloat) {
        let current = children.compactMap { $0 as? UIHostingController<BuddyReviewCard> }.first
        let proposal = visible ? BuddySettings().pending : nil
        guard current?.rootView.change.id != proposal?.id else { return }
        current?.willMove(toParent: nil)
        current?.view.removeFromSuperview()
        current?.removeFromParent()
        coverKeysForBuddyReview(proposal != nil)
        guard let proposal else { return }
        let card = BuddyReviewCard(change: proposal, compact: true) { [weak self] in
            self?.syncBuddyReview(visible: false, inset: 0)
        }
        let host = UIHostingController(rootView: card)
        addChild(host)
        let panel = host.view!
        panel.backgroundColor = .clear
        panel.accessibilityViewIsModal = true
        panel.translatesAutoresizingMaskIntoConstraints = false
        (view as? KeyboardInputView)?.noteHexSubview(panel)
        view.addSubview(panel)
        NSLayoutConstraint.activate([
            panel.topAnchor.constraint(equalTo: view.topAnchor, constant: inset),
            panel.bottomAnchor.constraint(equalTo: view.bottomAnchor),
            panel.leadingAnchor.constraint(equalTo: view.leadingAnchor),
            panel.trailingAnchor.constraint(equalTo: view.trailingAnchor)
        ])
        host.didMove(toParent: self)
    }
}
