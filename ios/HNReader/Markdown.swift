import Foundation

extension AttributedString {
    /// Rust hands over comment and post bodies as a small Markdown subset
    /// (links only — see `FlatComment.text`). `.inlineOnlyPreservingWhitespace`
    /// parses links and other inline spans while leaving block syntax
    /// (headings, lists) untouched, so text that happens to start a line with
    /// "#" or "-" still renders as plain text rather than a heading or bullet.
    /// Tapping a rendered link opens it via SwiftUI's default `openURL`
    /// action, which hands off to the device's default browser.
    init(rustMarkdown text: String) {
        self =
            (try? AttributedString(
                markdown: text,
                options: AttributedString.MarkdownParsingOptions(
                    interpretedSyntax: .inlineOnlyPreservingWhitespace
                )
            )) ?? AttributedString(text)
    }
}
