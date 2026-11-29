import RustCore
import SwiftUI

/// A single List row: either the "Summarize" button, a spinner, or the result.
struct ThreadSummaryView: View {
    let viewModel: ThreadSummaryViewModel
    // @Bindable lets the model Picker below write straight into the
    // @Observable settings object (`$settings.model`).
    @Bindable var settings: AISettings
    let canSummarize: Bool

    // With nothing to show, emit no row at all rather than an empty card.
    private var hasContent: Bool {
        viewModel.summary != nil || viewModel.errorMessage != nil
            || viewModel.isLoading || canSummarize
    }

    var body: some View {
        if hasContent {
            card
        }
    }

    private var card: some View {
        VStack(alignment: .leading, spacing: 14) {
            // Before a summary exists the card is just the Summarize button,
            // which already carries the sparkles icon.
            if let summary = viewModel.summary {
                Label("Thread summary", systemImage: "sparkles")
                    .font(.caption2.weight(.semibold))
                    .textCase(.uppercase)
                    .tracking(0.8)
                    .foregroundStyle(Theme.accent)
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
                        .foregroundStyle(Theme.muted)
                }
            }
            if canSummarize || viewModel.summary != nil {
                controls
            }
        }
        .padding(16)
        .frame(maxWidth: .infinity, alignment: .leading)
        .background(Theme.card, in: RoundedRectangle(cornerRadius: 16))
        .overlay(RoundedRectangle(cornerRadius: 16).stroke(Theme.hairline, lineWidth: 1))
    }

    private var controls: some View {
        HStack {
            // Rows in a List are one big tap target by default; .borderless
            // makes just the button respond to the tap.
            Button {
                Task {
                    await viewModel.generate(model: settings.model, language: settings.language)
                }
            } label: {
                Label(
                    viewModel.summary == nil ? "Summarize discussion" : "Regenerate",
                    systemImage: "sparkles"
                )
            }
            .buttonStyle(.borderless)
            .disabled(viewModel.isLoading || !canSummarize)

            Spacer()

            // Each model keeps its own cached summary, so switching shows that
            // model's result (or an empty card) and Summarize runs it fresh.
            Menu {
                Picker("Model", selection: $settings.model) {
                    ForEach(SummaryModel.pickerOrder, id: \.self) { model in
                        Text(model.displayName).tag(model)
                    }
                }
            } label: {
                Label(settings.model.displayName, systemImage: "chevron.up.chevron.down")
                    .labelStyle(TrailingIconLabelStyle())
                    .font(.footnote)
            }
            .disabled(viewModel.isLoading)
        }
    }
}

/// Text first, icon after it: the usual look of a dropdown trigger.
private struct TrailingIconLabelStyle: LabelStyle {
    func makeBody(configuration: Configuration) -> some View {
        HStack(spacing: 4) {
            configuration.title
            configuration.icon.imageScale(.small)
        }
    }
}

private struct SummaryContent: View {
    let summary: ThreadSummary

    var body: some View {
        VStack(alignment: .leading, spacing: 14) {
            Text(summary.overview)
                .font(.system(.body, design: .serif))
                .foregroundStyle(Theme.ink)

            ForEach(Array(summary.positions.enumerated()), id: \.offset) { _, position in
                VStack(alignment: .leading, spacing: 3) {
                    Text(position.label)
                        .font(.subheadline.weight(.semibold))
                        .foregroundStyle(Theme.ink)
                    Text(position.summary)
                        .font(.subheadline)
                        .foregroundStyle(Theme.inkSecondary)
                    if !position.authors.isEmpty {
                        Text(position.authors.joined(separator: ", "))
                            .font(.caption)
                            .foregroundStyle(Theme.muted)
                    }
                }
                .padding(.leading, 12)
                .overlay(alignment: .leading) {
                    Rectangle().fill(Theme.hot).frame(width: 2)
                }
            }

            if !summary.objections.isEmpty {
                VStack(alignment: .leading, spacing: 6) {
                    Text("Main objections")
                        .font(.subheadline.weight(.semibold))
                        .foregroundStyle(Theme.ink)
                    ForEach(Array(summary.objections.enumerated()), id: \.offset) { _, objection in
                        Text("– \(objection)")
                            .font(.subheadline)
                            .foregroundStyle(Theme.inkSecondary)
                    }
                }
            }

            Text(coverage)
                .font(.caption)
                .foregroundStyle(Theme.muted)
        }
    }

    // Large threads are trimmed before they reach the model; say so rather
    // than let a partial summary read as a complete one.
    private var coverage: String {
        let date = Date(timeIntervalSince1970: TimeInterval(summary.generatedAt))
            .formatted(.relative(presentation: .named))
        if summary.commentsIncluded < summary.commentsTotal {
            return "\(summary.model.displayName) · \(summary.commentsIncluded) of \(summary.commentsTotal) comments (deepest replies omitted) · \(date)"
        }
        return "\(summary.model.displayName) · \(summary.commentsTotal) comments · \(date)"
    }
}

struct APIKeySheet: View {
    // @Bindable so the language Picker can write into the settings object.
    @Bindable var settings: AISettings
    // Read in `body` so the sheet notices when a summary starts or ends.
    let summaryViewModel: ThreadSummaryViewModel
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

                // Takes effect at once; Save and Cancel only concern the key.
                // Locked while a summary is running, like the model picker,
                // so the result can't land under a different language.
                Section {
                    Picker("Language", selection: $settings.language) {
                        ForEach(SummaryLanguage.allCases, id: \.self) { language in
                            Text(language.displayName).tag(language)
                        }
                    }
                    .pickerStyle(.segmented)
                    .labelsHidden()
                    .disabled(summaryViewModel.isLoading)
                } header: {
                    Text("Summary language")
                } footer: {
                    Text("Applies the next time you tap Summarize. Each language keeps its own cached summary.")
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
