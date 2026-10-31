import Foundation
import RustCore

@Observable
final class ThreadSummaryViewModel {
    private(set) var summary: ThreadSummary?
    private(set) var isLoading = false
    private(set) var errorMessage: String?
    /// Set when the key is missing or rejected; the view presents the key sheet.
    var needsKey = false

    private let client: HnClient
    private let storyId: String
    // A BCP 47 tag such as "zh-Hant-TW". Rust includes it in the cache key
    // and tells the model to write in it.
    private let language = Locale.preferredLanguages.first ?? "en"

    init(client: HnClient, storyId: String) {
        self.client = client
        self.storyId = storyId
    }

    /// Shows `model`'s previously generated summary, or clears the card if
    /// that model hasn't summarized this thread yet. Reads SQLite only, so it
    /// works offline and costs nothing.
    @MainActor
    func loadCached(model: SummaryModel) async {
        guard !isLoading else { return }
        errorMessage = nil
        summary = try? await client.cachedThreadSummary(
            storyId: storyId, language: language, model: model)
    }

    /// Calls `model`. A failure keeps any summary already on screen. The
    /// view disables the model picker while this runs, so the result always
    /// belongs to the model currently selected.
    @MainActor
    func generate(model: SummaryModel) async {
        guard !isLoading else { return }
        isLoading = true
        errorMessage = nil
        defer { isLoading = false }

        do {
            summary = try await client.generateThreadSummary(
                storyId: storyId, language: language, model: model)
        } catch HnError.NoApiKey {
            needsKey = true
        } catch HnError.ApiKeyRejected {
            needsKey = true
            errorMessage = "Anthropic rejected the API key. Enter a valid one to continue."
        } catch HnError.Ai(let message) {
            errorMessage = message
        } catch {
            errorMessage = error.localizedDescription
        }
    }
}
