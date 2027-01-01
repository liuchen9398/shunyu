import PhotosUI
import SwiftUI
import UIKit

/// 发送页：原生 Form 样式，随系统浅色/暗色外观；仅主页保留复古皮肤。
struct SendView: View {
    @EnvironmentObject var model: AppModel
    @FocusState private var editorFocused: Bool
    @State private var pickerItem: PhotosPickerItem?
    @State private var pickerMode: PickerMode = .image
    @State private var showPicker = false
    @State private var showScanner = false

    private enum PickerMode { case image, ocr }

    private var busy: Bool { model.isSendingText || model.isSendingMedia || model.isRecognizing }
    private var trimmedDraft: String { model.sendDraft.trimmingCharacters(in: .whitespacesAndNewlines) }

    var body: some View {
        NavigationStack {
            Form {
                Section {
                    ZStack(alignment: .topLeading) {
                        TextEditor(text: $model.sendDraft)
                            .focused($editorFocused)
                            .font(.body)
                            .scrollContentBackground(.hidden)
                            .frame(minHeight: 180, maxHeight: 260)
                        if model.sendDraft.isEmpty {
                            Text("输入要发送的文字")
                                .font(.body)
                                .foregroundStyle(Color(.placeholderText))
                                .padding(.top, 8)
                                .padding(.leading, 5)
                                .allowsHitTesting(false)
                        }
                    }
                }
                Section {
                    Button {
                        pickerMode = .image
                        showPicker = true
                    } label: {
                        Label("相册", systemImage: "photo.on.rectangle")
                    }
                    .disabled(busy)

                    Button {
                        showScanner = true
                    } label: {
                        Label("扫描", systemImage: "doc.viewfinder")
                    }
                    .disabled(busy)

                    Button {
                        pickerMode = .ocr
                        showPicker = true
                    } label: {
                        Label(model.isRecognizing ? "识别中…" : "识别文字", systemImage: "text.viewfinder")
                    }
                    .disabled(busy)

                    Button {
                        pasteFromClipboard()
                    } label: {
                        Label("粘贴", systemImage: "doc.on.clipboard")
                    }
                    .disabled(busy)
                }
                if model.outboxCount > 0 {
                    Section {
                        Text("待发送 \(model.outboxCount) 条")
                            .font(.footnote)
                            .foregroundStyle(.secondary)
                    }
                }
            }
            .scrollDismissesKeyboard(.interactively)
            .navigationTitle("发送")
            .navigationBarTitleDisplayMode(.inline)
            .toolbar {
                ToolbarItem(placement: .topBarLeading) {
                    Button {
                        model.closeSend()
                    } label: {
                        HStack(spacing: 3) {
                            Image(systemName: "chevron.left")
                                .font(.system(size: 17, weight: .semibold))
                            Text("返回")
                        }
                    }
                }
            }
            .safeAreaInset(edge: .bottom) {
                Button {
                    model.sendDraftText()
                } label: {
                    HStack(spacing: 8) {
                        if model.isSendingText {
                            ProgressView()
                                .tint(.white)
                        } else {
                            Image(systemName: "paperplane.fill")
                        }
                        Text(model.isSendingText ? "发送中…" : "发送")
                            .font(.headline)
                    }
                    .frame(maxWidth: .infinity)
                    .padding(.vertical, 4)
                }
                .buttonStyle(.borderedProminent)
                .controlSize(.large)
                .disabled(busy || trimmedDraft.isEmpty)
                .padding(.horizontal, 20)
                .padding(.vertical, 10)
                .background(.bar)
            }
        }
        .background(Color(.systemGroupedBackground).ignoresSafeArea())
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
