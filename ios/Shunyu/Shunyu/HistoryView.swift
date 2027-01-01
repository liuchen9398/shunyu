import SwiftUI
import UIKit

/// 记录页：原生 List/Form 样式，随系统浅色/暗色外观；仅主页保留复古皮肤。
struct HistoryView: View {
    @EnvironmentObject var model: AppModel
    @State private var showClearConfirm = false

    private var keepHistoryBinding: Binding<Bool> {
        Binding(
            get: { model.keepHistory },
            set: { model.setKeepHistory($0) }
        )
    }

    var body: some View {
        NavigationStack {
            List {
                Section {
                    Toggle("保留历史记录", isOn: keepHistoryBinding)
                }
                if model.history.isEmpty {
                    Section {
                        HStack(spacing: 8) {
                            Spacer()
                            Image(systemName: "clock")
                                .foregroundStyle(.secondary)
                            Text("暂无记录")
                                .foregroundStyle(.secondary)
                            Spacer()
                        }
                        .padding(.vertical, 18)
                    }
                } else {
                    Section {
                        ForEach(model.history) { item in
                            historyRow(item)
                        }
                    }
                    Section {
                        Button("清空历史", role: .destructive) {
                            showClearConfirm = true
                        }
                    }
                }
            }
            .navigationTitle("记录")
            .navigationBarTitleDisplayMode(.inline)
            .toolbar {
                ToolbarItem(placement: .topBarLeading) {
                    Button {
                        model.closeHistory()
                    } label: {
                        HStack(spacing: 3) {
                            Image(systemName: "chevron.left")
                                .font(.system(size: 17, weight: .semibold))
                            Text("返回")
                        }
                    }
                }
            }
        }
        .background(Color(.systemGroupedBackground).ignoresSafeArea())
        .alert("清空历史？", isPresented: $showClearConfirm) {
            Button("清空", role: .destructive) { model.clearHistory() }
            Button("取消", role: .cancel) { }
        } message: {
            Text("将删除手机上的全部历史记录，电脑端历史不受影响。")
        }
    }

    private func historyRow(_ item: HistoryItem) -> some View {
        HStack(alignment: .top, spacing: 10) {
            VStack(alignment: .leading, spacing: 5) {
                HStack(spacing: 6) {
                    Text(item.sent ? "✓ 已发送" : "… 预览")
                        .font(.caption.weight(.semibold))
                        .foregroundStyle(item.sent ? Color.green : Color.orange)
                    Text(item.mode == "raw" ? "原样" : "轻整理")
                        .font(.caption)
                        .foregroundStyle(.secondary)
                    Spacer(minLength: 4)
                    Text(Self.dateFormatter.string(from: item.date))
                        .font(.caption)
                        .foregroundStyle(.secondary)
                }
                Text(item.text)
                    .font(.body)
                    .foregroundStyle(.primary)
                    .multilineTextAlignment(.leading)
                    .lineLimit(6)
                    .frame(maxWidth: .infinity, alignment: .leading)
            }
            .contentShape(Rectangle())
            .onTapGesture {
                UIPasteboard.general.string = item.text
                model.showToast("已复制到剪贴板")
            }

            Button(role: .destructive) {
                model.deleteHistory(id: item.id)
            } label: {
                Image(systemName: "trash")
                    .font(.system(size: 14, weight: .medium))
                    .foregroundStyle(.red)
                    .frame(width: 32, height: 32)
                    .contentShape(Rectangle())
            }
            .buttonStyle(.borderless)
            .accessibilityLabel("删除")
        }
        .padding(.vertical, 4)
        .swipeActions(edge: .trailing, allowsFullSwipe: true) {
            Button(role: .destructive) {
                model.deleteHistory(id: item.id)
            } label: {
                Label("删除", systemImage: "trash")
            }
        }
        .contextMenu {
            Button(role: .destructive) {
                model.deleteHistory(id: item.id)
            } label: {
                Label("删除", systemImage: "trash")
            }
        }
    }

    private static let dateFormatter: DateFormatter = {
        let formatter = DateFormatter()
        formatter.locale = Locale(identifier: "zh_CN")
        formatter.dateFormat = "MM-dd HH:mm"
        return formatter
    }()
}
