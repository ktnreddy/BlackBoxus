import Foundation
import LocalAuthentication
import UIKit
import UniformTypeIdentifiers

/// A failure the Rust side reported: its code and the words to show.
struct CoreError: LocalizedError {
    let code: String
    let message: String
    var errorDescription: String? { message }
}

/// The words to show for any failure.
func errorMessage(_ error: Error) -> String {
    (error as? CoreError)?.message ?? "Something went wrong. Please try again."
}

/// An event from the Rust side: sync hints, the vaults locking, import progress.
struct CoreEvent {
    let name: String
    let payload: String
}

/// The shared Rust code (apps/ios/bridge). Everything that touches keys,
/// vaults or the server happens there; the screens ask for it by command.
enum Core {
    private(set) static var started = false
    private static let platform = Platform()

    /// The App Group the app shares with its AutoFill extension.
    static let appGroup = "group.io.github.ktnreddy.blackboxus"

    /// The folder for the account and the vault copies: in the App Group,
    /// so the AutoFill extension reads the same ones. A folder from before
    /// the extension, in the app's own space, is moved there once.
    static var folder: URL {
        let files = FileManager.default
        let own = files.urls(for: .applicationSupportDirectory, in: .userDomainMask)[0]
            .appendingPathComponent("BlackBoxus", isDirectory: true)
        guard let group = files.containerURL(forSecurityApplicationGroupIdentifier: appGroup) else { return own }
        let shared = group.appendingPathComponent("BlackBoxus", isDirectory: true)
        if !files.fileExists(atPath: shared.path) && files.fileExists(atPath: own.path) {
            try? files.moveItem(at: own, to: shared)
        }
        return shared
    }

    /// Starts the Rust side in the shared folder. Once per process (the
    /// app and the AutoFill extension each start their own).
    static func start() -> Bool {
        if started { return true }
        let folder = folder
        try? FileManager.default.createDirectory(at: folder, withIntermediateDirectories: true)
        // Kept out of iCloud and device backups: the vault copies are
        // sealed with keys that never leave this device.
        var values = URLResourceValues()
        values.isExcludedFromBackup = true
        var excluded = folder
        try? excluded.setResourceValues(values)
        let context = Unmanaged.passUnretained(platform).toOpaque()
        let callbacks = BBPlatform(
            context: context,
            on_event: { context, name, payload in
                guard let context, let name, let payload else { return }
                let platform = Unmanaged<Platform>.fromOpaque(context).takeUnretainedValue()
                platform.send(CoreEvent(name: String(cString: name), payload: String(cString: payload)))
            },
            copy_secret: { _, text, seconds in
                guard let text else { return false }
                let value = String(cString: text)
                let copy = {
                    // Only on this device (no Universal Clipboard), and gone
                    // after the time chosen in Settings.
                    UIPasteboard.general.setItems(
                        [[UTType.plainText.identifier: value]],
                        options: [.localOnly: true, .expirationDate: Date().addingTimeInterval(TimeInterval(seconds))]
                    )
                }
                if Thread.isMainThread { copy() } else { DispatchQueue.main.sync(execute: copy) }
                return true
            },
            biometry: { _ in
                let context = LAContext()
                var error: NSError?
                let ok = context.canEvaluatePolicy(.deviceOwnerAuthenticationWithBiometrics, error: &error)
                var flags: Int32 = context.biometryType == .touchID ? BB_TOUCH_ID : BB_FACE_ID
                if ok { flags |= BB_BIOMETRY_AVAILABLE }
                if let code = error.map({ LAError.Code(rawValue: $0.code) }),
                   code == .biometryNotEnrolled || code == .passcodeNotSet {
                    flags |= BB_BIOMETRY_SETUP_NEEDED
                }
                return flags
            }
        )
        started = folder.path.withCString { blackboxus_start($0, callbacks) }
        return started
    }

    /// Events from the Rust side, on the main thread.
    static var events: AsyncStream<CoreEvent> { platform.stream() }

    /// Runs `command` off the main thread and returns its JSON value.
    static func call(_ command: String, _ args: [String: Any?] = [:]) async throws -> Data {
        let body = try JSONSerialization.data(withJSONObject: args.mapValues { $0 ?? NSNull() })
        let text = String(decoding: body, as: UTF8.self)
        let answer: String = await Task.detached(priority: .userInitiated) {
            guard let raw = command.withCString({ c in text.withCString { a in blackboxus_invoke(c, a) } }) else {
                return #"{"error":{"code":"internal","message":"Something went wrong."}}"#
            }
            defer { blackboxus_free(raw) }
            return String(cString: raw)
        }.value
        let json = try JSONSerialization.jsonObject(with: Data(answer.utf8), options: [.fragmentsAllowed]) as? [String: Any] ?? [:]
        if let error = json["error"] as? [String: Any] {
            throw CoreError(
                code: error["code"] as? String ?? "internal",
                message: error["message"] as? String ?? "Something went wrong."
            )
        }
        return try JSONSerialization.data(withJSONObject: json["ok"] ?? NSNull(), options: [.fragmentsAllowed])
    }

    private static let decoder: JSONDecoder = {
        let d = JSONDecoder()
        d.keyDecodingStrategy = .convertFromSnakeCase
        return d
    }()

    /// Runs `command` and reads its answer as `T`.
    static func request<T: Decodable>(_ command: String, _ args: [String: Any?] = [:]) async throws -> T {
        try decoder.decode(T.self, from: try await call(command, args))
    }

    /// Runs `command`, for commands that answer nothing.
    static func perform(_ command: String, _ args: [String: Any?] = [:]) async throws {
        _ = try await call(command, args)
    }
}

/// What only iOS can do for the Rust side, and its events.
final class Platform: @unchecked Sendable {
    private let lock = NSLock()
    private var listeners: [UUID: AsyncStream<CoreEvent>.Continuation] = [:]

    func send(_ event: CoreEvent) {
        lock.lock()
        let all = Array(listeners.values)
        lock.unlock()
        DispatchQueue.main.async { all.forEach { $0.yield(event) } }
    }

    func stream() -> AsyncStream<CoreEvent> {
        AsyncStream { continuation in
            let id = UUID()
            lock.lock()
            listeners[id] = continuation
            lock.unlock()
            continuation.onTermination = { [weak self] _ in
                guard let self else { return }
                self.lock.lock()
                self.listeners[id] = nil
                self.lock.unlock()
            }
        }
    }
}

/// A file the person picked, handed to Rust as a duplicated descriptor so
/// its contents never pass through Swift.
enum Files {
    /// Opens `url` to read and returns a descriptor Rust takes over.
    static func readDescriptor(_ url: URL) throws -> Int32 {
        let scoped = url.startAccessingSecurityScopedResource()
        defer { if scoped { url.stopAccessingSecurityScopedResource() } }
        let handle = try FileHandle(forReadingFrom: url)
        defer { try? handle.close() }
        let fd = dup(handle.fileDescriptor)
        guard fd >= 0 else { throw CoreError(code: "storage", message: "That file couldn't be opened.") }
        return fd
    }

    /// A new, empty file in the app's temporary folder, and a descriptor
    /// Rust writes it through. The file is moved where the person chooses,
    /// so no copy stays behind.
    static func newTemporary(named name: String) throws -> (URL, Int32) {
        let folder = FileManager.default.temporaryDirectory.appendingPathComponent(UUID().uuidString, isDirectory: true)
        try FileManager.default.createDirectory(at: folder, withIntermediateDirectories: true)
        let url = folder.appendingPathComponent(name)
        FileManager.default.createFile(atPath: url.path, contents: nil, attributes: [.protectionKey: FileProtectionType.complete])
        let handle = try FileHandle(forWritingTo: url)
        defer { try? handle.close() }
        let fd = dup(handle.fileDescriptor)
        guard fd >= 0 else { throw CoreError(code: "storage", message: "The file couldn't be made.") }
        return (url, fd)
    }

    /// Removes a temporary file and its folder.
    static func discard(_ url: URL) {
        try? FileManager.default.removeItem(at: url.deletingLastPathComponent())
    }
}
