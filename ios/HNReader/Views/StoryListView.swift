import RustCore
import SwiftUI

struct StoryListView: View {
    let client: HnClient
    @State private var viewModel: StoryListViewModel

    init(client: HnClient) {
        self.client = client
        _viewModel = State(initialValue: StoryListViewModel(client: client))
    }

    var body: some View {
        NavigationStack {
            List {
                // The title is a row instead of the system large title: a
                // custom UINavigationBarAppearance made the system title
                // vanish on iOS 26, and a row lets us use the serif face.
                Text("Top Stories")
                    .font(Theme.serif(.largeTitle))
                    .foregroundStyle(Theme.ink)
                    .accessibilityAddTraits(.isHeader)
                    .listRowBackground(Theme.paper)
                    .listRowSeparator(.hidden)
                if let errorMessage = viewModel.errorMessage {
                    Text(errorMessage)
                        .foregroundStyle(Theme.muted)
                        .paperRow()
                }
                ForEach(viewModel.stories, id: \.id) { story in
                    NavigationLink(value: story.id) {
                        StoryRow(story: story)
                    }
                    .paperRow()
                    .onAppear {
                        Task { await viewModel.loadNextPageIfNeeded(currentItem: story) }
                    }
                }
                if viewModel.isLoadingMore {
                    ProgressView()
                        .frame(maxWidth: .infinity)
                        .paperRow()
                }
            }
            // .plain drops the inset-grouped card look; hiding the scroll
            // background lets our paper color show behind the rows.
            .listStyle(.plain)
            .scrollContentBackground(.hidden)
            .background(Theme.paper)
            // Still set: it becomes the back-button label on the detail screen.
            .navigationTitle("Top Stories")
            .toolbar(.hidden, for: .navigationBar)
            .navigationDestination(for: String.self) { storyId in
                StoryDetailView(client: client, storyId: storyId)
            }
            .overlay {
                if viewModel.isLoading && viewModel.stories.isEmpty {
                    ProgressView()
                }
            }
            .refreshable {
                await viewModel.refresh()
            }
            .task {
                await viewModel.loadFirstPageIfNeeded()
            }
        }
    }
}

private struct StoryRow: View {
    let story: Story

    var body: some View {
        VStack(alignment: .leading, spacing: 8) {
            if let domain = story.domain {
                HStack(spacing: 8) {
                    if story.points >= Theme.hotPointsThreshold {
                        Circle()
                            .fill(Theme.hot)
                            .frame(width: 7, height: 7)
                            .accessibilityLabel("Trending")
                    }
                    Text(domain.uppercased())
                        .font(.caption2)
                        .tracking(0.6)
                        .foregroundStyle(Theme.muted)
                }
            }
            Text(story.title)
                .font(Theme.serif(.title3))
                .foregroundStyle(Theme.ink)
            StoryStats(story: story)
        }
        .padding(.vertical, 6)
    }
}

#Preview {
    StoryListView(client: try! HnClient(dbPath: NSTemporaryDirectory() + "preview.sqlite"))
}
