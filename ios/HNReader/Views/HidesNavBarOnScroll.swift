import SwiftUI
import UIKit

extension View {
    /// Hides the navigation bar when the user scrolls down the page and shows
    /// it again on a scroll up or a tap just under the status bar, like Safari
    /// on iOS.
    func hidesNavBarOnScroll() -> some View {
        modifier(HidesNavBarOnScroll())
    }
}

private struct HidesNavBarOnScroll: ViewModifier {
    // A class in @State keeps one instance for the view's lifetime; the
    // representable below fills in the navigation controller once it exists.
    @State private var bars = NavigationBars()

    func body(content: Content) -> some View {
        content
            .background(HidesBarsOnSwipe(bars: bars))
            .overlay(alignment: .top) {
                // Both pieces live in screen coordinates (ignoring the safe
                // area), so they stay put whether or not the nav bar is shown.
                GeometryReader { _ in
                    VStack(spacing: 0) {
                        // With the bar gone, content scrolls up under the
                        // status bar and the clock lands on the text. This
                        // paper strip, as tall as the window's own top inset
                        // (status bar / Dynamic Island only), backs it.
                        Theme.paper
                            .frame(height: windowTopInset)
                            .allowsHitTesting(false)
                        // The bar is gone, so give a finger something to hit.
                        // It sits under the status bar because on a device
                        // touches on the status bar itself belong to the
                        // system (tap to scroll to top) and never reach us.
                        Color.clear
                            .frame(height: 44)
                            .contentShape(Rectangle())
                            .onTapGesture { bars.reveal() }
                            .accessibilityHidden(true)
                    }
                }
                .ignoresSafeArea(edges: .top)
            }
    }
}

private var windowTopInset: CGFloat {
    UIApplication.shared.connectedScenes
        .compactMap { $0 as? UIWindowScene }
        .first?.keyWindow?.safeAreaInsets.top ?? 0
}

private final class NavigationBars {
    weak var navigationController: UINavigationController?

    func reveal() {
        navigationController?.setNavigationBarHidden(false, animated: true)
    }
}

/// SwiftUI has no modifier for this, but the `UINavigationController` behind
/// `NavigationStack` does: `hidesBarsOnSwipe`. UIKit then owns the whole
/// interaction (gesture, animation, safe-area adjustment). An earlier version
/// toggled `.toolbar(.hidden)` from scroll offsets and fell into a feedback
/// loop: hiding the bar changes the safe area, which moves the scroll
/// geometry, which toggles the bar again.
///
/// The representable is an empty view controller whose only job is to get a
/// `navigationController` reference when it joins the hierarchy.
private struct HidesBarsOnSwipe: UIViewControllerRepresentable {
    let bars: NavigationBars

    func makeUIViewController(context: Context) -> Controller { Controller(bars: bars) }
    func updateUIViewController(_ controller: Controller, context: Context) {}

    final class Controller: UIViewController, UIGestureRecognizerDelegate {
        private let bars: NavigationBars
        private var edgeBack: UIScreenEdgePanGestureRecognizer?

        init(bars: NavigationBars) {
            self.bars = bars
            super.init(nibName: nil, bundle: nil)
        }

        @available(*, unavailable)
        required init?(coder: NSCoder) { fatalError("init(coder:) is not used") }

        override func viewWillAppear(_ animated: Bool) {
            super.viewWillAppear(animated)
            guard let navigationController else { return }
            bars.navigationController = navigationController
            // A bar that hides itself is a trap for VoiceOver users, who
            // scroll with a three-finger swipe and can't see where it went.
            navigationController.hidesBarsOnSwipe = !UIAccessibility.isVoiceOverRunning
            installEdgeBack(on: navigationController)
        }

        // The navigation controller is shared with the story list. Leave the
        // flag on and its scroll view would start hiding bars too.
        override func viewWillDisappear(_ animated: Bool) {
            super.viewWillDisappear(animated)
            navigationController?.hidesBarsOnSwipe = false
            if let edgeBack { edgeBack.view?.removeGestureRecognizer(edgeBack) }
            edgeBack = nil
        }

        // UIKit's own swipe-back recognizer stays Possible and never begins
        // while the bar is hidden (measured: enabled, delegate agrees, zero
        // callbacks, yet a recognizer of ours on the same view tracks the same
        // swipe fine). So while the bar is hidden we provide our own. It only
        // begins then, which leaves the system gesture alone the rest of the
        // time. Unlike the system one it doesn't drag the page along: it pops
        // when the finger lifts.
        private func installEdgeBack(on navigationController: UINavigationController) {
            if let edgeBack { edgeBack.view?.removeGestureRecognizer(edgeBack) }
            let gesture = UIScreenEdgePanGestureRecognizer(
                target: self, action: #selector(edgeBackChanged(_:)))
            gesture.edges = .left
            gesture.delegate = self
            navigationController.view.addGestureRecognizer(gesture)
            edgeBack = gesture
        }

        @objc private func edgeBackChanged(_ gesture: UIScreenEdgePanGestureRecognizer) {
            guard gesture.state == .ended, let view = gesture.view else { return }
            let travelled = gesture.translation(in: view).x
            let velocity = gesture.velocity(in: view).x
            // A third of the screen, or a quick flick.
            if travelled > view.bounds.width / 3 || velocity > 500 {
                navigationController?.popViewController(animated: true)
            }
        }

        func gestureRecognizerShouldBegin(_ gestureRecognizer: UIGestureRecognizer) -> Bool {
            guard let navigationController else { return false }
            return navigationController.isNavigationBarHidden
                && navigationController.viewControllers.count > 1
        }
    }
}
