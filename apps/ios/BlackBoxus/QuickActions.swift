import SwiftUI
import UIKit

/// The quick actions on the app's icon (touch and hold it on the Home
/// Screen): "New password" opens the Generator, "Search" opens the list
/// ready to search. They only take effect once the app is unlocked, so they
/// never show anything before Face ID or the master password.
@MainActor
final class QuickActions: ObservableObject {
    static let shared = QuickActions()

    /// "generate" or "search", waiting for the unlocked screens.
    @Published var pending: String?

    func take(_ item: UIApplicationShortcutItem) {
        pending = item.type.components(separatedBy: ".").last
    }
}

/// Hands quick actions to [QuickActions], at launch and while running.
final class AppDelegate: NSObject, UIApplicationDelegate {
    func application(_ application: UIApplication, configurationForConnecting connecting: UISceneSession,
                     options: UIScene.ConnectionOptions) -> UISceneConfiguration {
        if let item = options.shortcutItem {
            Task { @MainActor in QuickActions.shared.take(item) }
        }
        let config = UISceneConfiguration(name: nil, sessionRole: connecting.role)
        config.delegateClass = SceneDelegate.self
        return config
    }
}

final class SceneDelegate: NSObject, UIWindowSceneDelegate {
    func windowScene(_ windowScene: UIWindowScene, performActionFor item: UIApplicationShortcutItem,
                     completionHandler: @escaping (Bool) -> Void) {
        Task { @MainActor in QuickActions.shared.take(item) }
        completionHandler(true)
    }
}
