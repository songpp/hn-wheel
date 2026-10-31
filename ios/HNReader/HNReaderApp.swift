import RustCore
import SwiftUI

@main
struct HNReaderApp: App {
    private let client: HnClient
    @State private var aiSettings: AISettings

    init() {
        let supportDir = FileManager.default.urls(
            for: .applicationSupportDirectory, in: .userDomainMask
        )[0]
        // Unlike Documents, Application Support isn't guaranteed to exist yet.
        try? FileManager.default.createDirectory(at: supportDir, withIntermediateDirectories: true)
        let dbPath = supportDir.appendingPathComponent("hn.sqlite").path

        do {
            client = try HnClient(dbPath: dbPath)
        } catch {
            // The cache is how this app works offline; if SQLite can't open a
            // file in our own sandbox, there's no sensible degraded mode.
            fatalError("Failed to open HN cache database: \(error)")
        }
        _aiSettings = State(initialValue: AISettings(client: client))    }

    var body: some Scene {
        WindowGroup {
            StoryListView(client: client)
                .environment(aiSettings)
                // Tints back buttons, toolbar icons and links in one place.
                .tint(Theme.accent)
        }
    }
}
