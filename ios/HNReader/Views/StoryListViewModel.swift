import Foundation

@Observable
final class StoryListViewModel {
    private(set) var stories: [Story] = []
    private(set) var isLoading = false
    private(set) var errorMessage: String?

    private let client = AlgoliaClient()

    @MainActor
    func loadStories() async {
        isLoading = true
        errorMessage = nil
        do {
            stories = try await client.fetchTopStories()
        } catch {
            errorMessage = "Couldn't load stories. Pull to refresh to try again."
        }
        isLoading = false
    }
}
