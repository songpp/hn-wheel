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
                if let errorMessage = viewModel.errorMessage {
                    Text(errorMessage)
                        .foregroundStyle(.secondary)
                }
                ForEach(viewModel.stories, id: \.id) { story in
                    NavigationLink(value: story.id) {
                        StoryRow(story: story)
                    }
                    .onAppear {
                        Task { await viewModel.loadNextPageIfNeeded(currentItem: story) }
                    }
                }
                if viewModel.isLoadingMore {
                    ProgressView()
                        .frame(maxWidth: .infinity)
                }
            }
            .navigationTitle("Top Stories")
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
        VStack(alignment: .leading, spacing: 4) {
            Text(story.title)
                .font(.headline)
            Text("\(story.points) points by \(story.author) · \(story.numComments) comments")
                .font(.caption)
                .foregroundStyle(.secondary)
        }
    }
}

#Preview {
    StoryListView(client: try! HnClient(dbPath: NSTemporaryDirectory() + "preview.sqlite"))
}
