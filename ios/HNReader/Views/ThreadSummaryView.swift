import RustCore
import SwiftUI

/// A single List row: either the "Summarize" button, a spinner, or the result.
struct ThreadSummaryView: View {
    let viewModel: ThreadSummaryViewModel
    let canSummarize: Bool

    var body: some View {
        VStack(alignment: .leading, spacing: 10) {
            if let summary = viewModel.summary {
                SummaryContent(summary: summary)
            }
            if let errorMessage = viewModel.errorMessage {
                Text(errorMessage)
                    .font(.caption)
                    .foregroundStyle(.red)
            }
            if viewModel.isLoading {
                HStack(spacing: 8) {
                    ProgressView()
                    Text("Summarizing…")
                        .foregroundStyle(.secondary)
                }
            } else if canSummarize {
                // Rows in a List are one big tap target by default; .borderless
                // makes just the button respond to the tap.
                Button {
                    Task { await viewModel.generate() }
                } label: {
                    Label(
                        viewModel.summary == nil ? "Summarize discussion" : "Regenerate",
                        systemImage: "sparkles"
                    )
                }
                .buttonStyle(.borderless)
            }
        }
    }
}

private struct SummaryContent: View {
    let summary: ThreadSummary

    var body: some View {
        VStack(alignment: .leading, spacing: 10) {
            Text(summary.overview)

            ForEach(Array(summary.positions.enumerated()), id: \.offset) { _, position in
                VStack(alignment: .leading, spacing: 2) {
                    Text(position.label)
                        .font(.subheadline.bold())
                    Text(position.summary)
                        .font(.subheadline)
                    if !position.authors.isEmpty {
                        Text(position.authors.joined(separator: ", "))
                            .font(.caption)
                            .foregroundStyle(.secondary)
                    }
                }
            }

            if !summary.objections.isEmpty {
                VStack(alignment: .leading, spacing: 2) {
                    Text("Main objections")
                        .font(.subheadline.bold())
                    ForEach(Array(summary.objections.enumerated()), id: \.offset) { _, objection in
                        Text("• \(objection)")
                            .font(.subheadline)
                    }
                }
            }

            Text(coverage)
                .font(.caption)
                .foregroundStyle(.secondary)
        }
    }

    // Large threads are trimmed before they reach the model; say so rather
    // than let a partial summary read as a complete one.
    private var coverage: String {
        let date = Date(timeIntervalSince1970: TimeInterval(summary.generatedAt))
            .formatted(.relative(presentation: .named))
        if summary.commentsIncluded < summary.commentsTotal {
            return "AI-generated from \(summary.commentsIncluded) of \(summary.commentsTotal) comments (deepest replies omitted) · \(date)"
        }
        return "AI-generated from \(summary.commentsTotal) comments · \(date)"
    }
}

struct APIKeySheet: View {
    let settings: AISettings
    @Environment(\.dismiss) private var dismiss
    @State private var key = ""
    @State private var saveFailed = false

    var body: some View {
        NavigationStack {
            Form {
                Section {
                    SecureField("sk-ant-…", text: $key)
                        .textInputAutocapitalization(.never)
                        .autocorrectionDisabled()
                } header: {
                    Text("Anthropic API key")
                } footer: {
                    Text("Stored in the iOS Keychain on this device. Thread text is sent to Anthropic when you tap Summarize; nothing is sent otherwise.")
                }

                if saveFailed {
                    Text("Couldn't save the key to the Keychain.")
                        .foregroundStyle(.red)
                }

                if settings.hasKey {
                    Section {
                        Button("Remove saved key", role: .destructive) {
                            settings.clear()
                            dismiss()
                        }
                    }
                }
            }
            .navigationTitle("AI Features")
            .navigationBarTitleDisplayMode(.inline)
            .toolbar {
                ToolbarItem(placement: .cancellationAction) {
                    Button("Cancel") { dismiss() }
                }
                ToolbarItem(placement: .confirmationAction) {
                    Button("Save") {
                        do {
                            try settings.save(key)
                            dismiss()
                        } catch {
                            saveFailed = true
                        }
                    }
                    .disabled(key.trimmingCharacters(in: .whitespacesAndNewlines).isEmpty)
                }
            }
        }
    }
}
