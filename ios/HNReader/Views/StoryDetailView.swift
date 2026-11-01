import RustCore
import SwiftUI

struct StoryDetailView: View {
    @State private var viewModel: StoryDetailViewModel
    @State private var summaryViewModel: ThreadSummaryViewModel
    @State private var showingKeySheet = false
    // Injected once at the app root (see HNReaderApp) and read here by type.
    @Environment(AISettings.self) private var aiSettings

    init(client: HnClient, storyId: String) {
        _viewModel = State(initialValue: StoryDetailViewModel(client: client, storyId: storyId))
        _summaryViewModel = State(
            initialValue: ThreadSummaryViewModel(client: client, storyId: storyId))
    }

    var body: some View {
        List {
            if let story = viewModel.story {
                StoryHeader(story: story)
                    .listRowBackground(Theme.paper)
                    .listRowSeparator(.hidden)
            }
            // Summarizing reads the comments Rust has cached, so wait until
            // the thread has loaded.
            ThreadSummaryView(
                viewModel: summaryViewModel,
                settings: aiSettings,
                canSummarize: !viewModel.comments.isEmpty
            )
            .listRowBackground(Theme.paper)
            .listRowSeparator(.hidden)
            if let errorMessage = viewModel.errorMessage {
                Text(errorMessage)
                    .foregroundStyle(Theme.muted)
                    .paperRow()
            }
            ForEach(viewModel.comments, id: \.id) { comment in
                CommentRow(comment: comment)
                    .paperRow()
            }
        }
        .listStyle(.plain)
        .scrollContentBackground(.hidden)
        .background(Theme.paper)
        // Reaches every Text inside the list: title, summary card, comments.
        // Links in comments stay tappable.
        .textSelection(.enabled)
        .navigationTitle("Comments")
        .navigationBarTitleDisplayMode(.inline)
        .overlay {
            if viewModel.isLoading && viewModel.story == nil {
                ProgressView()
            }
        }
        .toolbar {
            ToolbarItem(placement: .primaryAction) {
                Button {
                    showingKeySheet = true
                } label: {
                    Image(systemName: "key")
                }
                .accessibilityLabel("Anthropic API key")
            }
        }
        .sheet(isPresented: $showingKeySheet) {
            APIKeySheet(settings: aiSettings)
        }
        // The view model asks for the sheet (missing/rejected key); the
        // toolbar button opens the same sheet by hand. After saving a key
        // the user taps Summarize again.
        .onChange(of: summaryViewModel.needsKey) { _, needsKey in
            if needsKey {
                showingKeySheet = true
                summaryViewModel.needsKey = false
            }
        }
        .refreshable {
            await viewModel.refresh()
        }
        .task {
            await viewModel.loadIfNeeded()
        }
        // `id:` re-runs the task whenever the selected model changes, so the
        // card swaps to that model's cached summary.
        .task(id: aiSettings.model) {
            await summaryViewModel.loadCached(model: aiSettings.model)
        }
    }
}

private struct StoryHeader: View {
    let story: Story

    var body: some View {
        VStack(alignment: .leading, spacing: 10) {
            if let domain = story.domain {
                domainLabel(domain)
            }
            Text(story.title)
                .font(Theme.serif(.title))
                .foregroundStyle(Theme.ink)
            StoryStats(story: story)
        }
        .padding(.vertical, 6)
    }

    // A `Link` view would work too, but inside a List row a lone tappable
    // view tends to claim the whole row, so tapping the title would leave
    // the app. A link run inside Text is only tappable on its own glyphs and
    // opens through the same default `openURL` path as comment links.
    @ViewBuilder
    private func domainLabel(_ domain: String) -> some View {
        if let url = story.articleURL {
            Text(linked(domain.uppercased() + " ↗", to: url))
                .font(.caption2)
                .tracking(0.6)
        } else {
            Text(domain.uppercased())
                .font(.caption2)
                .tracking(0.6)
                .foregroundStyle(Theme.muted)
        }
    }

    private func linked(_ string: String, to url: URL) -> AttributedString {
        var text = AttributedString(string)
        text.link = url
        return text
    }
}

private struct CommentRow: View {
    let comment: FlatComment

    var body: some View {
        VStack(alignment: .leading, spacing: 4) {
            HStack {
                Text(comment.author ?? "[deleted]")
                    .font(.caption.weight(.semibold))
                    .foregroundStyle(Theme.ink)
                Text(relativeTime(comment.createdAt))
                    .font(.caption)
                    .foregroundStyle(Theme.muted)
            }
            if let text = comment.text {
                Text(markdown(text))
                    .font(.body)
                    .foregroundStyle(Theme.inkSecondary)
            }
        }
        // Replies get a thin vertical rule plus room for it; top-level
        // comments stay flush with the header. Order matters: the overlay is
        // added before the outer indent, so the rule moves right with depth.
        .padding(.leading, comment.depth > 0 ? 12 : 0)
        .overlay(alignment: .leading) {
            if comment.depth > 0 {
                Rectangle().fill(Theme.rail).frame(width: 2)
            }
        }
        // `depth` is UInt32: subtracting before clamping would trap at 0.
        .padding(.leading, CGFloat(max(comment.depth, 1) - 1) * 14)
        .padding(.vertical, 4)
    }

    private func relativeTime(_ createdAt: Int64) -> String {
        Date(timeIntervalSince1970: TimeInterval(createdAt))
            .formatted(.relative(presentation: .named))
    }

    // Rust emits comment bodies as a small Markdown subset (links only —
    // see FlatComment.text). `.inlineOnlyPreservingWhitespace` parses links
    // and other inline spans while leaving block syntax (headings, lists)
    // untouched, so a comment that happens to start a line with "#" or "-"
    // still renders as plain text rather than a heading or bullet.
    // Tapping a rendered link opens it via SwiftUI's default `openURL`
    // action, which hands off to the device's default browser.
    private func markdown(_ text: String) -> AttributedString {
        (try? AttributedString(
            markdown: text,
            options: AttributedString.MarkdownParsingOptions(
                interpretedSyntax: .inlineOnlyPreservingWhitespace
            )
        )) ?? AttributedString(text)
    }
}

#Preview {
    let client = try! HnClient(dbPath: NSTemporaryDirectory() + "preview.sqlite")
    return NavigationStack {
        StoryDetailView(client: client, storyId: "1")
    }
    .environment(AISettings(client: client))
}
