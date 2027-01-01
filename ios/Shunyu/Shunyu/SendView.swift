import PhotosUI
import SwiftUI
import UIKit

struct SendView: View {
    @EnvironmentObject var model: AppModel
    @FocusState private var editorFocused: Bool
    @State private var pickerItem: PhotosPickerItem?
    @State private var pickerMode: PickerMode = .image
    @State private var showPicker = false
    @State private var showScanner = false

    private enum PickerMode { case image, ocr }

    private var busy: Bool { model.isSendingText || model.isSendingMedia || model.isRecognizing }

    var body: some View {
        ScrollView {
            VStack(spacing: 14) {
                header
                GlassCard(cornerRadius: 22) {
                    ZStack(alignment: .topLeading) {
                        TextEditor(text: $model.sendDraft)
                            .focused($editorFocused)
                            .scrollContentBackground(.hidden)
                            .background(Color.clear)
                            .foregroundStyle(Palette.ivory)
                            .tint(Palette.amber)
                            .font(.cn(16, .medium))
                            .frame(maxWidth: .infinity, minHeight: 200, maxHeight: 270)
                            .padding(.horizontal, 8)
                            .padding(.vertical, 8)
                        if model.sendDraft.isEmpty {
                            Text("输入要发送的文字")
                                .font(.cn(16, .medium))
                                .foregroundStyle(Palette.muted.opacity(0.8))
                                .padding(.horizontal, 13)
                                .padding(.vertical, 16)
                                .allowsHitTesting(false)
                        }
                    }
                }
                HStack(spacing: 8) {
                    Button {
                        pickerMode = .image
                        showPicker = true
                    } label: {
                        GhostActionLabel(title: "相册", icon: "photo.on.rectangle", width: nil)
                    }
                    .buttonStyle(PressableButtonStyle())
                    .disabled(busy)

                    Button {
                        showScanner = true
                    } label: {
                        GhostActionLabel(title: "扫描", icon: "doc.viewfinder", width: nil)
                    }
                    .buttonStyle(PressableButtonStyle())
                    .disabled(busy)

                    Button {
                        pickerMode = .ocr
                        showPicker = true
                    } label: {
                        GhostActionLabel(title: model.isRecognizing ? "识别中…" : "识别文字", icon: "text.viewfinder", width: nil)
                    }
                    .buttonStyle(PressableButtonStyle())
                    .disabled(busy)
                }
                HStack(spacing: 10) {
                    Button {
                        pasteFromClipboard()
                    } label: {
                        GhostActionLabel(title: "粘贴", icon: "doc.on.clipboard", width: 112)
                    }
                    .buttonStyle(PressableButtonStyle())
                    .disabled(busy)

                    Button {
                        model.sendDraftText()
                    } label: {
                        PrimaryActionLabel(
                            title: model.isSendingText ? "发送中…" : "发送",
                            icon: "paperplane.fill",
                            loading: model.isSendingText
                        )
                    }
                    .buttonStyle(PressableButtonStyle())
                    .disabled(busy || model.sendDraft.trimmingCharacters(in: .whitespacesAndNewlines).isEmpty)
                }
                if model.outboxCount > 0 {
                    Text("待发送 \(model.outboxCount) 条")
                        .font(.cn(12, .medium))
                        .tracking(0.8)
                        .foregroundStyle(Palette.muted)
                }
            }
            .padding(.horizontal, 24)
            .padding(.top, 8)
            .padding(.bottom, 24)
        }
        .scrollDismissesKeyboard(.interactively)
        .onAppear {
            DispatchQueue.main.asyncAfter(deadline: .now() + 0.35) {
                editorFocused = true
            }
        }
        .photosPicker(isPresented: $showPicker, selection: $pickerItem, matching: .images)
        .onChange(of: pickerItem) { _, item in
            handlePicked(item)
        }
        .fullScreenCover(isPresented: $showScanner) {
            DocumentScannerView { images in
                showScanner = false
                if !images.isEmpty {
                    model.sendScan(images)
                }
            }
            .ignoresSafeArea()
        }
    }

    private var header: some View {
        ZStack {
            HStack {
                BackButton { model.closeSend() }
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

    private func handlePicked(_ item: PhotosPickerItem?) {
        guard let item else { return }
        pickerItem = nil
        let mode = pickerMode
        let target = model
        Task { @MainActor in
            guard let data = try? await item.loadTransferable(type: Data.self), let image = UIImage(data: data) else { return }
            if mode == .image {
                target.sendImage(image)
            } else {
                target.recognizeText(from: image)
            }
        }
    }
}
