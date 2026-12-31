import SwiftUI
import UIKit

struct SendView: View {
    @EnvironmentObject var model: AppModel
    @FocusState private var editorFocused: Bool

    var body: some View {
        VStack(spacing: 14) {
            header
            GlassCard(cornerRadius: 22) {
                TextEditor(text: $model.sendDraft)
                    .focused($editorFocused)
                    .scrollContentBackground(.hidden)
                    .background(Color.clear)
                    .foregroundStyle(Palette.ivory)
                    .tint(Palette.amber)
                    .font(.cn(16, .medium))
                    .frame(maxWidth: .infinity, minHeight: 220, maxHeight: 300)
                    .padding(.horizontal, 8)
                    .padding(.vertical, 8)
            }
            HStack(spacing: 10) {
                Button {
                    pasteFromClipboard()
                } label: {
                    GhostActionLabel(title: "粘贴", icon: "doc.on.clipboard", width: 112)
                }
                .buttonStyle(.plain)
                .disabled(model.isSendingText)

                Button {
                    model.sendDraftText()
                } label: {
                    PrimaryActionLabel(
                        title: model.isSendingText ? "发送中…" : "发送",
                        icon: "paperplane.fill",
                        loading: model.isSendingText
                    )
                }
                .buttonStyle(.plain)
                .disabled(model.isSendingText || model.sendDraft.trimmingCharacters(in: .whitespacesAndNewlines).isEmpty)
            }
            if model.outboxCount > 0 {
                Text("待发送 \(model.outboxCount) 条")
                    .font(.cn(12, .medium))
                    .tracking(0.8)
                    .foregroundStyle(Palette.muted)
            }
            Spacer(minLength: 0)
        }
        .padding(.horizontal, 24)
        .padding(.top, 8)
        .onAppear {
            DispatchQueue.main.asyncAfter(deadline: .now() + 0.35) {
                editorFocused = true
            }
        }
    }

    private var header: some View {
        ZStack {
            HStack {
                Button {
                    model.closeSend()
                } label: {
                    HStack(spacing: 5) {
                        Image(systemName: "chevron.left").font(.system(size: 14, weight: .bold))
                        Text("返回").font(.cn(14, .semibold)).tracking(1)
                    }
                    .foregroundStyle(Palette.ivory)
                    .padding(.horizontal, 14)
                    .frame(height: 36)
                    .background(Capsule().fill(Color.white.opacity(0.08)))
                    .overlay(Capsule().stroke(Palette.line, lineWidth: 1))
                }
                .buttonStyle(.plain)
                Spacer()
            }
            Text("发送")
                .font(.cn(22, .bold))
                .tracking(4)
                .foregroundStyle(Palette.ivory)
        }
        .frame(height: 44)
        .padding(.top, 4)
    }

    private func pasteFromClipboard() {
        guard let text = UIPasteboard.general.string, !text.isEmpty else { return }
        model.sendDraft = text
        editorFocused = true
    }
}
