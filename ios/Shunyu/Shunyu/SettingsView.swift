import SwiftUI
import UIKit

/// 设置页：采用原生 iOS 最基础的分组表单样式（Form + NavigationStack），
/// 白底/浅灰分组与暗色模式跟随系统外观（不再使用复古暗色皮肤）。
struct SettingsView: View {
    @EnvironmentObject var model: AppModel
    @State private var showUnpairConfirm = false
    @State private var showVoiceInfo = false

    var body: some View {
        NavigationStack {
            Form {
                deviceSection
                inputSection
                experienceSection
                aboutSection
            }
            .navigationTitle("设置")
            .navigationBarTitleDisplayMode(.inline)
            .toolbar {
                ToolbarItem(placement: .topBarLeading) {
                    Button {
                        model.closeSettings()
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
        .alert("移除配对？", isPresented: $showUnpairConfirm) {
            Button("移除", role: .destructive) { model.unpair() }
            Button("取消", role: .cancel) { }
        } message: {
            Text("会清除手机上的配对信息，需要重新扫描电脑端二维码才能继续使用。")
        }
        .alert("语音口令", isPresented: $showVoiceInfo) {
            Button("知道了", role: .cancel) { }
        } message: {
            Text("说“换行”插入换行，“新段落”插入空行，“删除上一句”丢弃刚说的最后一句。")
        }
    }

    // MARK: - 设备

    private var deviceSection: some View {
        Section("已连接电脑") {
            HStack(spacing: 12) {
                Image(systemName: "desktopcomputer")
                    .font(.title3)
                    .foregroundStyle(.secondary)
                    .frame(width: 28)
                VStack(alignment: .leading, spacing: 2) {
                    Text(model.pcName)
                        .font(.body.weight(.medium))
                        .foregroundStyle(.primary)
                        .lineLimit(1)
                    Text(model.addressText)
                        .font(.footnote)
                        .foregroundStyle(.secondary)
                }
                Spacer(minLength: 8)
                HStack(spacing: 5) {
                    Circle()
                        .fill(statusColor)
                        .frame(width: 8, height: 8)
                    Text(statusText)
                        .font(.subheadline)
                        .foregroundStyle(.secondary)
                }
            }
            .padding(.vertical, 2)
            Button("重新扫码配对") {
                model.openRescanPairing()
            }
            Button("移除配对", role: .destructive) {
                showUnpairConfirm = true
            }
        }
    }

    private var statusColor: Color {
        if model.connecting { return .orange }
        return model.connected ? .green : .secondary
    }

    private var statusText: String {
        if model.connecting { return "连接中" }
        return model.connected ? "在线" : "未连接"
    }

    // MARK: - 输入

    private var sendDirectBinding: Binding<Bool> {
        Binding(
            get: { model.sendDirect },
            set: { newValue in
                if newValue != model.sendDirect { model.toggleSendDirect() }
            }
        )
    }

    private var cleanModeBinding: Binding<String> {
        Binding(
            get: { model.cleanMode },
            set: { newValue in
                if newValue != model.cleanMode { model.cycleCleanMode() }
            }
        )
    }

    private var templateBinding: Binding<String> {
        Binding(
            get: { model.template },
            set: { newValue in
                if newValue != model.template { model.setTemplate(newValue) }
            }
        )
    }

    private var inputSection: some View {
        Section("输入") {
            Picker("发送模式", selection: sendDirectBinding) {
                Text("预览确认").tag(false)
                Text("直发").tag(true)
            }
            .pickerStyle(.navigationLink)

            Picker("整理强度", selection: cleanModeBinding) {
                Text("轻整理").tag("light")
                Text("原样直发").tag("raw")
            }
            .pickerStyle(.navigationLink)

            if model.templates.isEmpty {
                Button {
                    model.showToast(model.connected ? "电脑端暂未配置模板" : "连接电脑后可选择场景模板")
                } label: {
                    valueRow(title: "场景模板", value: model.templateValueText)
                }
            } else {
                Picker("场景模板", selection: templateBinding) {
                    Text("不套用").tag("")
                    ForEach(model.templates) { tpl in
                        Text(tpl.name).tag(tpl.id)
                    }
                }
                .pickerStyle(.navigationLink)
            }

            LabeledContent("语言", value: "中文普通话")

            Button {
                showVoiceInfo = true
            } label: {
                valueRow(title: "语音口令", value: "换行 / 新段落")
            }
        }
    }

    // MARK: - 体验

    private var soundBinding: Binding<Bool> {
        Binding(
            get: { model.soundEnabled },
            set: { newValue in
                if newValue != model.soundEnabled { model.toggleSound() }
            }
        )
    }

    private var experienceSection: some View {
        Section("体验") {
            Toggle("保持屏幕常亮", isOn: $model.keepScreenOn)
            Toggle("触觉反馈", isOn: $model.hapticsEnabled)
            Toggle("音效反馈", isOn: soundBinding)
            Button {
                model.openHistory()
            } label: {
                valueRow(title: "保留历史记录", value: model.keepHistory ? "20 条" : "已关闭")
            }
        }
    }

    // MARK: - 关于

    private var aboutSection: some View {
        Section {
            LabeledContent("版本", value: "0.10.4 · 体验版")
            LabeledContent("型号", value: "SHUNYU SY-01")
        } header: {
            Text("关于")
        } footer: {
            Text("语音识别在局域网完成")
        }
    }

    // MARK: - 行

    /// 可点击行的标签：主色标题 + 右侧次级值 + 系统三级灰 chevron（与系统设置行一致）。
    private func valueRow(title: String, value: String) -> some View {
        HStack(spacing: 8) {
            Text(title)
                .foregroundStyle(.primary)
            Spacer(minLength: 12)
            Text(value)
                .foregroundStyle(.secondary)
                .lineLimit(1)
            Image(systemName: "chevron.right")
                .font(.system(size: 13, weight: .semibold))
                .foregroundStyle(Color(.tertiaryLabel))
        }
        .contentShape(Rectangle())
    }
}
