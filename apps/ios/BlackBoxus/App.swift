import SwiftUI

@main
struct BlackBoxusApp: App {
    @Environment(\.scenePhase) private var phase
    @StateObject private var model = AppModel()
    @UIApplicationDelegateAdaptor(AppDelegate.self) private var delegate

    var body: some Scene {
        WindowGroup {
            Root()
                .environmentObject(model)
                .preferredColorScheme(.dark)
                .tint(.bbAccent)
        }
        .onChange(of: phase) { _, now in
            guard !Preview.isOn else { return }
            // The app switcher's picture shows no vault contents.
            Cover.show(now != .active)
            Task {
                // The Rust side locks or keeps the keys as "Lock after" says.
                if now == .background { await Api.appLeft() }
                if now == .active { await Api.appBack() }
            }
        }
    }
}

/// Hides the app while it isn't in use. A window of its own, above every
/// other: something laid over the main view would leave open sheets, such
/// as a form with a password in it, on show.
@MainActor
enum Cover {
    private static var windows: [UIWindow] = []

    static func show(_ on: Bool) {
        guard on else {
            windows.forEach { $0.isHidden = true }
            windows = []
            return
        }
        guard windows.isEmpty else { return }
        windows = UIApplication.shared.connectedScenes.compactMap { $0 as? UIWindowScene }.map { scene in
            let window = UIWindow(windowScene: scene)
            window.windowLevel = .alert + 1
            window.overrideUserInterfaceStyle = .dark
            window.rootViewController = UIHostingController(rootView: ZStack {
                Color.bbBackground.ignoresSafeArea()
                Logo(size: 72)
            })
            window.isHidden = false
            return window
        }
    }
}

/// The Emergency Kit on screen, held only until it's written down.
struct KitShown: Equatable {
    var kit: KitView
    var step: String?
    var again = false
}

/// Which screen the app is on, from the Rust side's status
/// (`MobileApp.svelte`).
@MainActor
final class AppModel: ObservableObject {
    @Published var status: AppStatus?
    @Published var failed: String?
    @Published var kit: KitShown?
    @Published var lockNotice = ""
    /// Offer Face ID once, right after sign-up or sign-in.
    @Published var offerFaceId = false
    @Published var offerInSignup = false
    /// Face ID was turned off because the enrolled faces changed.
    @Published var faceIdChanged = false
    /// An address sign-up found already has an account, shown on step 1.
    @Published var takenEmail: String?

    init() {
        if Preview.isOn {
            Preview.setUp(self)
            return
        }
        guard Core.start() else {
            failed = "BlackBoxus couldn't start. Close it and open it again."
            return
        }
        Task { await refresh() }
    }

    func refresh() async {
        do { status = try await Api.status() } catch { failed = errorMessage(error) }
    }

    func created(_ c: Created, step: String?) {
        kit = KitShown(kit: c.kit, step: step)
        status = c.status
    }

    func signedIn(_ s: AppStatus) {
        status = s
        offerInSignup = false
        offerFaceId = s.hello.available && !s.hello.enabled
    }

    func kitDone() {
        let step = kit?.step
        let again = kit?.again ?? false
        kit = nil
        if !again {
            offerInSignup = step != nil
            offerFaceId = (status?.hello.available ?? false) && !(status?.hello.enabled ?? true)
        }
    }

    func changed(_ s: AppStatus, notice: String? = nil) {
        // Signed out, or another account: iOS's keyboard suggestions were the
        // last one's. The next one's come once it's unlocked.
        let other = s.account != status?.account
        lockNotice = notice ?? ""
        status = s
        if other {
            faceIdChanged = false
            Task { await CredentialIdentities.clear() }
        }
    }
}

struct Root: View {
    @EnvironmentObject private var model: AppModel

    var body: some View {
        Group {
            if let failed = model.failed {
                ContentUnavailableView("BlackBoxus couldn't start", image: "alert", description: Text(failed))
            } else if let status = model.status {
                if let kit = model.kit {
                    KitScreen(shown: kit) { model.kitDone() }
                } else if status.account == nil {
                    FirstRun()
                } else if model.offerFaceId && !status.locked {
                    FaceIdOffer()
                } else if status.locked {
                    // Built again for each account, so nothing typed for one,
                    // such as a password waiting for its code, is there for
                    // the next.
                    UnlockScreen(status: status).id(status.account)
                } else {
                    MainScreen(status: status)
                }
            } else {
                Color.bbBackground.ignoresSafeArea()
            }
        }
        .animation(.smooth, value: model.status)
        .background(Color.bbBackground.ignoresSafeArea())
    }
}
