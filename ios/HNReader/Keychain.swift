import Foundation
import Security

/// Stores the user's Anthropic API key.
///
/// The Keychain is iOS's encrypted credential store: unlike UserDefaults
/// (a plaintext plist in the app sandbox), items here are encrypted by the
/// OS and excluded from unencrypted backups. Its API is the C-style
/// `SecItem*` family: you describe an item with a dictionary of attributes
/// and pass it to Add / CopyMatching / Delete.
enum Keychain {
    struct Failure: Error { let status: OSStatus }

    // A generic-password item is identified by (class, service, account).
    private static var identity: [CFString: Any] {
        [
            kSecClass: kSecClassGenericPassword,
            kSecAttrService: "com.hnreader.HNReader.anthropic",
            kSecAttrAccount: "api-key",
        ]
    }

    static func readAPIKey() -> String? {
        var query = identity
        query[kSecReturnData] = true
        query[kSecMatchLimit] = kSecMatchLimitOne

        var result: CFTypeRef?
        guard SecItemCopyMatching(query as CFDictionary, &result) == errSecSuccess,
              let data = result as? Data
        else { return nil }
        return String(data: data, encoding: .utf8)
    }

    static func saveAPIKey(_ key: String) throws {
        // Delete-then-add is simpler than branching on SecItemUpdate, and
        // there is only ever one item.
        deleteAPIKey()

        var item = identity
        item[kSecValueData] = Data(key.utf8)
        // Readable once the device has been unlocked after boot (so a
        // background refresh could use it), and never synced to iCloud or
        // restored onto another device.
        item[kSecAttrAccessible] = kSecAttrAccessibleAfterFirstUnlockThisDeviceOnly

        let status = SecItemAdd(item as CFDictionary, nil)
        guard status == errSecSuccess else { throw Failure(status: status) }
    }

    static func deleteAPIKey() {
        SecItemDelete(identity as CFDictionary)
    }
}
