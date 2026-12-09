import Foundation
import RustCore

@Observable
final class StoryDetailViewModel {
    private(set) var story: Story?
    private(set) var text: String?
    private(set) var comments: [FlatComment] = []
    private(set) var isLoading = false
    private(set) var errorMessage: String?

    private let client: HnClient
    private let storyId: String

    init(client: HnClient, storyId: String) {
        self.client = client
        self.storyId = storyId
    }

    @MainActor
    func loadIfNeeded() async {
        guard story == nil else { return }
        await load()
    }

    @MainActor
    func refresh() async {
        await load()
    }

    @MainActor
    private func load() async {
        isLoading = true
        errorMessage = nil

        // Cache-first: paint instantly with whatever's on disk, then refresh
        // over the network and replace it when that lands.
        if let cached = try? await client.cachedStoryDetail(id: storyId) {
            apply(cached)
        }

        do {
            let fresh = try await client.refreshStoryDetail(id: storyId)
            apply(fresh)
        } catch {
            // Keep showing whatever cache we already painted; only surface
            // an error if we have nothing at all to show.
            if story == nil {
                errorMessage = "Couldn't load this story. Pull to refresh to try again."
            }
        }

        isLoading = false
    }

    @MainActor
    private func apply(_ detail: StoryDetail) {
        story = detail.story
        text = detail.text
        comments = detail.comments
    }
}
