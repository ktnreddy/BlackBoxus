import SwiftUI

private func deviceName(_ d: DeviceView) -> String {
    if d.readOnly { return "Trusted contact (read-only)" }
    let parts = d.label.components(separatedBy: " · ")
    return parts.count > 1 ? parts[0] : (parts.first.flatMap { $0.isEmpty ? nil : $0 } ?? "An older BlackBoxus app")
}

private func lastUsed(_ ms: Int64) -> String {
    let hours = Int((Date().timeIntervalSince1970 * 1000 - Double(ms)) / 3_600_000)
    if hours < 1 { return "Active in the last hour" }
    if hours < 24 { return "Used \(hours) \(hours == 1 ? "hour" : "hours") ago" }
    let days = hours / 24
    if days < 14 { return "Used \(days) \(days == 1 ? "day" : "days") ago" }
    return "Last used \(Dates.day(ms))"
}

/// Settings › Signed-in devices.
struct DevicesScreen: View {
    @EnvironmentObject private var store: VaultStore
    @State private var devices: [DeviceView]? = Preview.devices
    @State private var error = ""
    @State private var busy = false

    var body: some View {
        List {
            Text("Where your account is signed in. Sign out anything you don't recognise, then change your master password.")
                .foregroundStyle(Color.bbSoft).listRowBackground(Color.clear)
            ErrorText(text: error).listRowBackground(Color.clear)
            if let devices {
                Section {
                    ForEach(devices) { d in
                        HStack(spacing: 14) {
                            Image(systemName: d.readOnly ? "person.2" : d.current ? "iphone" : "desktopcomputer")
                                .foregroundStyle(d.current ? Color.bbAccent : Color.bbMuted).frame(width: 32)
                            VStack(alignment: .leading, spacing: 2) {
                                Text(deviceName(d)).font(.body.weight(.medium))
                                Text(d.current ? "This \(Device.name) · active now" : lastUsed(d.lastUsedMs)).font(.footnote).foregroundStyle(Color.bbMuted)
                                Text("Signed in \(Dates.day(d.signedInMs))").font(.footnote).foregroundStyle(Color.bbMuted)
                            }
                        }
                        .swipeActions {
                            if !d.current {
                                Button("Sign out", role: .destructive) { signOut(d.id) }
                            }
                        }
                    }
                } footer: {
                    if devices.count > 1 { Text("Swipe left on a device to sign it out.") }
                }
                .listRowBackground(Color.bbPanel)
                if devices.filter({ !$0.current }).count > 1 {
                    Button("Sign out all other devices", role: .destructive) { signOut("others") }
                        .disabled(busy).listRowBackground(Color.bbPanel)
                }
            } else if error.isEmpty {
                ProgressView().listRowBackground(Color.clear)
            }
        }
        .listStyle(.insetGrouped)
        .bbScreen()
        .navigationTitle("Signed-in devices")
        .task { await load() }
    }

    private func load() async {
        if Preview.isOn { return }
        do { devices = try await Api.listDevices() } catch { self.error = errorMessage(error) }
    }

    private func signOut(_ id: String) {
        busy = true
        Task {
            do {
                if id == "others" {
                    let n = try await Api.signOutOtherDevices()
                    store.notify(n == 1 ? "Signed out 1 other device." : "Signed out \(n) other devices.")
                } else {
                    try await Api.signOutDevice(id)
                    store.notify("Signed out. It needs your master password to open again.")
                }
                await load()
            } catch { self.error = errorMessage(error) }
            busy = false
        }
    }
}

/// Settings › Shared links.
struct LinksScreen: View {
    @EnvironmentObject private var store: VaultStore
    @State private var links: [ShareLinkView]?
    @State private var error = ""

    var body: some View {
        List {
            Text("Links you made that still work. What they hold and their keys aren't kept, so they're listed by date.")
                .foregroundStyle(Color.bbSoft).listRowBackground(Color.clear)
            ErrorText(text: error).listRowBackground(Color.clear)
            if let links, !links.isEmpty {
                Section {
                    ForEach(links) { l in
                        VStack(alignment: .leading, spacing: 2) {
                            Text("Made \(Dates.dayTime(l.createdMs))").font(.body.weight(.medium))
                            Text("Opened \(l.views) of \(l.maxViews) · works until \(Dates.dayTime(l.expiresMs))").font(.footnote).foregroundStyle(Color.bbMuted)
                        }
                        .swipeActions { Button("Stop", role: .destructive) { stop(l.id) } }
                    }
                } footer: { Text("Swipe left on a link to stop it.") }
                .listRowBackground(Color.bbPanel)
            } else if links != nil {
                ContentUnavailableView("No share links", systemImage: "link", description: Text("Make one from an item's menu.")).listRowBackground(Color.clear)
            } else if error.isEmpty {
                ProgressView().listRowBackground(Color.clear)
            }
        }
        .listStyle(.insetGrouped)
        .bbScreen()
        .navigationTitle("Shared links")
        .task { await load() }
    }

    private func load() async {
        do { links = try await Api.listShareLinks() } catch { self.error = errorMessage(error) }
    }

    private func stop(_ id: String) {
        Task {
            do { try await Api.deleteShareLink(id); store.notify("Link stopped. It no longer opens."); await load() }
            catch { self.error = errorMessage(error) }
        }
    }
}

/// Settings › Send feedback: sent without the account's session.
struct FeedbackScreen: View {
    let onDone: () -> Void
    @EnvironmentObject private var store: VaultStore
    @State private var kind = "problem"
    @State private var message = ""
    @State private var busy = false
    @State private var error = ""
    private var length: Int { message.trimmingCharacters(in: .whitespacesAndNewlines).count }

    var body: some View {
        FormPage(title: "Send feedback",
                 lede: "Tell us what's wrong or what you'd like. It's sent with only the app's version and platform, not your account. Never include a password, your Secret Key or anything from your vaults.",
                 button: busy ? "Sending…" : "Send", busy: busy, enabled: (1...4000).contains(length)) {
            busy = true
            error = ""
            Task {
                do { try await Api.sendFeedback(kind: kind, message: message); store.notify("Thanks. Your feedback was sent."); onDone() }
                catch { self.error = errorMessage(error) }
                busy = false
            }
        } content: {
            Section {
                Picker("About", selection: $kind) {
                    Text("Something's wrong").tag("problem")
                    Text("An idea").tag("idea")
                    Text("Something else").tag("other")
                }
                TextField(kind == "problem" ? "What happened, and what did you expect?" : "Your feedback", text: $message, axis: .vertical)
                    .lineLimit(6...14)
            } footer: {
                Text("\(length) / 4000").foregroundStyle(length > 4000 ? Color.bbError : Color.bbMuted)
            }
            .listRowBackground(Color.bbPanel)
            ErrorText(text: error).listRowBackground(Color.clear)
        }
    }
}

/// Settings › Delete your account: deleted 7 days later unless signed in.
struct DeleteAccountScreen: View {
    @EnvironmentObject private var model: AppModel
    @State private var password = ""
    @State private var busy = false
    @State private var error = ""

    var body: some View {
        FormPage(title: "Delete your account",
                 lede: "Your account and every vault only you are in are deleted 7 days from now. Every device is signed out straight away; signing in again before then cancels it.",
                 button: busy ? "Deleting…" : "Delete my account in 7 days", busy: busy, enabled: !password.isEmpty, destructive: true) {
            busy = true
            error = ""
            let typed = password
            Task {
                do {
                    let after = try await Api.deleteAccount(typed)
                    password = ""
                    let day = Date(timeIntervalSince1970: Double(after) / 1000).formatted(date: .long, time: .omitted)
                    model.changed(try await Api.status(), notice: "Your account will be deleted on \(day). Signing in before then cancels it.")
                } catch {
                    self.error = errorMessage(error)
                    busy = false
                }
            }
        } content: {
            Section {
                Label("You'll leave the vaults others shared with you. If you're the only owner of a vault you've shared, make someone else an owner first. Export your vaults first if you want a copy.",
                      systemImage: "exclamationmark.triangle").foregroundStyle(Color.bbAccentSoft)
            }
            .listRowBackground(Color.bbAccent.opacity(0.1))
            Section { SecretField(title: "Master password", text: $password) }.listRowBackground(Color.bbPanel)
            ErrorText(text: error).listRowBackground(Color.clear)
        }
    }
}

private let waits = [1, 3, 7, 14, 30]
private func days(_ n: Int) -> String { n == 1 ? "1 day" : "\(n) days" }

/// The safety number to compare with someone, in person or on a call.
struct SafetyNumberView: View {
    let found: LookedUp
    var body: some View {
        VStack(alignment: .leading, spacing: 10) {
            Text(found.safetyNumber.joined(separator: " ")).font(.title3.monospaced())
            Text("Compare it in person or on a call. If it matches, nobody slipped in their own key.")
                .font(.footnote).foregroundStyle(Color.bbMuted)
        }
        .padding(.vertical, 6)
    }
}

/// Settings › Trusted contact.
struct TrustedScreen: View {
    @EnvironmentObject private var store: VaultStore
    @State private var view: EmergencyView?
    @State private var busy = false
    @State private var error = ""
    @State private var adding = false
    @State private var sharingId = ""
    @State private var found: LookedUp?
    @State private var matched = false
    @State private var waitDays = 7
    @State private var password = ""
    @State private var confirmRemove = false

    var body: some View {
        Form {
            Text("Someone who can ask for access if you lose your password or can't be reached. You get time to say no.")
                .foregroundStyle(Color.bbSoft).listRowBackground(Color.clear)
            ErrorText(text: error).listRowBackground(Color.clear)
            if let v = view {
                if let c = v.contact {
                    Section("Your trusted contact") {
                        LabeledContent("Sharing ID") { Text(c.sharingId).font(.footnote.monospaced()) }
                        LabeledContent("Waiting period", value: days(c.waitDays))
                        if c.stage == "requested" {
                            VStack(alignment: .leading, spacing: 6) {
                                Text("They asked for access").font(.headline)
                                Text("If you do nothing, they can read your vaults \(c.releaseAtMs.map { "on " + Dates.dayTime($0) } ?? "soon").")
                                    .font(.footnote).foregroundStyle(Color.bbSoft)
                                Button("Deny") { run { view = try await Api.denyEmergency(c.sharingId); store.notify("Request denied.") } }
                                    .buttonStyle(.glassProminent)
                            }
                        } else if c.stage == "released" {
                            Label("They can read your vaults now. Remove them to stop that.", systemImage: "exclamationmark.triangle")
                                .foregroundStyle(Color.bbAccentSoft)
                        }
                        Button(confirmRemove ? "Tap again to remove" : "Remove trusted contact", role: .destructive) {
                            if confirmRemove {
                                run { view = try await Api.removeTrustedContact(); confirmRemove = false; store.notify("Trusted contact removed.") }
                            } else { confirmRemove = true }
                        }
                    }
                    .listRowBackground(Color.bbPanel)
                } else if !adding {
                    Section {
                        Text("You haven't named a trusted contact.").foregroundStyle(Color.bbSoft)
                        Button("Name a trusted contact") { adding = true }
                    }
                    .listRowBackground(Color.bbPanel)
                } else if let f = found {
                    Section("Check the safety number with them") {
                        SafetyNumberView(found: f)
                        HStack {
                            Button("Doesn't match") { found = nil; sharingId = "" }.buttonStyle(.glass)
                            Spacer()
                            Button(matched ? "Matched" : "It matches") { matched = true }.buttonStyle(.glassProminent)
                        }
                    }
                    .listRowBackground(Color.bbPanel)
                    Section {
                        Picker("Waiting period", selection: $waitDays) { ForEach(waits, id: \.self) { Text(days($0)).tag($0) } }
                        SecretField(title: "Master password, to confirm", text: $password)
                        Button("Save trusted contact") {
                            let typed = password
                            password = ""
                            run {
                                view = try await Api.setTrustedContact(f.sharingId, waitDays: waitDays, password: typed)
                                adding = false; sharingId = ""; found = nil; matched = false
                                store.notify("Trusted contact saved.")
                            }
                        }
                        .disabled(busy || !matched || password.isEmpty)
                    }
                    .listRowBackground(Color.bbPanel)
                } else {
                    Section {
                        TextField("Their sharing ID", text: $sharingId).font(.body.monospaced())
                            .textInputAutocapitalization(.never).autocorrectionDisabled()
                        Button("Look up") { run { found = try await Api.lookUpContact(sharingId.trimmingCharacters(in: .whitespaces)); matched = false } }
                            .disabled(busy || sharingId.trimmingCharacters(in: .whitespaces).isEmpty)
                    } footer: { Text("They'll find it in their BlackBoxus Settings.") }
                    .listRowBackground(Color.bbPanel)
                }
                if !v.received.isEmpty {
                    Section("People who trust you") {
                        ForEach(v.received, id: \.sharingId) { g in
                            HStack {
                                VStack(alignment: .leading, spacing: 2) {
                                    Text(g.sharingId).font(.footnote.monospaced())
                                    Text(g.stage == "idle" ? "You can ask for access. They have \(days(g.waitDays)) to say no."
                                         : g.stage == "requested" ? "Asked. Opens \(g.releaseAtMs.map(Dates.dayTime) ?? "soon")."
                                         : "Open it on your computer.")
                                        .font(.footnote).foregroundStyle(Color.bbMuted)
                                }
                                Spacer()
                                if g.stage == "idle" {
                                    Button("Ask") { run { view = try await Api.requestEmergency(g.sharingId) } }.buttonStyle(.glass)
                                }
                            }
                        }
                    }
                    .listRowBackground(Color.bbPanel)
                }
            } else if error.isEmpty {
                ProgressView().listRowBackground(Color.clear)
            }
        }
        .bbScreen()
        .disabled(busy)
        .navigationTitle("Trusted contact")
        .task {
            do { view = try await Api.emergencyStatus() } catch { self.error = errorMessage(error) }
        }
    }

    private func run(_ task: @escaping () async throws -> Void) {
        busy = true
        error = ""
        Task {
            do { try await task() } catch { self.error = errorMessage(error) }
            busy = false
        }
    }
}
