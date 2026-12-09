import SwiftUI

/// The trash or the archive, as its own page: what's there, when it goes,
/// and restoring or deleting several at once.
struct BinScreen: View {
    let trash: Bool
    @EnvironmentObject private var store: VaultStore
    @State private var picked = Set<String>()
    @State private var editMode: EditMode = .inactive
    @State private var confirmEmpty = false
    @State private var confirmDelete = false
    @State private var working = false

    private static let day: Int64 = 86_400_000
    private var now: Int64 { Int64(Date().timeIntervalSince1970 * 1000) }
    private var selecting: Bool { editMode.isEditing }

    private var list: [ItemSummary] {
        trash
            ? store.items.filter { $0.trashedMs != nil }.sorted { ($0.trashedMs ?? 0) < ($1.trashedMs ?? 0) }
            : store.items.filter { $0.trashedMs == nil && $0.archivedMs != nil }.sorted { ($0.archivedMs ?? 0) > ($1.archivedMs ?? 0) }
    }
    private var chosen: [ItemSummary] { list.filter { picked.contains($0.id) } }

    /// Days until a trashed item is deleted for good.
    private func daysLeft(_ item: ItemSummary) -> Int {
        let gone = (item.trashedMs ?? now) + 30 * Self.day
        return max(0, Int((gone - now + Self.day - 1) / Self.day))
    }

    private func note(_ item: ItemSummary) -> String {
        if trash {
            let n = daysLeft(item)
            return n <= 0 ? "Deleted today" : n == 1 ? "Deleted tomorrow" : "Deleted in \(n) days"
        }
        let at = Date(timeIntervalSince1970: Double(item.archivedMs ?? 0) / 1000)
        return "Archived in \(at.formatted(.dateTime.month(.wide).year()))"
    }

    /// The trash, soonest gone first in its own group; the archive, newest first.
    private var groups: [(String?, [ItemSummary])] {
        guard trash else { return [(nil, list)] }
        let soon = list.filter { daysLeft($0) <= 7 }
        let later = list.filter { daysLeft($0) > 7 }
        return [("Deleted soon", soon), ("Later", later)].filter { !$0.1.isEmpty }
    }

    var body: some View {
        List(selection: $picked) {
            if !list.isEmpty && !selecting {
                Text(trash
                     ? "Deleted items wait here for 30 days, then they're gone for good on every device. Restore anything you still need."
                     : "Kept, but out of your way: archived items aren't offered for filling, shown in search or counted in password health. Nothing is deleted.")
                    .font(.footnote).foregroundStyle(Color.bbMuted)
                    .listRowBackground(Color.clear)
            }
            ForEach(groups, id: \.0) { group in
                Section {
                    ForEach(group.1) { item in
                        row(item).tag(item.id)
                    }
                } header: {
                    if let title = group.0 { Text(title) }
                }
            }
            if trash && store.writable && !list.isEmpty && !selecting {
                // Out of the way at the end, not beside Select.
                Section {
                    Button(role: .destructive) { confirmEmpty = true } label: {
                        Text("Empty trash").frame(maxWidth: .infinity)
                    }
                }
                .listRowBackground(Color.bbPanel)
            }
            if list.isEmpty {
                ContentUnavailableView {
                    Label { Text(trash ? "The trash is empty" : "Nothing archived") } icon: {
                        Image(trash ? "trash" : "archive").sized(44)
                    }
                } description: {
                    Text(trash
                         ? "Items you delete wait here for 30 days, so you can change your mind."
                         : "Archive items you want to keep but not see every day, like old accounts.")
                }
                .foregroundStyle(Color.bbMuted)
                .listRowBackground(Color.clear)
            }
        }
        .environment(\.editMode, $editMode)
        .listStyle(.insetGrouped)
        .bbScreen()
        .animation(.snappy, value: list.map(\.id))
        .navigationTitle(trash ? "Trash" : "Archive")
        .navigationBarTitleDisplayMode(.inline)
        .toolbar {
            if store.writable && !list.isEmpty {
                ToolbarItem(placement: .topBarTrailing) {
                    Button(selecting ? "Done" : "Select") {
                        withAnimation { editMode = selecting ? .inactive : .active }
                        if !selecting { picked = [] }
                    }
                }
            }
            if selecting {
                ToolbarItemGroup(placement: .bottomBar) {
                    Button(picked.count == list.count ? "Select none" : "Select all") {
                        picked = picked.count == list.count ? [] : Set(list.map(\.id))
                    }
                    Spacer()
                    if trash {
                        Button("Restore \(picked.count)") { act { await store.markMany(chosen, "restore") } }
                            .disabled(picked.isEmpty || working)
                        Button("Delete", role: .destructive) { confirmDelete = true }
                            .disabled(picked.isEmpty || working)
                    } else {
                        Button("Unarchive \(picked.count)") { act { await store.markMany(chosen, "unarchive") } }
                            .disabled(picked.isEmpty || working)
                        Button("Trash", role: .destructive) { act { await store.markMany(chosen, "trash") } }
                            .disabled(picked.isEmpty || working)
                    }
                }
            }
        }
        .confirmationDialog(list.count == 1 ? "Delete 1 item for good?" : "Delete \(list.count) items for good?",
                            isPresented: $confirmEmpty, titleVisibility: .visible) {
            Button(list.count == 1 ? "Delete 1 item" : "Delete \(list.count) items", role: .destructive) { emptyTrash() }
        } message: {
            Text("They're removed from every device and can't be restored. Restore anything you still need first.")
        }
        .confirmationDialog(picked.count == 1 ? "Delete 1 item for good?" : "Delete \(picked.count) items for good?",
                            isPresented: $confirmDelete, titleVisibility: .visible) {
            Button(picked.count == 1 ? "Delete 1 item" : "Delete \(picked.count) items", role: .destructive) {
                act { await store.deleteMany(chosen) }
            }
        } message: {
            Text("They're removed from every device and can't be restored.")
        }
    }

    @ViewBuilder private func row(_ item: ItemSummary) -> some View {
        let soon = trash && daysLeft(item) <= 7
        let content = HStack(spacing: 14) {
            LetterBadge(name: item.title, size: 40, icon: typeIcon(item.type), logo: item.logo)
            VStack(alignment: .leading, spacing: 2) {
                Text(item.title).font(.body.weight(.medium)).lineLimit(1)
                Text(note(item)).font(.footnote).foregroundStyle(soon ? Color.bbAccentSoft : Color.bbMuted)
            }
            Spacer(minLength: 4)
            if store.writable && !selecting {
                Button {
                    Task { await store.mark(item, trash ? "restore" : "unarchive") }
                } label: {
                    OutlinePill(text: trash ? "Restore" : "Unarchive")
                }
                // Borderless, so only the pill reacts, not the whole row.
                .buttonStyle(.borderless)
            }
        }
        .padding(.vertical, 2)
        if selecting {
            content.listRowBackground(Color.bbPanel)
        } else {
            // The row opens the item; the button restores. No ›, so the row
            // has one thing to tap at its edge.
            content
                .background { NavigationLink(value: VaultRoute.item(item.id)) { EmptyView() }.opacity(0) }
                .listRowBackground(Color.bbPanel)
                .swipeActions(edge: .trailing) {
                    if store.writable {
                        if trash {
                            Button(role: .destructive) { Task { await store.delete(item) } } label: { Label("Delete for good", image: "trash") }
                        } else {
                            Button(role: .destructive) { Task { await store.mark(item, "trash") } } label: { Label("Move to trash", image: "trash") }
                        }
                    }
                }
                .contextMenu { ItemActions(item: item, openLink: nil) }
        }
    }

    private func act(_ work: @escaping () async -> Void) {
        guard !working else { return }
        working = true
        Task {
            await work()
            picked = []
            working = false
            withAnimation { editMode = .inactive }
        }
    }

    private func emptyTrash() {
        guard let id = store.vault?.id else { return }
        Task {
            do {
                let n = try await Api.emptyTrash(id)
                await store.changed()
                store.notify(n == 1 ? "1 item deleted for good" : "\(n) items deleted for good")
            } catch { store.notify(errorMessage(error)) }
        }
    }
}

/// A small outlined pill, as the Android app's: white text, a thin line
/// round it, nothing filled in.
struct OutlinePill: View {
    let text: String
    var body: some View {
        Text(text)
            .font(.subheadline.weight(.medium))
            .foregroundStyle(Color.bbText)
            .padding(.horizontal, 14)
            .padding(.vertical, 7)
            .overlay(Capsule().stroke(Color.bbLine, lineWidth: 1.5))
            .contentShape(Capsule())
    }
}
