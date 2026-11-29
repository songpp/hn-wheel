import RustCore
import SwiftUI
import UIKit

/// iOS gives no feedback when text lands on the pasteboard, so a copy raises
/// one of these. The `id` makes two copies of the same text distinct values,
/// which restarts the dismiss timer and fires the haptic again.
private struct CopyToast: Equatable {
    let id = UUID()
    let text: String
}

struct StoryDetailView: View {
    @State private var viewModel: StoryDetailViewModel
    @State private var summaryViewModel: ThreadSummaryViewModel
    @State private var showingKeySheet = false
    @State private var copyToast: CopyToast?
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
        .hidesNavBarOnScroll()
        .overlay {
            if viewModel.isLoading && viewModel.story == nil {
                ProgressView()
            }
        }
        .overlay(alignment: .bottom) {
            if let copyToast {
                Text(copyToast.text)
                    .font(.footnote.weight(.semibold))
                    .foregroundStyle(Theme.paper)
                    .padding(.horizontal, 16)
                    .padding(.vertical, 10)
                    .background(Theme.ink, in: Capsule())
                    .padding(.bottom, 24)
                    .transition(.opacity.combined(with: .move(edge: .bottom)))
            }
        }
        .animation(.default, value: copyToast)
        .sensoryFeedback(trigger: copyToast) { _, new in new == nil ? nil : .success }
        // `id:` restarts (and cancels the old) timer on every new toast.
        .task(id: copyToast) {
            guard copyToast != nil else { return }
            try? await Task.sleep(for: .seconds(1.6))
            copyToast = nil
        }
        .toolbar {
            // One menu, always present: the AI settings entry (API key,
            // language) must work before the story has loaded, while the copy
            // items need the story.
            ToolbarItem(placement: .primaryAction) {
                Menu {
                    if let story = viewModel.story {
                        if let url = story.hnURL {
                            Button("Copy HN link", systemImage: "doc.on.doc") {
                                copy(url, toast: "HN link copied")
                            }
                        }
                        if let url = story.articleURL {
                            Button("Copy article link", systemImage: "link") {
                                copy(url, toast: "Article link copied")
                            }
                        }
                        Divider()
                    }
                    Button("AI features…", systemImage: "key") {
                        showingKeySheet = true
                    }
                } label: {
                    Image(systemName: "ellipsis")
                }
                .accessibilityLabel("More")
            }
        }
        .sheet(isPresented: $showingKeySheet) {
            APIKeySheet(settings: aiSettings, summaryViewModel: summaryViewModel)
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
        // `id:` re-runs the task whenever the selected model or language
        // changes, so the card swaps to that combination's cached summary.
        .task(id: aiSettings.variant) {
            await summaryViewModel.loadCached(
                model: aiSettings.model, language: aiSettings.language)
        }
    }

    private func copy(_ url: URL, toast text: String) {
        UIPasteboard.general.string = url.absoluteString
        copyToast = CopyToast(text: text)
        AccessibilityNotification.Announcement(text).post()
    }
}

private struct StoryHeader: View {
    let story: Story
    // Same default-browser hand-off that comment links use.
    @Environment(\.openURL) private var openURL

    var body: some View {
        VStack(alignment: .leading, spacing: 10) {
            if let url = story.articleURL {
                // Domain and title are one button, so the tap target is the
                // whole block rather than 11pt of link glyphs. `.plain` keeps
                // the List from stretching the button over the entire row
                // (which would swallow the stats line too).
                Button {
                    openURL(url)
                } label: {
                    titleBlock(opensArticle: true)
                }
                .buttonStyle(.plain)
                .accessibilityHint("Opens the article in the browser")
                .accessibilityAddTraits(.isLink)
            } else {
                titleBlock(opensArticle: false)
            }
            StoryStats(story: story)
        }
        .padding(.vertical, 6)
    }

    private func titleBlock(opensArticle: Bool) -> some View {
        VStack(alignment: .leading, spacing: 10) {
            if let domain = story.domain {
                // The arrow in accent color is the only hint the block is tappable.
                Text(domain.uppercased() + (opensArticle ? " ↗" : ""))
                    .font(.caption2)
                    .tracking(0.6)
                    .foregroundStyle(opensArticle ? Theme.accent : Theme.muted)
            }
            Text(story.title)
                .font(Theme.serif(.title))
                .foregroundStyle(Theme.ink)
        }
        .frame(maxWidth: .infinity, alignment: .leading)
        .contentShape(Rectangle())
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
