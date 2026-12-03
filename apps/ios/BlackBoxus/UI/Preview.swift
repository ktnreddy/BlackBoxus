import SwiftUI

/// Screens filled with made-up data, to take pictures of in the Simulator
/// (the Apple workflow launches the app with `-BBPreview <screen>`). Never
/// touches the Rust side, so no account or vault is involved.
enum Preview {
    static let screen: String? = {
        let args = ProcessInfo.processInfo.arguments
        guard let i = args.firstIndex(of: "-BBPreview"), i + 1 < args.count else { return nil }
        return args[i + 1]
    }()
    static var isOn: Bool { screen != nil }

    private static let now = Int64(Date().timeIntervalSince1970 * 1000)

    @MainActor static func setUp(_ model: AppModel) {
        var status = AppStatus(version: "1.0.0", account: AccountView(email: "maya@example.com"), locked: false)
        status.hello = HelloStatus(available: true, enabled: true, kind: "face_id")
        switch screen {
        case "welcome", "signin": status.account = nil
        case "unlock": status.locked = true
        case "kit":
            model.kit = KitShown(kit: KitView(email: "maya@example.com", secretKey: "A3K7-QH2M-9PXR-T4WN-8BCD-62FG-VJ5L",
                                              recoveryKey: "maple-orbit-lantern-quiet-harbor-velvet-cinder-meadow-falcon-ripple-summit-tundra"),
                                 step: "Step 3 of 4")
        case "faceid":
            model.offerFaceId = true
            model.offerInSignup = true
            status.hello.enabled = false
        default: break
        }
        model.status = status
    }

    static var firstRunPath: [FirstRun.Step] { screen == "signin" ? [.signIn] : [] }
    static var vaultPath: [VaultRoute] {
        switch screen {
        case "item": [.item("1")]
        case "members": [.members]
        default: []
        }
    }
    static var settingsPath: [SettingsRoute] { screen == "devices" ? [.devices] : [] }
    static var tab: MainTab {
        switch screen {
        case "generator": .generator
        case "security": .security
        case "settings", "devices": .settings
        default: .vaults
        }
    }

    static let items: [ItemSummary] = [
        ItemSummary(id: "1", type: "login", title: "GitHub", subtitle: "maya@example.com", modifiedMs: now, hasCode: true, logo: "github", favorite: true, tags: ["work"]),
        ItemSummary(id: "2", type: "login", title: "Gmail", subtitle: "maya@example.com", modifiedMs: now - 1000, logo: "google-gmail"),
        ItemSummary(id: "3", type: "card", title: "Visa", subtitle: "•••• 4242", modifiedMs: now - 2000),
        ItemSummary(id: "4", type: "note", title: "Wi-Fi at home", subtitle: "Secure note", modifiedMs: now - 3000, pending: "edited"),
        ItemSummary(id: "5", type: "login", title: "Bank of Example", subtitle: "maya", modifiedMs: now - 4000),
        ItemSummary(id: "6", type: "api", title: "Cloudflare token", subtitle: "API key", modifiedMs: now - 5000),
    ]

    @MainActor static func fill(_ store: VaultStore) {
        store.vaults = [
            VaultSummary(id: "v1", name: "Personal", items: 6, writable: true, owner: true),
            VaultSummary(id: "v2", name: "Family", items: 3, writable: true, owner: true, shared: true),
        ]
        store.vaultId = "v1"
        store.items = items
        store.syncedAt = Date()
        store.autoLockMinutes = 1
        if screen == "offline" { store.offline = true; store.waiting = 2 }
        if screen == "edit" { store.editing = EditRequest(item: item("1"), type: "login") }
    }

    static func item(_ id: String) -> ItemView? {
        ItemView(
            id: id, type: "login", title: "GitHub", logo: "github",
            fields: [
                FieldView(kind: "username", value: "maya@example.com"),
                FieldView(kind: "password", concealed: true),
                FieldView(kind: "url", value: "https://github.com/login"),
                FieldView(kind: "totp", concealed: true),
                FieldView(kind: "notes", value: "Recovery codes are in the safe."),
                FieldView(kind: "concealed", label: "PIN", concealed: true),
            ],
            modifiedMs: now - 3 * 86_400_000, favorite: true, tags: ["work", "dev"],
            passwordHistory: [now - 40 * 86_400_000],
            attachments: [AttachmentView(name: "passport.pdf", size: 845_000)]
        )
    }

    static let code: TotpCode? = TotpCode(code: "492817", period: 30, remaining: 18)
    static var generated: Generated? { isOn ? Generated(password: "maple-orbit-lantern7-quiet", bits: 58, label: "Very strong") : nil }
    static var health: Health? {
        guard isOn else { return nil }
        return Health(
            logins: 24,
            findings: [
                Finding(vault: "v1", vaultName: "Personal", item: "1", title: "Dropbox", subtitle: "maya@example.com", leaked: 3_861_000),
                Finding(vault: "v1", vaultName: "Personal", item: "2", title: "Gmail", subtitle: "maya@example.com", reused: 2),
                Finding(vault: "v1", vaultName: "Personal", item: "3", title: "Netflix", subtitle: "maya", weak: true, reused: 2),
            ],
            leaksChecked: true, score: 79,
            twoStep: [TwoStep(vault: "v1", item: "4", title: "GitHub", site: "github.com")]
        )
    }
    static var devices: [DeviceView]? {
        guard isOn else { return nil }
        return [
            DeviceView(id: "a", label: "iPhone · BlackBoxus 1.0.0", signedInMs: now - 90 * 86_400_000, lastUsedMs: now, current: true),
            DeviceView(id: "b", label: "Windows · BlackBoxus 0.3.0", signedInMs: now - 30 * 86_400_000, lastUsedMs: now - 5 * 3_600_000),
        ]
    }
    static let members = [
        MemberView(sharingId: "maya-K7QH-2M9P", role: "owner", you: true),
        MemberView(sharingId: "sam-XR4W-NB8C", role: "editor"),
    ]
    static let editValues = ["username": "maya@example.com", "password": "quiet-harbor-velvet-7", "url": "github.com"]
}
