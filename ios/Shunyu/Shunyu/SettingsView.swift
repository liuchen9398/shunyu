import SwiftUI

struct SettingsView: View {
    @EnvironmentObject var model: AppModel
    @State private var showUnpairConfirm = false
    @State private var showVoiceInfo = false
    @State private var showTemplatePicker = false

    var body: some View {
        ScrollView {
            VStack(spacing: 16) {
                header
                group(title: "已连接电脑") { deviceSection }
                group(title: "输入") { inputSection }
                group(title: "体验") { experienceSection }
                group(title: "关于") { aboutSection }
                footer
            }
            .padding(.horizontal, 24)
            .padding(.top, 8)
            .padding(.bottom, 30)
        }
        .alert("移除配对？", isPresented: $showUnpairConfirm) {
            Button("移除", role: .destructive) { model.unpair() }
            Button("取消", role: .cancel) { }
        } message: {
            Text("会清除手机上的配对信息，需要重新扫描电脑端二维码才能继续使用。")
        }
        .alert("语音口令", isPresented: $showVoiceInfo) {
            Button("知道了", role: .cancel) { }
        } message: {
            Text("说“换行”插入换行，“新段落”插入空行，“删除上一句”丢弃刚说的最后一句。口令由电脑端 rules.yaml 控制。")
        }
        .confirmationDialog("场景模板", isPresented: $showTemplatePicker, titleVisibility: .visible) {
            Button("不套用") { model.setTemplate("") }
            ForEach(model.templates) { tpl in
                Button(tpl.name) { model.setTemplate(tpl.id) }
            }
            Button("取消", role: .cancel) { }
        } message: {
            Text("模板由电脑端 rules.yaml 的 templates 定义，套用在整理后的文本外层。")
        }
    }

    // MARK: - 顶部

    private var header: some View {
        ZStack {
            HStack {
                Button {
                    model.closeSettings()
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
            HStack(spacing: 10) {
                Text("设置").font(.cn(22, .bold)).tracking(4).foregroundStyle(Palette.ivory)
                Text("SETTINGS").font(.tech(10, .semibold)).tracking(2.6).foregroundStyle(Palette.brass)
            }
        }
        .frame(height: 44)
        .padding(.top, 4)
    }

    // MARK: - 分组

    private func group<Content: View>(title: String, @ViewBuilder content: @escaping () -> Content) -> some View {
        VStack(alignment: .leading, spacing: 8) {
            HStack(spacing: 10) {
                Text(title)
                    .font(.cn(11, .medium))
                    .tracking(2)
                    .foregroundStyle(Palette.brass)
                Rectangle()
                    .fill(Palette.brass.opacity(0.28))
                    .frame(height: 1)
            }
            .padding(.horizontal, 4)
            GlassCard(cornerRadius: 22) {
                VStack(spacing: 0) {
                    content()
                }
            }
        }
    }

    private var divider: some View {
        Rectangle()
            .fill(Color.white.opacity(0.08))
            .frame(height: 1)
            .padding(.leading, 16)
    }

    // MARK: - 设备

    private var deviceSection: some View {
        VStack(spacing: 0) {
            deviceRow
            divider
            rowButton(title: "重新扫码配对", icon: "qrcode.viewfinder") {
                model.openRescanPairing()
            }
            divider
            rowButton(title: "移除配对", icon: "xmark") {
                showUnpairConfirm = true
            }
        }
    }

    private var deviceRow: some View {
        HStack(spacing: 12) {
            Image(systemName: "desktopcomputer")
                .font(.system(size: 18, weight: .semibold))
                .foregroundStyle(Palette.ivory)
                .frame(width: 46, height: 46)
                .background(RoundedRectangle(cornerRadius: 14, style: .continuous).fill(Color.white.opacity(0.06)))
                .overlay(RoundedRectangle(cornerRadius: 14, style: .continuous).stroke(Palette.line, lineWidth: 1))
            VStack(alignment: .leading, spacing: 3) {
                Text(model.pcName)
                    .font(.cn(16, .bold))
                    .foregroundStyle(Palette.ivory)
                    .lineLimit(1)
                Text(model.addressText)
                    .font(.tech(11.5, .medium))
                    .foregroundStyle(Palette.muted)
            }
            Spacer(minLength: 6)
            HStack(spacing: 5) {
                Circle()
                    .fill(statusColor)
                    .frame(width: 7, height: 7)
                    .shadow(color: statusColor.opacity(model.connected ? 0.6 : 0.0), radius: 3)
                Text(statusText)
                    .font(.cn(13, .semibold))
                    .foregroundStyle(statusColor)
            }
        }
        .padding(.horizontal, 16)
        .frame(height: 72)
    }

    private var statusColor: Color {
        if model.connecting { return Palette.yellow }
        return model.connected ? Palette.green : Palette.dim
    }

    private var statusText: String {
        if model.connecting { return "连接中" }
        return model.connected ? "在线" : "未连接"
    }

    // MARK: - 输入

    private var inputSection: some View {
        VStack(spacing: 0) {
            tapRow(title: "发送模式", value: model.sendDirect ? "直发" : "预览确认") {
                model.toggleSendDirect()
            }
            divider
            tapRow(title: "整理强度", value: model.cleanMode == "raw" ? "原样直发" : "轻整理") {
                model.cycleCleanMode()
            }
            divider
            tapRow(title: "场景模板", value: model.templateValueText) {
                if model.templates.isEmpty {
                    model.showToast(model.connected ? "电脑端暂未配置模板" : "连接电脑后可选择场景模板")
                } else {
                    showTemplatePicker = true
                }
            }
            divider
            plainRow(title: "语言", value: "中文普通话")
            divider
            tapRow(title: "语音口令", value: "换行 / 新段落") {
                showVoiceInfo = true
            }
        }
    }

    // MARK: - 体验

    private var experienceSection: some View {
        VStack(spacing: 0) {
            HStack {
                Text("保持屏幕常亮")
                    .font(.cn(15, .medium))
                    .foregroundStyle(Palette.ivory)
                Spacer()
                Toggle("", isOn: $model.keepScreenOn)
                    .labelsHidden()
                    .tint(Palette.amber)
            }
            .padding(.horizontal, 16)
            .frame(height: 52)
            divider
            tapRow(title: "声音与触觉", value: model.hapticsEnabled ? "触觉" : "关闭") {
                model.toggleHaptics()
            }
            divider
            tapRow(title: "保留历史记录", value: model.keepHistory ? "20 条" : "已关闭") {
                model.openHistory()
            }
        }
    }

    // MARK: - 关于

    private var aboutSection: some View {
        VStack(spacing: 0) {
            plainRow(title: "版本", value: "0.3.0 · 体验版")
            divider
            plainRow(title: "型号", value: "SHUNYU SY-01")
        }
    }

    private var footer: some View {
        VStack(spacing: 6) {
            Text("局域网离线识别 · 音频不出本机网络")
                .font(.cn(11, .medium))
                .tracking(1)
                .foregroundStyle(Palette.muted)
            Text("SHUNYU · 2026")
                .font(.tech(10, .medium))
                .tracking(2.4)
                .foregroundStyle(Palette.dim)
        }
        .padding(.top, 10)
        .frame(maxWidth: .infinity)
    }

    // MARK: - 行

    private func tapRow(title: String, value: String, action: @escaping () -> Void) -> some View {
        Button(action: action) {
            HStack(spacing: 8) {
                Text(title).font(.cn(15, .medium)).foregroundStyle(Palette.ivory)
                Spacer()
                Text(value).font(.cn(14, .regular)).foregroundStyle(Palette.muted)
                Image(systemName: "chevron.right")
                    .font(.system(size: 12, weight: .semibold))
                    .foregroundStyle(Palette.dim)
            }
            .padding(.horizontal, 16)
            .frame(height: 52)
            .contentShape(Rectangle())
        }
        .buttonStyle(.plain)
    }

    private func plainRow(title: String, value: String) -> some View {
        HStack(spacing: 8) {
            Text(title).font(.cn(15, .medium)).foregroundStyle(Palette.ivory)
            Spacer()
            Text(value).font(.cn(14, .regular)).foregroundStyle(Palette.muted)
        }
        .padding(.horizontal, 16)
        .frame(height: 52)
    }

    private func rowButton(title: String, icon: String, action: @escaping () -> Void) -> some View {
        Button(action: action) {
            HStack(spacing: 8) {
                Text(title).font(.cn(15, .medium)).foregroundStyle(Palette.ivory)
                Spacer()
                Image(systemName: icon)
                    .font(.system(size: 15, weight: .semibold))
                    .foregroundStyle(Palette.ivory)
                Image(systemName: "chevron.right")
                    .font(.system(size: 12, weight: .semibold))
                    .foregroundStyle(Palette.dim)
            }
            .padding(.horizontal, 16)
            .frame(height: 52)
            .contentShape(Rectangle())
        }
        .buttonStyle(.plain)
    }
}
