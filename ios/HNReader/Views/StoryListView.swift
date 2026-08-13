import RustCore
import SwiftUI

struct StoryListView: View {
    @State private var viewModel = StoryListViewModel()

    var body: some View {
        NavigationStack {
            List {
                if let errorMessage = viewModel.errorMessage {
                    Text(errorMessage)
                        .foregroundStyle(.secondary)
                }
                ForEach(viewModel.stories, id: \.id) { story in
                    StoryRow(story: story)
                }
            }
            .navigationTitle("Top Stories")
            .overlay {
                if viewModel.isLoading && viewModel.stories.isEmpty {
                    ProgressView()
                }
            }
            .refreshable {
                await viewModel.loadStories()
            }
            .task {
                await viewModel.loadStories()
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
    StoryListView()
}
