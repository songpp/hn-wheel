import Foundation
import RustCore

@Observable
final class StoryListViewModel {
    private(set) var stories: [Story] = []
    private(set) var isLoading = false
    private(set) var isLoadingMore = false
    private(set) var errorMessage: String?

    private let client: HnClient
    private var pages: [UInt32: [Story]] = [:]
    private var maxLoadedPage: UInt32?
    private var reachedEnd = false

    init(client: HnClient) {
        self.client = client
    }

    @MainActor
    func loadFirstPageIfNeeded() async {
        guard pages.isEmpty else { return }
        await load(page: 0, isInitial: true)
    }

    @MainActor
    func refresh() async {
        pages.removeAll()
        maxLoadedPage = nil
        reachedEnd = false
        await load(page: 0, isInitial: true)
    }

    /// Called from the list row's `.onAppear`; only the last row currently
    /// on screen triggers a load, which is what makes this "infinite scroll"
    /// instead of "load everything eagerly."
    @MainActor
    func loadNextPageIfNeeded(currentItem story: Story) async {
        guard story.id == stories.last?.id else { return }
        guard !isLoading, !isLoadingMore, !reachedEnd else { return }
        let nextPage = maxLoadedPage.map { $0 + 1 } ?? 0
        await load(page: nextPage, isInitial: false)
    }

    @MainActor
    private func load(page: UInt32, isInitial: Bool) async {
        if isInitial {
            isLoading = true
        } else {
            isLoadingMore = true
        }
        errorMessage = nil

        // Cache-first: paint instantly with whatever's on disk, then refresh
        // over the network and replace it when that lands.
        if let cached = try? await client.cachedTopStories(page: page), !cached.isEmpty {
            setPage(cached, page: page)
        }

        do {
            let fresh = try await client.refreshTopStories(page: page)
            reachedEnd = fresh.isEmpty
            setPage(fresh, page: page)
        } catch {
            // Keep showing whatever cache we already painted; only surface
            // an error if we have nothing at all to show.
            if stories.isEmpty {
                errorMessage = "Couldn't load stories. Pull to refresh to try again."
            }
        }

        isLoading = false
        isLoadingMore = false
    }

    @MainActor
    private func setPage(_ items: [Story], page: UInt32) {
        pages[page] = items
        maxLoadedPage = max(maxLoadedPage ?? page, page)

        // Pages are cached by (page, rank), not id, because HN's ranking
        // shifts between fetches — the same story can legitimately land on
        // two different pages across separate refreshes. Drop the repeat
        // here rather than showing it twice / breaking ForEach's id
        // uniqueness requirement.
        var seenIds = Set<String>()
        stories = pages.keys.sorted().flatMap { pages[$0] ?? [] }
            .filter { seenIds.insert($0.id).inserted }
    }
}
