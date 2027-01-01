import SwiftUI

private enum Kind: String, CaseIterable, Identifiable {
    case leaked, reused, weak, due, twoStep, insecure, cards
    /// Listed only when there are some.
    var onlyWhenAny: Bool { self == .due || self == .insecure || self == .cards }
    var id: String { rawValue }
    var title: String {
        switch self {
        case .leaked: "Leaked passwords"
        case .reused: "Reused passwords"
        case .weak: "Weak passwords"
        case .due: "Due for a change"
        case .twoStep: "Two-step login available"
        case .insecure: "Websites without https"
        case .cards: "Running out"
        }
    }
    var icon: String {
        switch self {
        case .leaked: "alert"
        case .reused: "repeat"
        case .weak: "lock-open"
        case .due: "clock"
        case .twoStep: "phone"
        case .insecure: "link"
        case .cards: "card"
        }
    }
    var color: Color { self == .leaked ? .bbError : self == .twoStep ? .bbSoft : .bbAccentSoft }
    func has(_ f: Finding) -> Bool {
        switch self {
        case .leaked: f.leaked != nil
        case .reused: f.reused > 0
        case .due: f.due != nil
        case .weak: f.weak
        case .twoStep, .insecure, .cards: false
        }
    }
}

/// A score, the kinds of problem, and each kind's logins to fix
/// (`SecurityTab.svelte`).
struct SecurityTab: View {
    let goEdit: (_ vault: String, _ item: String) -> Void
    @EnvironmentObject private var store: VaultStore
    /// The score as drawn: it climbs to the real one when it arrives.
    @State private var drawnScore = 0.0
    @Environment(\.accessibilityReduceMotion) private var reduceMotion
    @State private var health: Health? = Preview.health
    @State private var checking = false
    @State private var error = ""
    @State private var checkedAt: Date?

    private func count(_ k: Kind) -> Int {
        guard let h = health else { return 0 }
        return switch k {
        case .twoStep: h.twoStep.count
        case .insecure: h.insecure.count
        case .cards: h.cards.count
        default: h.findings.filter(k.has).count
        }
    }

    var body: some View {
        NavigationStack {
            List {
                Section { summary }.listRowBackground(Color.bbPanel)
                if !error.isEmpty { ErrorText(text: error).listRowBackground(Color.clear) }
                Section {
                    ForEach(Kind.allCases.filter { !$0.onlyWhenAny || count($0) > 0 }) { k in
                        let n = count(k)
                        NavigationLink(value: k) {
                            HStack(spacing: 14) {
                                Image(k.icon).foregroundStyle(k.color)
                                    .frame(width: 40, height: 40).background(k.color.opacity(0.14), in: .rect(cornerRadius: 12))
                                VStack(alignment: .leading, spacing: 2) {
                                    Text(k.title).font(.body.weight(.medium))
                                    Text(desc(k, n)).font(.footnote).foregroundStyle(Color.bbMuted)
                                }
                                Spacer()
                                Text("\(n)").font(.subheadline.weight(.semibold)).monospacedDigit()
                                    .padding(.horizontal, 9).frame(minWidth: 28, minHeight: 28)
                                    .background((n == 0 ? Color.bbPanel2 : k.color.opacity(0.18)), in: .capsule)
                                    .foregroundStyle(n == 0 ? Color.bbSoft : k.color)
                            }
                        }
                        .disabled(n == 0)
                    }
                }
                .listRowBackground(Color.bbPanel)
                if let worst = health?.findings.first(where: { $0.leaked != nil }) {
                    Section {
                        HStack(spacing: 12) {
                            LetterBadge(name: worst.title)
                            VStack(alignment: .leading) {
                                Text(worst.title).font(.body.weight(.medium))
                                Text("Found in a data breach").font(.footnote).foregroundStyle(Color.bbError)
                            }
                        }
                        Button("Change this password") { goEdit(worst.vault, worst.item) }
                            .buttonStyle(.glassProminent).frame(maxWidth: .infinity)
                    }
                    .listRowBackground(Color.bbAccent.opacity(0.1))
                }
                Text("Leak checks use Have I Been Pwned. Only the first 5 characters of a one-way scrambled copy of each password leave your \(Device.name), never the password.")
                    .font(.footnote).foregroundStyle(Color.bbMuted).listRowBackground(Color.clear)
            }
            .listStyle(.insetGrouped)
            .bbScreen()
            .navigationTitle("Security")
            .refreshable { await check() }
            .navigationDestination(for: Kind.self) { k in list(k) }
            .task(id: store.vaults) { await check() }
        }
    }

    private var summary: some View {
        let h = health
        let problems = h?.findings.filter { $0.weak || $0.reused > 0 || $0.leaked != nil || $0.overdue }.count ?? 0
        let verdict: String = {
            guard let h else { return checking ? "Checking…" : "" }
            if h.logins == 0 { return "Nothing to check yet" }
            return h.score >= 90 ? "Looking good" : h.score >= 60 ? "Good, with a few fixes" : "Needs attention"
        }()
        return HStack(spacing: 20) {
            ZStack {
                Circle().stroke(Color.bbLine, lineWidth: 8)
                Circle().trim(from: 0, to: drawnScore / 100)
                    .stroke(scoreColour(h?.score ?? 0), style: StrokeStyle(lineWidth: 8, lineCap: .round)).rotationEffect(.degrees(-90))
                // No logins yet: nothing to score, rather than a perfect 100.
                Text(h == nil || h?.logins == 0 ? "–" : "\(Int(drawnScore))").font(.title.weight(.medium)).monospacedDigit()
                    .contentTransition(.numericText(value: drawnScore))
            }
            .task(id: h?.score) {
                let target = h?.logins == 0 ? 0 : Double(h?.score ?? 0)
                if reduceMotion { drawnScore = target; return }
                drawnScore = 0
                try? await Task.sleep(for: .milliseconds(150))
                withAnimation(.easeOut(duration: 0.9)) { drawnScore = target }
            }
            .frame(width: 88, height: 88)
            .accessibilityElement().accessibilityLabel("Score \(h?.score ?? 0) out of 100")
            VStack(alignment: .leading, spacing: 4) {
                Text(verdict).font(.headline)
                if let h {
                    let tail = checking ? " Checking for leaks…" : checkedAt.map { " Checked today, \($0.formatted(date: .omitted, time: .shortened))." } ?? ""
                    Text(h.logins == 0 ? "Logins you add are checked here." : "\(problems) of \(h.logins) logins need attention.\(tail)")
                        .font(.subheadline).foregroundStyle(Color.bbMuted)
                }
            }
        }
        .padding(.vertical, 8)
    }

    private func desc(_ k: Kind, _ n: Int) -> String {
        switch k {
        case .leaked: health.map { $0.leaksChecked } == false ? "Not checked yet" : "Seen in known data breaches"
        case .reused: n == 0 ? "Every login has its own" : "Same password on \(n) sites"
        case .twoStep: "Sites where you can add a one-time code"
        case .due: "Change-by dates that have come or come soon"
        case .weak: "Short or easy to guess"
        case .insecure: "Others on the network can read what's sent"
        case .cards: "Cards and documents, within two months"
        }
    }

    @ViewBuilder private func list(_ k: Kind) -> some View {
        let h = health ?? Health()
        let found = h.findings.filter(k.has)
        List {
            Text(lede(k)).foregroundStyle(Color.bbSoft).listRowBackground(Color.clear)
            Section {
                if k == .twoStep {
                    ForEach(h.twoStep) { t in fixRow(t.title, t.site, "Set up") { goEdit(t.vault, t.item) } }
                } else if k == .insecure {
                    ForEach(h.insecure) { t in fixRow(t.title, t.site, "Fix") { goEdit(t.vault, t.item) } }
                } else if k == .cards {
                    ForEach(h.cards) { c in fixRow(c.title, cardText(c), "Update") { goEdit(c.vault, c.item) } }
                } else {
                    ForEach(found) { f in
                        let sub: String = switch k {
                        case .leaked: "Seen \((f.leaked ?? 0).formatted()) times in breaches"
                        case .due: f.overdue ? "Was due \(f.due ?? "")" : "Change by \(f.due ?? "")"
                        default: f.subtitle.isEmpty ? f.vaultName : f.subtitle
                        }
                        fixRow(f.title, sub, "Fix") { goEdit(f.vault, f.item) }
                    }
                }
            } header: {
                Text(heading(k, h, found.count))
            } footer: {
                Text(note(k))
            }
            .listRowBackground(Color.bbPanel)
        }
        .listStyle(.insetGrouped)
        .bbScreen()
        .navigationTitle(k.title)
    }

    /// "Expired in Nov 2026" or "Expires at the end of Jan 2027".
    private func cardText(_ c: CardDue) -> String {
        if let day = c.date { return c.expired ? "Ran out on \(day)" : "Runs out on \(day)" }
        let parts = c.month.split(separator: "-").compactMap { Int($0) }
        guard parts.count == 2, let date = Calendar.current.date(from: DateComponents(year: parts[0], month: parts[1])) else { return "" }
        let month = date.formatted(.dateTime.month(.abbreviated).year())
        return c.expired ? "Expired in \(month)" : "Expires at the end of \(month)"
    }

    private func heading(_ k: Kind, _ h: Health, _ found: Int) -> String {
        switch k {
        case .twoStep: "\(h.twoStep.count) \(h.twoStep.count == 1 ? "site" : "sites")"
        case .insecure: "\(h.insecure.count) \(h.insecure.count == 1 ? "site" : "sites")"
        case .cards: "\(h.cards.count) \(h.cards.count == 1 ? "item" : "items")"
        case .reused: "These \(found) share passwords"
        default: "\(found) to fix"
        }
    }

    private func note(_ k: Kind) -> String {
        switch k {
        case .twoStep: "Set up opens the login for editing. Add one-time code, then paste the setup key the site shows."
        case .insecure: "Fix opens the login for editing. Change http to https in its website."
        case .cards: "Update opens it for editing. Type the new details, or delete it if you no longer use it."
        default: "Fix opens the login for editing. Change the password on the website first, then save the new one here."
        }
    }

    private func lede(_ k: Kind) -> String {
        switch k {
        case .twoStep: "These sites can ask for a one-time code as well as your password, so a stolen password alone isn't enough. Turn it on in the site's security settings, then add the setup key here."
        case .reused: "If one of these sites is breached, attackers will try the same password on the others. Give each one its own."
        case .leaked: "These passwords are in lists attackers use. Change them first."
        case .due: "You asked to change these passwords by a date that has come, or comes within 30 days."
        case .weak: "These are short or easy to guess. A generated password is much stronger."
        case .insecure: "These websites are saved with http, so others on the network can read a password sent to them. If the site works with https, change the address."
        case .cards: "These have run out, or will within two months."
        }
    }

    private func fixRow(_ title: String, _ sub: String, _ action: String, _ go: @escaping () -> Void) -> some View {
        HStack(spacing: 14) {
            LetterBadge(name: title)
            VStack(alignment: .leading, spacing: 2) {
                Text(title).font(.body.weight(.medium)).lineLimit(1)
                Text(sub).font(.footnote).foregroundStyle(Color.bbMuted).lineLimit(1)
            }
            Spacer()
            Button(action, action: go).buttonStyle(.glass)
        }
    }

    /// A quick check on this device first, then the leak check, which asks
    /// Have I Been Pwned with only a 5-character hash prefix per password.
    private func check() async {
        if Preview.isOn || checking { return }
        checking = true
        error = ""
        do {
            health = try await Api.passwordHealth(checkLeaks: false)
            checkedAt = Date()
            health = try await Api.passwordHealth(checkLeaks: true)
            checkedAt = Date()
        } catch { self.error = errorMessage(error) }
        checking = false
    }
}

/// The score ring's colour.
func scoreColour(_ score: Int) -> Color {
    // The app's orange; red only when it's poor.
    score >= 50 ? .bbAccent : .bbError
}
