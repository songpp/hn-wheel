import Foundation
import RustCore

/// Bridges the Keychain (Swift owns secure storage) and the Rust core (which
/// makes the API calls and only ever holds the key in memory).
@Observable
final class AISettings {
    private(set) var hasKey: Bool
    private let client: HnClient

    init(client: HnClient) {
        self.client = client
        // Hand the stored key to Rust once at launch.
        client.setApiKey(key: Keychain.readAPIKey())
        hasKey = client.hasApiKey()
    }

    func save(_ key: String) throws {
        let trimmed = key.trimmingCharacters(in: .whitespacesAndNewlines)
        guard !trimmed.isEmpty else { return }
        try Keychain.saveAPIKey(trimmed)
        client.setApiKey(key: trimmed)
        hasKey = client.hasApiKey()
    }

    func clear() {
        Keychain.deleteAPIKey()
        client.setApiKey(key: nil)
        hasKey = client.hasApiKey()
    }
}
