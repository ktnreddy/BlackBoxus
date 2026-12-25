import SwiftUI

/// Screens filled with made-up data, to take pictures of in the Simulator
/// (the Apple workflow launches the app with `-BBPreview <screen>`, and
/// `-BBData lots` or `-BBData empty` for the other data sets). Never
/// touches the Rust side, so no account or vault is involved.
enum Preview {
    static let screen: String? = argument("-BBPreview")
    static var isOn: Bool { screen != nil }

    /// "lots" (long names, hundreds of items), "empty", or the usual few.
    static let data: String = argument("-BBData") ?? "usual"
    private static var lots: Bool { data == "lots" }
    /// The long list sorted A–Z, to show its letter sections.
    static var sortByName: Bool { isOn && data == "lots" }
    private static var empty: Bool { data == "empty" }

    private static func argument(_ name: String) -> String? {
        let args = ProcessInfo.processInfo.arguments
        guard let i = args.firstIndex(of: name), i + 1 < args.count else { return nil }
        return args[i + 1]
    }

    static var email: String { lots ? "maya.alexandra.fernandes-whitfield@mail.example-company.co.uk" : "maya@example.com" }

    private static let now = Int64(Date().timeIntervalSince1970 * 1000)

    @MainActor static func setUp(_ model: AppModel) {
        var status = AppStatus(version: "1.0.0", account: AccountView(email: email), locked: false)
        status.hello = HelloStatus(available: true, enabled: true, kind: "face_id")
        switch screen {
        case "welcome", "signin": status.account = nil
        case "unlock": status.locked = true
        case "kit":
            model.kit = KitShown(kit: KitView(email: email, secretKey: "A3K7-QH2M-9PXR-T4WN-8BCD-62FG-VJ5L",
                                              recoveryKey: "BR1-7KQ2MX-P9DW4T-HJ3V8N-Q5RC2F-X8MT6W-K4PZ9D-V2HN7Q-R6JX3M-T9WC5K"),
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
        case "trash": [.bin(trash: true)]
        default: []
        }
    }
    static var settingsPath: [SettingsRoute] {
        switch screen {
        case "devices": [.signIn, .devices]
        case "account": [.account]
        case "twostep": [.signIn, .twoStep]
        case "adddevice": [.signIn, .addDevice]
        default: []
        }
    }
    static var tab: MainTab {
        switch screen {
        case "generator": .generator
        case "security": .security
        case "settings", "devices", "account", "twostep", "adddevice": .settings
        default: .vaults
        }
    }

    static var items: [ItemSummary] { lots ? manyItems : empty ? [] : fewItems }

    static let fewItems: [ItemSummary] = [
        ItemSummary(id: "1", type: "login", title: "GitHub", subtitle: "maya@example.com", modifiedMs: now, hasCode: true, logo: "github", favorite: true, tags: ["work"]),
        ItemSummary(id: "2", type: "login", title: "Gmail", subtitle: "maya@example.com", modifiedMs: now - 1000, logo: "google-gmail"),
        ItemSummary(id: "3", type: "card", title: "Visa", subtitle: "•••• 4242", modifiedMs: now - 2000),
        ItemSummary(id: "4", type: "note", title: "Wi-Fi at home", subtitle: "Secure note", modifiedMs: now - 3000, pending: "edited"),
        ItemSummary(id: "5", type: "login", title: "Bank of Example", subtitle: "maya", modifiedMs: now - 4000),
        ItemSummary(id: "6", type: "api", title: "Cloudflare token", subtitle: "API key", modifiedMs: now - 5000),
        ItemSummary(id: "t1", type: "login", title: "Old Twitter", subtitle: "maya", modifiedMs: now - 28 * 86_400_000, logo: "twitter", trashedMs: now - 26 * 86_400_000),
        ItemSummary(id: "t2", type: "note", title: "Locker code", subtitle: "Secure note", modifiedMs: now - 86_400_000, trashedMs: now - 86_400_000),
        ItemSummary(id: "a1", type: "login", title: "Yahoo Mail", subtitle: "maya@yahoo.com", modifiedMs: now - 90 * 86_400_000, logo: "yahoo", archivedMs: now - 200 * 86_400_000),
    ]

    /// 300 items: real logos and letters, every type, very long names and
    /// addresses, many tags, some not yet synced.
    static let manyItems: [ItemSummary] = {
        let brands: [(String, String?)] = [
            ("GitHub", "github"), ("Gmail", "google-gmail"), ("Google", "google"), ("Microsoft", "microsoft"),
            ("Netflix", "netflix"), ("Spotify", "spotify"), ("PayPal", "paypal"), ("Slack", "slack"),
            ("Dropbox", "dropbox"), ("Discord", "discord"), ("Reddit", "reddit"), ("Steam", "steam"),
            ("Chase", "chase"), ("LinkedIn", "linkedin"), ("Apple", "apple"), ("Figma", "figma"),
            ("Notion", "notion"), ("Cloudflare", "cloudflare"), ("X", "x"), ("WhatsApp", "whatsapp"),
            ("Bank of Example", nil), ("City Library", nil), ("Dentist portal", nil), ("Školní systém", nil),
        ]
        let longTitle = "Bank of Example — joint savings account for the house deposit and emergencies"
        let longUser = "maya.alexandra.fernandes-whitfield+passwords@mail.example-company.co.uk"
        let types = ["login", "login", "login", "login", "card", "note", "identity", "api"]
        return (0..<300).map { i in
            let (name, logo) = brands[i % brands.count]
            let type = types[i % types.count]
            let title = i % 23 == 5 ? longTitle : (i < brands.count ? name : "\(name) \(i / brands.count + 1)")
            let subtitle = switch type {
            case "card": "•••• \(4000 + i)"
            case "note": i % 2 == 0 ? "Secure note" : "Door codes, alarm PIN and the spare key's hiding place"
            case "identity": "Maya Alexandra Fernandes-Whitfield"
            case "api": "API key"
            default: i % 7 == 0 ? longUser : "maya"
            }
            return ItemSummary(
                id: "m\(i)", type: type, title: title, subtitle: subtitle, modifiedMs: now - Int64(i) * 3_600_000,
                hasCode: type == "login" && i % 3 == 0, logo: type == "login" ? logo : nil,
                pending: i % 17 == 3 ? "edited" : i % 29 == 7 ? "conflict" : nil,
                favorite: i % 11 == 0, tags: i % 5 == 0 ? ["work", "finance", "family", "travel", "shared-with-sam"] : []
            )
        }
    }()

    @MainActor static func fill(_ store: VaultStore) {
        store.vaults = lots ? [
            VaultSummary(id: "v1", name: "Personal and household accounts", items: 300, writable: true, owner: true, mine: true),
            VaultSummary(id: "v2", name: "Family", items: 42, writable: true, owner: true, mine: true, shared: true),
            VaultSummary(id: "v3", name: "Work — Acme Corporation engineering team", items: 128, writable: true, shared: true, newer: 3),
            VaultSummary(id: "v4", name: "Clients", items: 77, writable: false, shared: true),
            VaultSummary(id: "v5", name: "Grandma's accounts (power of attorney)", items: 12, writable: true, owner: true, mine: true),
            VaultSummary(id: "v6", name: "Side project", items: 9, writable: true, owner: true, mine: true),
            VaultSummary(id: "v7", name: "Old stuff to clean up", items: 230, writable: true, owner: true, mine: true),
            VaultSummary(id: "v8", name: "Travel", items: 18, writable: true, owner: true, mine: true),
        ] : empty ? [
            VaultSummary(id: "v1", name: "Personal", items: 0, writable: true, owner: true, mine: true),
        ] : [
            VaultSummary(id: "v1", name: "Personal", items: 6, writable: true, owner: true, mine: true),
            VaultSummary(id: "v2", name: "Family", items: 3, writable: true, owner: true, mine: true, shared: true),
        ]
        store.vaultId = "v1"
        store.items = items
        store.syncedAt = Date()
        store.autoLockMinutes = 1
        if screen == "offline" { store.offline = true; store.waiting = lots ? 128 : 2 }
        if screen == "offer" || screen == "offered" {
            store.offers = [VaultOffer(vault: "v9", name: "Home and bills", from: "4T7K2M-9QXWE-31RVB-HZ5ND-08CJA", role: "editor", items: 12, people: 2)]
        }
        if screen == "edit" { store.editing = EditRequest(item: item("1"), type: "login") }
    }

    static func item(_ id: String) -> ItemView? {
        if lots { return longItem(id) }
        return ItemView(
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
            history: [
                OldValue(atMs: now - 9 * 86_400_000, kind: "username", value: "maya.rao@old-mail.example"),
                OldValue(atMs: now - 40 * 86_400_000, kind: "password", concealed: true),
            ],
            attachments: [AttachmentView(name: "passport.pdf", size: 845_000)]
        )
    }

    /// An item with everything long: name, address, notes, many fields,
    /// tags, history and files.
    private static func longItem(_ id: String) -> ItemView {
        ItemView(
            id: id, type: "login", title: "Bank of Example — joint savings account for the house deposit", logo: nil,
            fields: [
                FieldView(kind: "username", value: "maya.alexandra.fernandes-whitfield+passwords@mail.example-company.co.uk"),
                FieldView(kind: "password", concealed: true),
                FieldView(kind: "url", value: "https://secure.online-banking.bank-of-example.co.uk/personal/login?region=uk&lang=en-GB"),
                FieldView(kind: "url", label: "Website", value: "https://bank-of-example.com"),
                FieldView(kind: "totp", concealed: true),
                FieldView(kind: "notes", value: "Branch: 14 High Street. Customer number 0012 3456 789. The security questions are mother's maiden name (answer in the safe), first school (the one before we moved), and favourite teacher. Call 0800 000 0000 if the card is lost; ask for the fraud team, not the general line."),
                FieldView(kind: "concealed", label: "Telephone banking PIN", concealed: true),
                FieldView(kind: "text", label: "Sort code", value: "00-00-00"),
                FieldView(kind: "text", label: "Account number", value: "12345678"),
                FieldView(kind: "text", label: "Relationship manager's direct line and email address", value: "Priya Raman · +44 20 0000 0000 · priya.raman@bank-of-example.co.uk"),
            ],
            modifiedMs: now - 3 * 86_400_000, favorite: true,
            tags: ["finance", "family", "house", "shared-with-sam", "important", "paper-copy-in-safe"],
            history: (1...12).map { OldValue(atMs: now - Int64($0) * 30 * 86_400_000, kind: "password", concealed: true) },
            attachments: [
                AttachmentView(name: "Mortgage offer letter — signed copy (final version 3).pdf", size: 4_812_000),
                AttachmentView(name: "passport.pdf", size: 845_000),
                AttachmentView(name: "IMG_20260412_183544.jpg", size: 3_200_000),
            ]
        )
    }

    static let code: TotpCode? = TotpCode(code: "492817", period: 30, remaining: 18)
    static var generated: Generated? {
        guard isOn else { return nil }
        return lots
            ? Generated(password: "maple-orbit-lantern-quiet-harbor-velvet-cinder-meadow-falcon-ripple7", bits: 131, label: "Very strong")
            : Generated(password: "maple-orbit-lantern7-quiet", bits: 58, label: "Very strong")
    }
    static var health: Health? {
        guard isOn else { return nil }
        if empty { return Health(logins: 0, findings: [], leaksChecked: true, score: 100, twoStep: []) }
        if lots {
            let names = ["Dropbox", "Gmail", "Netflix", "Bank of Example — joint savings account for the house deposit",
                         "LinkedIn", "Spotify", "City Library", "Steam", "Reddit", "PayPal", "Discord", "Old forum account from 2009"]
            return Health(
                logins: 214,
                findings: names.enumerated().map { i, n in
                    Finding(vault: "v1", vaultName: "Personal and household accounts", item: "m\(i)", title: n,
                            subtitle: i % 3 == 0 ? "maya.alexandra.fernandes-whitfield@mail.example-company.co.uk" : "maya",
                            weak: i % 2 == 1, reused: i % 3 == 1 ? 14 : 0, leaked: i % 4 == 0 ? 120_000_000 : nil,
                            due: i == 5 ? "2026-12-01" : nil, overdue: i == 5)
                },
                leaksChecked: true, score: 41,
                twoStep: ["GitHub", "Google", "Microsoft", "Dropbox", "Discord"].map {
                    SiteAdvice(vault: "v1", item: $0, title: $0, site: $0.lowercased() + ".com")
                }
            )
        }
        return Health(
            logins: 24,
            findings: [
                Finding(vault: "v1", vaultName: "Personal", item: "1", title: "Dropbox", subtitle: "maya@example.com", leaked: 3_861_000),
                Finding(vault: "v1", vaultName: "Personal", item: "2", title: "Gmail", subtitle: "maya@example.com", reused: 2),
                Finding(vault: "v1", vaultName: "Personal", item: "3", title: "Netflix", subtitle: "maya", weak: true, reused: 2),
            ],
            leaksChecked: true, score: 79,
            twoStep: [SiteAdvice(vault: "v1", item: "4", title: "GitHub", site: "github.com")],
            insecure: [SiteAdvice(vault: "v1", item: "5", title: "Book club", site: "books.example.com")],
            cards: [CardDue(vault: "v1", item: "6", title: "Travel card", month: "2027-01")]
        )
    }
    static var devices: [DeviceView]? {
        guard isOn else { return nil }
        if empty { return [DeviceView(id: "a", label: "iPhone · BlackBoxus 1.0.0", signedInMs: now, lastUsedMs: now, current: true)] }
        if lots {
            let labels = ["iPhone · BlackBoxus 1.0.0", "Windows · BlackBoxus 0.3.0", "Mac · BlackBoxus 1.0.0",
                          "Android · BlackBoxus 1.0.0", "Linux · BlackBoxus 1.0.0 (AppImage on the old ThinkPad in the garage)",
                          "Browser extension · Firefox", "iPad · BlackBoxus 1.0.0", "Windows · BlackBoxus 1.0.0 (read-only)"]
            return labels.enumerated().map { i, l in
                DeviceView(id: "d\(i)", label: l, signedInMs: now - Int64(i + 1) * 40 * 86_400_000,
                           lastUsedMs: now - Int64(i) * 9 * 86_400_000, current: i == 0, readOnly: i == 7)
            }
        }
        return [
            DeviceView(id: "a", label: "iPhone · BlackBoxus 1.0.0", signedInMs: now - 90 * 86_400_000, lastUsedMs: now, current: true),
            DeviceView(id: "b", label: "Windows · BlackBoxus 0.3.0", signedInMs: now - 30 * 86_400_000, lastUsedMs: now - 5 * 3_600_000),
        ]
    }
    static var members: [MemberView] {
        if empty { return [MemberView(sharingId: "maya-K7QH-2M9P", role: "owner", you: true)] }
        if lots {
            return [MemberView(sharingId: "maya-K7QH-2M9P", role: "owner", you: true)] +
                ["sam", "priya", "alexander-the-great", "jo", "grandma", "dev-team-bot", "li", "olusegun", "marie-claire", "tom", "eve"]
                .enumerated().map { i, n in
                    MemberView(sharingId: "\(n)-XR4W-NB8C", role: ["editor", "viewer", "owner"][i % 3])
                }
        }
        return [
            MemberView(sharingId: "maya-K7QH-2M9P", role: "owner", you: true),
            MemberView(sharingId: "sam-XR4W-NB8C", role: "editor"),
        ]
    }
    static var editValues: [String: String] {
        lots
            ? ["username": "maya.alexandra.fernandes-whitfield+passwords@mail.example-company.co.uk",
               "password": "maple-orbit-lantern-quiet-harbor-velvet-cinder-meadow-falcon-ripple7",
               "url": "https://secure.online-banking.bank-of-example.co.uk/personal/login?region=uk"]
            : ["username": "maya@example.com", "password": "quiet-harbor-velvet-7", "url": "github.com"]
    }
}
