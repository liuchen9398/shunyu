import AVFoundation
import SwiftUI
import UIKit

enum PairingMode {
    case initial
    case reScan
}

struct PairingView: View {
    let mode: PairingMode

    @EnvironmentObject var model: AppModel
    @State private var cameraStatus: AVAuthorizationStatus = AVCaptureDevice.authorizationStatus(for: .video)
    @State private var scanMessage: String = ""
    @State private var lastScan: String = ""
    @State private var showManual: Bool = false
    @State private var manualHost: String = ""
    @State private var manualPort: String = "17890"
    @State private var manualToken: String = ""
    @State private var manualError: String = ""

    var body: some View {
        ScrollView {
            VStack(spacing: 16) {
                header
                if mode == .reScan, let current = model.pairing {
                    currentCard(current)
                }
                scannerCard
                hintBlock
                manualSection
            }
            .padding(.horizontal, 24)
            .padding(.top, 10)
            .padding(.bottom, 34)
        }
        .scrollDismissesKeyboard(.interactively)
        .onAppear { prefill() }
        .task { await prepareCamera() }
    }

    // MARK: - 顶部

    @ViewBuilder
    private var header: some View {
        if mode == .reScan {
            ZStack {
                HStack {
                    Button {
                        model.closeRescanPairing()
                    } label: {
                        HStack(spacing: 5) {
                            Image(systemName: "chevron.left")
                                .font(.system(size: 14, weight: .bold))
                            Text("返回")
                                .font(.cn(14, .semibold))
                                .tracking(1)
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
                Text("重新扫码配对")
                    .font(.cn(20, .bold))
                    .tracking(2)
                    .foregroundStyle(Palette.ivory)
            }
            .frame(height: 46)
            .padding(.top, 4)
        } else {
            VStack(spacing: 7) {
                HStack(spacing: 8) {
                    ScrewView()
                    Text("瞬语")
                        .font(.cn(22, .bold))
                        .tracking(4)
                        .foregroundStyle(Palette.ivory)
                    Text("SHUNYU")
                        .font(.tech(9.5, .semibold))
                        .tracking(3)
                        .foregroundStyle(Palette.brass)
                }
                Text("连接电脑")
                    .font(.cn(28, .bold))
                    .tracking(4)
                    .foregroundStyle(Palette.ivory)
                    .padding(.top, 6)
                Text("扫描 Windows 电脑端「配对新设备」里的二维码")
                    .font(.cn(12.5, .medium))
                    .tracking(0.8)
                    .foregroundStyle(Palette.muted)
                    .multilineTextAlignment(.center)
            }
            .padding(.top, 14)
            .padding(.bottom, 2)
        }
    }

    private func currentCard(_ cfg: PairConfig) -> some View {
        GlassCard(cornerRadius: 22) {
            HStack(spacing: 12) {
                Image(systemName: "desktopcomputer")
                    .font(.system(size: 18, weight: .semibold))
                    .foregroundStyle(Palette.ivory)
                    .frame(width: 42, height: 42)
                    .background(RoundedRectangle(cornerRadius: 13, style: .continuous).fill(Color.white.opacity(0.06)))
                    .overlay(RoundedRectangle(cornerRadius: 13, style: .continuous).stroke(Palette.line, lineWidth: 1))
                VStack(alignment: .leading, spacing: 2) {
                    Text(model.pcName)
                        .font(.cn(15, .bold))
                        .foregroundStyle(Palette.ivory)
                        .lineLimit(1)
                    Text(cfg.addressText)
                        .font(.tech(11, .medium))
                        .foregroundStyle(Palette.muted)
                }
                Spacer(minLength: 6)
                HStack(spacing: 5) {
                    Circle()
                        .fill(model.connected ? Palette.green : (model.connecting ? Palette.yellow : Palette.dim))
                        .frame(width: 7, height: 7)
                    Text(model.connected ? "在线" : (model.connecting ? "连接中" : "未连接"))
                        .font(.cn(12.5, .semibold))
                        .foregroundStyle(model.connected ? Palette.green : Palette.muted)
                }
            }
            .padding(.horizontal, 14)
            .padding(.vertical, 12)
        }
    }

    // MARK: - 扫码区

    private var scannerCard: some View {
        ZStack {
            Color(hex: 0x0b100e)
            if cameraStatus == .authorized {
                QRScannerView { code in
                    handleScan(code)
                }
                RoundedRectangle(cornerRadius: 18, style: .continuous)
                    .stroke(Palette.ivory.opacity(0.9), lineWidth: 2.5)
                    .frame(width: 196, height: 196)
                    .shadow(color: Palette.amber.opacity(0.22), radius: 10)
                    .allowsHitTesting(false)
            } else {
                cameraPlaceholder
            }
        }
        .frame(height: 310)
        .clipShape(RoundedRectangle(cornerRadius: 26, style: .continuous))
        .overlay(RoundedRectangle(cornerRadius: 26, style: .continuous).stroke(Palette.line, lineWidth: 1))
        .shadow(color: .black.opacity(0.35), radius: 12, x: 0, y: 8)
    }

    @ViewBuilder
    private var cameraPlaceholder: some View {
        if cameraStatus == .notDetermined {
            VStack(spacing: 10) {
                ProgressView()
                    .progressViewStyle(.circular)
                    .tint(Palette.amber)
                Text("正在请求相机权限…")
                    .font(.cn(13, .medium))
                    .foregroundStyle(Palette.muted)
            }
        } else {
            VStack(spacing: 10) {
                Image(systemName: "camera.fill")
                    .font(.system(size: 30, weight: .semibold))
                    .foregroundStyle(Palette.muted)
                Text("没有相机权限")
                    .font(.cn(15, .semibold))
                    .foregroundStyle(Palette.ivory)
                Text("请在系统设置里允许「瞬语」使用相机，或使用下方的手动输入。")
                    .font(.cn(12, .medium))
                    .foregroundStyle(Palette.muted)
                    .multilineTextAlignment(.center)
                    .padding(.horizontal, 34)
                Button {
                    if let url = URL(string: UIApplication.openSettingsURLString) {
                        UIApplication.shared.open(url)
                    }
                } label: {
                    Text("去系统设置")
                        .font(.cn(13, .semibold))
                        .foregroundStyle(Palette.ink)
                        .padding(.horizontal, 18)
                        .frame(height: 36)
                        .background(Capsule().fill(Palette.amber))
                }
                .buttonStyle(.plain)
                .padding(.top, 4)
            }
        }
    }

    private var hintBlock: some View {
        VStack(spacing: 6) {
            Text("对准电脑端「配对新设备」窗口里的二维码")
                .font(.cn(13, .semibold))
                .tracking(0.6)
                .foregroundStyle(Palette.ivorySoft)
                .multilineTextAlignment(.center)
            Text("手机和电脑需要在同一个 Wi‑Fi 下，电脑端「瞬语」正在运行。")
                .font(.cn(11.5, .medium))
                .foregroundStyle(Palette.muted)
                .multilineTextAlignment(.center)
            if !scanMessage.isEmpty {
                Text(scanMessage)
                    .font(.cn(12, .semibold))
                    .foregroundStyle(Palette.amber)
                    .multilineTextAlignment(.center)
                    .padding(.top, 2)
            }
        }
    }

    // MARK: - 手动输入

    private var manualSection: some View {
        VStack(spacing: 12) {
            Button {
                withAnimation(.easeInOut(duration: 0.2)) {
                    showManual.toggle()
                }
            } label: {
                HStack(spacing: 6) {
                    Image(systemName: "keyboard")
                        .font(.system(size: 13, weight: .semibold))
                    Text(showManual ? "收起手动输入" : "手动输入连接信息")
                        .font(.cn(13, .semibold))
                        .tracking(0.5)
                    Image(systemName: showManual ? "chevron.up" : "chevron.down")
                        .font(.system(size: 11, weight: .bold))
                }
                .foregroundStyle(Palette.brassHi)
                .frame(maxWidth: .infinity)
                .frame(height: 44)
                .background(RoundedRectangle(cornerRadius: 14, style: .continuous).fill(Color.white.opacity(0.06)))
                .overlay(RoundedRectangle(cornerRadius: 14, style: .continuous).stroke(Palette.line, lineWidth: 1))
            }
            .buttonStyle(.plain)

            if showManual {
                GlassCard(cornerRadius: 22) {
                    VStack(alignment: .leading, spacing: 10) {
                        fieldLabel("电脑 IP")
                        GlassField(placeholder: "例如 192.168.1.201", text: $manualHost, keyboard: .numbersAndPunctuation)
                        HStack(alignment: .bottom, spacing: 10) {
                            VStack(alignment: .leading, spacing: 6) {
                                fieldLabel("端口")
                                GlassField(placeholder: "17890", text: $manualPort, keyboard: .numberPad)
                            }
                            .frame(width: 92)
                            VStack(alignment: .leading, spacing: 6) {
                                fieldLabel("配对 Token")
                                GlassField(placeholder: "电脑端显示的 32 位配对码", text: $manualToken, keyboard: .asciiCapable)
                            }
                        }
                        if !manualError.isEmpty {
                            Text(manualError)
                                .font(.cn(11.5, .semibold))
                                .foregroundStyle(Palette.amber)
                        }
                        Button {
                            saveManual()
                        } label: {
                            PrimaryActionLabel(title: "保存并连接", icon: "link")
                        }
                        .buttonStyle(.plain)
                        .padding(.top, 2)
                    }
                    .padding(14)
                }
            }
        }
    }

    private func fieldLabel(_ text: String) -> some View {
        Text(text)
            .font(.cn(11, .medium))
            .tracking(1)
            .foregroundStyle(Palette.muted)
    }

    // MARK: - 动作

    private func prepareCamera() async {
        let status = AVCaptureDevice.authorizationStatus(for: .video)
        if status == .notDetermined {
            let granted = await AVCaptureDevice.requestAccess(for: .video)
            cameraStatus = granted ? .authorized : .denied
        } else {
            cameraStatus = status
        }
    }

    private func prefill() {
        if let cfg = model.pairing {
            manualHost = cfg.host
            manualPort = String(cfg.port)
            manualToken = cfg.token
        }
    }

    private func handleScan(_ code: String) {
        if code == lastScan { return }
        lastScan = code
        Task { @MainActor in
            try? await Task.sleep(nanoseconds: 2_500_000_000)
            if self.lastScan == code { self.lastScan = "" }
        }
        if let config = PairURI.parse(code) {
            scanMessage = ""
            model.savePairing(config)
        } else {
            scanMessage = "二维码内容不是瞬语的配对链接，请对准电脑端「配对新设备」窗口"
        }
    }

    private func saveManual() {
        let host = manualHost.trimmingCharacters(in: .whitespacesAndNewlines)
        let token = manualToken.trimmingCharacters(in: .whitespacesAndNewlines)
        let portText = manualPort.trimmingCharacters(in: .whitespacesAndNewlines)
        guard !host.isEmpty, !host.contains(" "), !host.contains("/") else {
            manualError = "请填写电脑的局域网 IP（例如 192.168.1.201）"
            return
        }
        guard let port = Int(portText), port > 0, port <= 65535 else {
            manualError = "端口需为 1–65535 的整数（默认 17890）"
            return
        }
        guard !token.isEmpty else {
            manualError = "请填写电脑端显示的配对 Token"
            return
        }
        manualError = ""
        let name = model.pairing?.name ?? "电脑"
        model.savePairing(PairConfig(host: host, port: port, token: token, name: name))
    }
}

struct GlassField: View {
    let placeholder: String
    @Binding var text: String
    var keyboard: UIKeyboardType = .default

    var body: some View {
        TextField(placeholder, text: $text)
            .keyboardType(keyboard)
            .textInputAutocapitalization(.never)
            .autocorrectionDisabled(true)
            .foregroundStyle(Palette.ivory)
            .tint(Palette.amber)
            .font(.cn(14, .medium))
            .padding(.horizontal, 12)
            .frame(height: 42)
            .background(RoundedRectangle(cornerRadius: 12, style: .continuous).fill(Color.black.opacity(0.25)))
            .overlay(RoundedRectangle(cornerRadius: 12, style: .continuous).stroke(Palette.line, lineWidth: 1))
    }
}
