import Foundation

// The shapes the Rust side answers with (app_core), read with snake_case
// keys turned into camelCase. Fields the screens don't use are left out.

struct AccountView: Codable, Hashable { var email: String }

struct HelloStatus: Codable, Hashable {
    var available = false
    var enabled = false
    var needsPassword = false
    var setupNeeded = false
    var kind = "face_id"
}

/// One of the accounts on this device.
struct AccountChoice: Codable, Hashable, Identifiable {
    var id: String
    var email: String
    var active = false
}

struct AppStatus: Codable, Hashable {
    var version = ""
    var account: AccountView?
    /// Every account on this device; none is in use while one is being added.
    var accounts: [AccountChoice] = []
    var locked = true
    var offline = false
    var hello = HelloStatus()
    var deletionCancelled = false
}

struct Rating: Codable, Hashable {
    var score: Int
    var label: String
    var acceptable: Bool
    var chars: Int = 0
    var minChars: Int = 0
    var hint: String?
}

struct KitView: Codable, Hashable {
    var email: String
    var server: String = ""
    var secretKey: String
    var recoveryKey: String?
}

struct Created: Codable { var status: AppStatus; var kit: KitView }

struct VaultSummary: Codable, Hashable, Identifiable {
    var id: String
    var name: String
    var items = 0
    var writable = false
    var owner = false
    /// This account created it, rather than being made an owner later.
    var mine = false
    var shared = false
    var newer = 0
}

/// What moving items did: how many went, and how many stayed for their files.
struct Moved: Codable, Hashable {
    var moved = 0
    var withFiles = 0
}

struct ItemSummary: Codable, Hashable, Identifiable {
    var id: String
    var type: String
    var title: String
    var subtitle = ""
    var modifiedMs: Int64 = 0
    var hasCode = false
    var attachments = 0
    var site: String?
    /// The name of the site's logo, if there's one (SiteLogos.swift).
    var logo: String?
    var pending: String?
    var favorite = false
    var tags: [String] = []
    var expires: String?
    var trashedMs: Int64?
    var archivedMs: Int64?
}

/// A site's logo as the core draws it (crates/app-core/src/logos.rs): a
/// square PNG, base64, and its tile, "light" (white), "dark", or "full"
/// (the logo fills the tile).
struct SiteLogo: Codable, Hashable {
    var png: String
    var tile: String
    /// For a "full" logo, its edge colour ("#e50914"), behind it.
    var fill: String?
}

struct FieldView: Codable, Hashable {
    var kind: String
    var label = ""
    var value: String?
    var concealed = false
}

struct AttachmentView: Codable, Hashable { var name: String; var size: Int64 = 0 }

/// What a field held before it was changed or removed.
struct OldValue: Codable, Hashable {
    var atMs: Int64
    var kind: String
    var label = ""
    var value: String?
    var concealed = false
}

struct ItemView: Codable, Hashable, Identifiable {
    var id: String
    var type: String
    var title: String
    /// The name of the site's logo, if there's one (SiteLogos.swift).
    var logo: String?
    var fields: [FieldView] = []
    var createdMs: Int64 = 0
    var modifiedMs: Int64 = 0
    var favorite = false
    var tags: [String] = []
    var expires: String?
    var trashedMs: Int64?
    var archivedMs: Int64?
    var history: [OldValue] = []
    var attachments: [AttachmentView] = []
}

struct TotpCode: Codable, Hashable { var code: String; var period = 30; var remaining = 0 }
struct Generated: Codable, Hashable {
    var password: String
    var bits = 0
    var label = ""
    /// Made to fit the site's own rules.
    var fitsSite = false
}

/// An attached picture, only ever in memory.
struct Picture: Codable, Hashable {
    var name: String
    /// Standard Base64.
    var data: String
}

struct GrantView: Codable, Hashable {
    var sharingId: String
    var waitDays = 0
    var stage = ""
    var releaseAtMs: Int64?
}

struct Synced: Codable, Hashable {
    var vaults: [VaultSummary] = []
    var offline = false
    var unknownKeys = false
    var emergencyRequest: GrantView?
    var waiting = 0
    var conflicts = 0
    /// Vaults that couldn't be checked, so are missing or out of date here.
    var unchecked = 0
    /// Vaults others share with this account, not accepted yet.
    var offers: [VaultOffer] = []
}

/// A vault someone shares with this account, to accept or decline.
struct VaultOffer: Codable, Hashable, Identifiable {
    var vault: String
    /// The name they gave it.
    var name: String
    /// The sharing ID of who shared it.
    var from: String
    var role: String
    var items = 0
    /// How many others are in it.
    var people = 1
    var id: String { vault }
}

struct VersionField: Codable, Hashable {
    var index: Int
    var kind: String
    var label = ""
    var value: String?
    var concealed = false
}

struct Version: Codable, Hashable { var deleted = false; var changedMs: Int64 = 0; var fields: [VersionField] = [] }

struct ConflictView: Codable, Hashable, Identifiable {
    var vault: String
    var item: String
    var title = ""
    var mine = Version()
    var theirs = Version()
    var id: String { vault + item }
}

struct PendingView: Codable { var waiting = 0; var conflicts: [ConflictView] = [] }
struct Settings: Codable { var autoLockMinutes = 10 }

struct Finding: Codable, Hashable, Identifiable {
    var vault: String
    var vaultName = ""
    var item: String
    var title: String
    var subtitle = ""
    var weak = false
    var reused = 0
    var leaked: Int64?
    var due: String?
    var overdue = false
    var id: String { vault + item }
}

/// Advice about a login's website: it offers one-time codes the login
/// doesn't have yet, or it is saved without https.
struct SiteAdvice: Codable, Hashable, Identifiable {
    var vault: String
    var item: String
    var title: String
    var site = ""
    var id: String { vault + item }
}

/// A card that has expired or soon will.
struct CardDue: Codable, Hashable, Identifiable {
    var vault: String
    var item: String
    var title: String
    /// The last month it works, YYYY-MM.
    var month = ""
    /// The day it runs out, for anything but a card.
    var date: String?
    var expired = false
    var id: String { vault + item }
}

struct Health: Codable, Hashable {
    var logins = 0
    var findings: [Finding] = []
    var leaksChecked = false
    var score = 0
    var twoStep: [SiteAdvice] = []
    var insecure: [SiteAdvice] = []
    var cards: [CardDue] = []
}

struct DeviceView: Codable, Hashable, Identifiable {
    var id: String
    var label = ""
    var signedInMs: Int64 = 0
    var lastUsedMs: Int64 = 0
    var current = false
    var readOnly = false
}

struct ShareLinkView: Codable, Hashable, Identifiable {
    var id: String
    var createdMs: Int64 = 0
    var expiresMs: Int64 = 0
    var views = 0
    var maxViews = 0
}

struct LookedUp: Codable, Hashable { var sharingId: String; var safetyNumber: [String] = [] }
struct EmergencyView: Codable, Hashable { var contact: GrantView?; var received: [GrantView] = [] }
struct MemberView: Codable, Hashable, Identifiable {
    var sharingId: String
    var role = "viewer"
    var you = false
    var id: String { sharingId }
}
struct NewVault: Codable { var id: String; var vaults: [VaultSummary] = [] }
struct LinkMade: Codable, Hashable { var url: String; var expiresMs: Int64 = 0; var maxViews = 1 }

struct ImportPreview: Codable, Hashable {
    var source = ""
    var logins = 0
    var notes = 0
    var others = 0
    var skipped = 0
    var folders = 0
}

struct ImportChosen: Codable {
    var fileName = ""
    var preview = ImportPreview()
    var needsPassword = false
    var passwordFor = ""
}

struct ImportProgress: Codable, Hashable {
    var running = false
    var done = 0
    var total = 0
    var waitingSeconds: Int64?
    var error: String?
    var finished = false
}

struct ExportDone: Codable { var vaults = 0; var items = 0; var leftOut = 0 }
struct UpdateOffer: Codable { var version: String; var name = ""; var size: Int64 = 0 }

/// A field as typed into the edit form.
struct FieldInput { var kind: String; var label = ""; var value: String }

/// A login the AutoFill extension may offer (crates/app-core/src/autofill.rs).
struct AutofillLogin: Codable, Hashable, Identifiable {
    var vault: String
    var vaultName: String?
    var item: String
    var title: String
    var username = ""
    var site: String?
    var logo: String?
    var hasCode = false
    var id: String { vault + "/" + item }
}

/// A login iOS may suggest above the keyboard: its sites and username.
struct AutofillIdentity: Codable, Hashable {
    var vault: String
    var item: String
    var username = ""
    var sites: [String] = []
    var hasPassword = false
    var hasCode = false
    /// The passkey the login holds, for iOS's list: no key, only IDs.
    var passkey: PasskeyIdentity?
}

/// A passkey as iOS's suggestion list holds it (base64url IDs).
struct PasskeyIdentity: Codable, Hashable {
    var rpId: String
    var userName: String
    var credentialId: String
    var userHandle: String
}

/// A passkey that may sign a site's sign-in request.
struct PasskeyChoice: Codable, Hashable, Identifiable {
    var vault: String
    var vaultName: String?
    var item: String
    var title: String
    var userName: String?
    var displayName: String?
    var logo: String?
    var id: String { vault + "/" + item }
}

/// A saved payment card, without its number or code.
struct CardChoice: Codable, Hashable, Identifiable {
    var vault: String
    var vaultName: String?
    var item: String
    var title: String
    var last4: String?
    var expiry: String?
    var id: String { vault + "/" + item }
}

/// A saved address, with a line to tell it by.
struct AddressChoice: Codable, Hashable, Identifiable {
    var vault: String
    var vaultName: String?
    var item: String
    var title: String
    var name: String?
    var line: String?
    var id: String { vault + "/" + item }
}

/// The autofill answers: each holds its value, or an error word
/// ("locked", "no_match", "not_found", "no_code").
/// `lookalike`: a site with saved logins that this page only looks like.
struct AutofillLogins: Codable { var logins: [AutofillLogin]?; var lookalike: String?; var error: String? }
struct AutofillIdentities: Codable { var identities: [AutofillIdentity]?; var error: String? }
struct AutofillFill: Codable { var username: String?; var password: String?; var error: String? }
struct AutofillCode: Codable { var code: String?; var remaining: Int?; var error: String? }
struct PasskeyList: Codable { var rpId: String?; var passkeys: [PasskeyChoice]?; var error: String? }
/// A vault something new can be saved in.
struct SaveTarget: Codable, Hashable, Identifiable { var id = ""; var name = ""; var shared = false }

/// Where something new can go, and the vault to start with
/// (crates/app-core/src/save_to.rs). With `update`, that vault has the
/// login already, and it gets the new password there.
struct SaveTo: Codable, Hashable {
    var vaults: [SaveTarget]?
    var chosen: String?
    var update: String?
    var error: String?

    var all: [SaveTarget] { vaults ?? [] }
    func target(_ id: String?) -> SaveTarget? { all.first { $0.id == id } }
}

/// A passkey made or used: `response` is the site's answer, as JSON.
struct PasskeyAnswer: Codable { var response: String?; var vaultName: String?; var error: String? }
struct SavedLogin: Codable { var saved: Bool?; var updated: Bool?; var vaultName: String?; var error: String?; var message: String? }
struct CardList: Codable { var cards: [CardChoice]?; var error: String? }
struct AddressList: Codable { var addresses: [AddressChoice]?; var error: String? }

// Account security (crates/app-core/src/api.rs).
struct TwoStepStatus: Codable, Hashable {
    var enabled = false
    var backupCodesLeft = 0
    /// Security keys, oldest first.
    var keys: [SecurityKey] = []
}
struct SecurityKey: Codable, Hashable, Identifiable { var id: String; var addedMs: Int64 }
struct TwoStepSetup: Codable, Hashable { var secret: String; var link: String }
struct SignInEntry: Codable, Hashable { var atMs: Int64; var device = ""; var outcome = "" }
struct SignInNotice: Codable, Hashable, Identifiable { var id: String; var label = ""; var signedInMs: Int64 = 0 }
struct EmailChanged: Codable { var hadRecoveryKey = false }
struct DeviceCode: Codable, Hashable { var code: String; var seconds = 300 }
struct DeviceCodeProgress: Codable, Hashable { var status: String; var email = "" }

extension Data {
    /// Base64url without padding, as WebAuthn writes IDs.
    var base64url: String {
        base64EncodedString()
            .replacingOccurrences(of: "+", with: "-")
            .replacingOccurrences(of: "/", with: "_")
            .replacingOccurrences(of: "=", with: "")
    }

    init?(base64url: String) {
        var text = base64url.replacingOccurrences(of: "-", with: "+").replacingOccurrences(of: "_", with: "/")
        while text.count % 4 != 0 { text += "=" }
        self.init(base64Encoded: text)
    }
}
