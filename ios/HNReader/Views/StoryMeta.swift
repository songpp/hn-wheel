import RustCore
import SwiftUI

extension Story {
    /// "example.com" from "https://www.example.com/post". Nil for Ask HN and
    /// other text posts, which have no URL.
    var domain: String? {
        guard let url, let host = URL(string: url)?.host else { return nil }
        return host.hasPrefix("www.") ? String(host.dropFirst(4)) : host
    }
}

/// "▲ 412  💬 187  by kestrel" line shared by the list row and the detail header.
struct StoryStats: View {
    let story: Story

    var body: some View {
        HStack(spacing: 16) {
            Label("\(story.points)", systemImage: "arrow.up")
            Label("\(story.numComments)", systemImage: "bubble.left")
            Text("by \(story.author)")
                .foregroundStyle(Theme.muted)
        }
        .font(.footnote)
        .foregroundStyle(Theme.inkSecondary)
        .labelStyle(.titleAndIcon)
        .accessibilityElement(children: .ignore)
        .accessibilityLabel(
            "\(story.points) points, \(story.numComments) comments, by \(story.author)")
    }
}
