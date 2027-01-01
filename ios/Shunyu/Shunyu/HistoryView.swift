import SwiftUI
import UIKit

struct HistoryView: View {
    @EnvironmentObject var model: AppModel
    @State private var showClearConfirm = false

    var body: some View {
        ScrollView {
            VStack(spacing: 14) {
                header
                keepCard
                if model.history.isEmpty {
                    emptyCard
                } else {
                    VStack(spacing: 10) {
                        ForEach(model.history) { item in
                            historyCard(item)
                        }
                    }
                    clearButton
                }
            }
            .padding(.horizontal, 24)
            .padding(.top, 8)
            .padding(.bottom, 30)
        }
        .alert("清空历史？", isPresented: $showClearConfirm) {
            Button("清空", role: .destructive) { model.clearHistory() }
            Button("取消", role: .cancel) { }
        } message: {
            Text("将删除手机上的全部历史记录，电脑端历史不受影响。")
        }
    }

    private var header: some View {
        ZStack {
            HStack {
                BackButton { model.closeHistory() }
                Spacer()
            }
            HStack(spacing: 10) {
                Text("记录").font(.cn(22, .bold)).tracking(3).foregroundStyle(Palette.ivory)
                Text("LOG").font(.tech(10, .semibold)).tracking(2.6).foregroundStyle(Palette.brass)
            }
        }
        .frame(height: 44)
        .padding(.top, 4)
    }

    private var keepCard: some View {
        GlassCard(cornerRadius: 22) {
            HStack(spacing: 12) {
                VStack(alignment: .leading, spacing: 3) {
                    Text("保留历史记录")
                        .font(.cn(15, .medium))
                        .foregroundStyle(Palette.ivory)
                }
                Spacer(minLength: 6)
                Toggle("", isOn: Binding(
                    get: { model.keepHistory },
                    set: { model.setKeepHistory($0) }
                ))
                .labelsHidden()
                .tint(Palette.amber)
            }
            .padding(.horizontal, 16)
            .padding(.vertical, 12)
        }
    }

    private var emptyCard: some View {
        GlassCard(cornerRadius: 22) {
            VStack(spacing: 8) {
                Image(systemName: "clock")
                    .font(.system(size: 26, weight: .medium))
                    .foregroundStyle(Palette.dim)
                Text("暂无记录")
                    .font(.cn(14, .medium))
                    .tracking(1)
                    .foregroundStyle(Palette.muted)
            }
            .frame(maxWidth: .infinity)
            .padding(.vertical, 34)
        }
    }

    private func historyCard(_ item: HistoryItem) -> some View {
        VStack(alignment: .leading, spacing: 8) {
            HStack(spacing: 8) {
                Text(item.sent ? "✓ 已发送" : "… 预览")
                    .font(.tech(10, .semibold))
                    .tracking(0.5)
                    .foregroundStyle(item.sent ? Palette.green : Palette.amberHi)
                    .padding(.horizontal, 7)
                    .padding(.vertical, 2)
                    .background(Capsule().fill((item.sent ? Palette.green : Palette.amber).opacity(0.10)))
                    .overlay(Capsule().stroke((item.sent ? Palette.green : Palette.amber).opacity(0.35), lineWidth: 1))
                Text(item.mode == "raw" ? "原样" : "轻整理")
                    .font(.cn(10.5, .medium))
                    .foregroundStyle(Palette.muted)
                Spacer()
                Text(Self.dateFormatter.string(from: item.date))
                    .font(.tech(10.5, .medium))
                    .foregroundStyle(Palette.muted)
            }
            HStack(alignment: .bottom, spacing: 10) {
                Button {
                    UIPasteboard.general.string = item.text
                    model.showToast("已复制到剪贴板")
                } label: {
                    Text(item.text)
                        .font(.cn(15, .medium))
                        .lineSpacing(4)
                        .foregroundStyle(Palette.ivory)
                        .multilineTextAlignment(.leading)
                        .lineLimit(6)
                        .frame(maxWidth: .infinity, alignment: .leading)
                        .contentShape(Rectangle())
                }
                .buttonStyle(PressableButtonStyle(scale: 0.99))

                Button(role: .destructive) {
                    model.deleteHistory(id: item.id)
                } label: {
                    Image(systemName: "trash")
                        .font(.system(size: 13, weight: .semibold))
                        .foregroundStyle(Palette.red)
                        .frame(width: 34, height: 34)
                        .background(Circle().fill(Palette.red.opacity(0.10)))
                        .overlay(Circle().stroke(Palette.red.opacity(0.32), lineWidth: 1))
                        .padding(5)
                        .contentShape(Rectangle())
                }
                .buttonStyle(PressableButtonStyle(scale: 0.92))
                .accessibilityLabel("删除")
            }
            .frame(maxWidth: .infinity, alignment: .leading)
        }
        .padding(14)
        .background(
            RoundedRectangle(cornerRadius: 18, style: .continuous)
                .fill(
                    LinearGradient(
                        colors: [Color(hex: 0xfaf3e2).opacity(0.10), Color(hex: 0xfaf3e2).opacity(0.03), Color.black.opacity(0.14)],
                        startPoint: .topLeading,
                        endPoint: .bottomTrailing
                    )
                )
        )
        .overlay(RoundedRectangle(cornerRadius: 18, style: .continuous).stroke(Palette.line, lineWidth: 1))
        .contextMenu {
            Button(role: .destructive) {
                model.deleteHistory(id: item.id)
            } label: {
                Label("删除", systemImage: "trash")
            }
        }
    }

    private var clearButton: some View {
        Button {
            showClearConfirm = true
        } label: {
            Text("清空历史")
                .font(.cn(14, .semibold))
                .tracking(1)
                .foregroundStyle(Palette.red)
                .frame(maxWidth: .infinity)
                .frame(height: 44)
                .background(RoundedRectangle(cornerRadius: 14, style: .continuous).fill(Color.white.opacity(0.05)))
                .overlay(RoundedRectangle(cornerRadius: 14, style: .continuous).stroke(Palette.red.opacity(0.35), lineWidth: 1))
        }
        .buttonStyle(PressableButtonStyle())
        .padding(.top, 4)
    }

    private static let dateFormatter: DateFormatter = {
        let formatter = DateFormatter()
        formatter.locale = Locale(identifier: "zh_CN")
        formatter.dateFormat = "MM-dd HH:mm"
        return formatter
    }()
}
