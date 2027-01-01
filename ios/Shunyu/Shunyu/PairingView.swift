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
    @Environment(\.scenePhase) private var scenePhase
    @Environment(\.accessibilityReduceMotion) private var reduceMotion
    @State private var cameraStatus: AVAuthorizationStatus = AVCaptureDevice.authorizationStatus(for: .video)
    @State private var scanMessage: String = ""
    @State private var lastScan: String = ""
    @State private var showManual: Bool = false
    @State private var scanLineDown: Bool = false
    @State private var manualHost: String = ""
    @State private var manualPort: String = "17890"
    @State private var manualToken: String = ""
    @State private var manualError: String = ""

    var body: some View {
        Group {
            if mode == .reScan {
                rescanBody
            } else {
                retroBody
            }
        }
        .scrollDismissesKeyboard(.interactively)
        .onAppear {
            prefill()
            refreshCameraStatus()
        }
        .task { await prepareCamera() }
        .onChange(of: scenePhase) { _, phase in
            if phase == .active { refreshCameraStatus() }
        }
    }

    /// 首次配对：与主页一致的复古皮肤。
    private var retroBody: some View {
        ScrollView {
            VStack(spacing: 16) {
                header
                scannerCard
                if !scanMessage.isEmpty {
                    hintBlock
                        .transition(.opacity.combined(with: .move(edge: .top)))
                }
                manualSection
            }
            .padding(.horizontal, 24)
            .padding(.top, 10)
            .padding(.bottom, 34)
            .animation(Motion.state, value: scanMessage)
        }
    }

    // MARK: - 重新扫码配对（原生 UI）

    private var rescanBody: some View {
        NavigationStack {
            Form {
                if let current = model.pairing {
                    Section {
                        HStack(spacing: 12) {
                            Image(systemName: "desktopcomputer")
                                .font(.title3)
                                .foregroundStyle(.secondary)
                                .frame(width: 28)
                            VStack(alignment: .leading, spacing: 2) {
                                Text(model.pcName)
                                    .font(.body.weight(.medium))
                                    .lineLimit(1)
                                Text(current.addressText)
                                    .font(.footnote)
                                    .foregroundStyle(.secondary)
                            }
                            Spacer(minLength: 8)
                            HStack(spacing: 5) {
                                Circle()
                                    .fill(rescanStatusColor)
                                    .frame(width: 8, height: 8)
                                Text(rescanStatusText)
                                    .font(.subheadline)
                                    .foregroundStyle(.secondary)
                            }
                        }
                    }
                }
                Section {
                    rescanScanner
                }
                if !scanMessage.isEmpty {
                    Section {
                        Text(scanMessage)
                            .font(.footnote)
                            .foregroundStyle(.red)
                    }
                }
                Section {
                    Button(showManual ? "收起手动输入" : "手动输入连接信息") {
                        withAnimation(.easeInOut(duration: 0.2)) {
                            showManual.toggle()
                        }
                    }
                }
                if showManual {
                    Section {
                        LabeledContent("电脑 IP") {
                            TextField("", text: $manualHost)
                                .keyboardType(.numbersAndPunctuation)
                                .textInputAutocapitalization(.never)
                                .autocorrectionDisabled(true)
                                .multilineTextAlignment(.trailing)
                        }
                        LabeledContent("端口") {
                            TextField("17890", text: $manualPort)
                                .keyboardType(.numberPad)
                                .multilineTextAlignment(.trailing)
                        }
                        VStack(alignment: .leading, spacing: 6) {
                            Text("配对 Token")
                                .font(.footnote)
                                .foregroundStyle(.secondary)
                            TextField("电脑端显示的 32 位配对码", text: $manualToken)
                                .keyboardType(.asciiCapable)
                                .textInputAutocapitalization(.never)
                                .autocorrectionDisabled(true)
                        }
                        if !manualError.isEmpty {
                            Text(manualError)
                                .font(.footnote)
                                .foregroundStyle(.red)
                        }
                        Button {
                            saveManual()
                        } label: {
                            Label("保存并连接", systemImage: "link")
                        }
                    }
                }
            }
            .navigationTitle("重新扫码配对")
            .navigationBarTitleDisplayMode(.inline)
            .toolbar {
                ToolbarItem(placement: .topBarLeading) {
                    Button {
                        model.closeRescanPairing()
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
    }

    private var rescanStatusColor: Color {
        if model.connecting { return .orange }
        return model.connected ? .green : .secondary
    }

    private var rescanStatusText: String {
        if model.connecting { return "连接中" }
        return model.connected ? "在线" : "未连接"
    }

    @ViewBuilder
    private var rescanScanner: some View {
        if cameraStatus == .authorized {
            ZStack {
                Color.black
                QRScannerView { code in
                    handleScan(code)
                }
                RoundedRectangle(cornerRadius: 14, style: .continuous)
                    .stroke(Color.white.opacity(0.9), lineWidth: 2.5)
                    .frame(width: 196, height: 196)
                    .allowsHitTesting(false)
            }
            .frame(height: 260)
            .clipShape(RoundedRectangle(cornerRadius: 12, style: .continuous))
        } else if cameraStatus == .notDetermined {
            HStack(spacing: 8) {
                ProgressView()
                Text("正在请求相机权限…")
                    .font(.subheadline)
                    .foregroundStyle(.secondary)
            }
            .frame(maxWidth: .infinity)
            .padding(.vertical, 28)
        } else {
            VStack(spacing: 10) {
                Image(systemName: "camera.fill")
                    .font(.title2)
                    .foregroundStyle(.secondary)
                Text("没有相机权限")
                    .font(.headline)
                Text("请在系统设置里允许「瞬语」使用相机，或使用下方的手动输入。")
                    .font(.footnote)
                    .foregroundStyle(.secondary)
                    .multilineTextAlignment(.center)
                Button("去系统设置") {
                    if let url = URL(string: UIApplication.openSettingsURLString) {
                        UIApplication.shared.open(url)
                    }
                }
                .buttonStyle(.bordered)
                .padding(.top, 2)
            }
            .frame(maxWidth: .infinity)
            .padding(.vertical, 14)
        }
    }

    // MARK: - 顶部

    @ViewBuilder
    private var header: some View {
        if mode == .reScan {
            ZStack {
                HStack {
                    BackButton { model.closeRescanPairing() }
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
                    .overlay(alignment: .top) {
                        if !reduceMotion {
                            LinearGradient(
                                colors: [Palette.amber.opacity(0), Palette.amber.opacity(0.9), Palette.amber.opacity(0)],
                                startPoint: .leading,
                                endPoint: .trailing
                            )
                            .frame(width: 168, height: 2)
                            .offset(y: scanLineDown ? 184 : 12)
                            .animation(.easeInOut(duration: 1.7).repeatForever(autoreverses: true), value: scanLineDown)
                        }
                    }
                    .allowsHitTesting(false)
                    .onAppear { scanLineDown = true }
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
                    .padding(.vertical, 4)
                    .contentShape(Rectangle())
                }
                .buttonStyle(PressableButtonStyle())
                .padding(.top, 4)
            }
        }
    }

    private var hintBlock: some View {
        Text(scanMessage)
            .font(.cn(12, .semibold))
            .foregroundStyle(Palette.amber)
            .multilineTextAlignment(.center)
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
                    Image(systemName: "chevron.down")
                        .font(.system(size: 11, weight: .bold))
                        .rotationEffect(.degrees(showManual ? 180 : 0))
                }
                .foregroundStyle(Palette.brassHi)
                .frame(maxWidth: .infinity)
                .frame(height: 44)
                .background(RoundedRectangle(cornerRadius: 14, style: .continuous).fill(Color.white.opacity(0.06)))
                .overlay(RoundedRectangle(cornerRadius: 14, style: .continuous).stroke(Palette.line, lineWidth: 1))
            }
            .buttonStyle(PressableButtonStyle())

            if showManual {
                GlassCard(cornerRadius: 22) {
                    VStack(alignment: .leading, spacing: 10) {
                        fieldLabel("电脑 IP")
                        GlassField(placeholder: "", text: $manualHost, keyboard: .numbersAndPunctuation)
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
                        .buttonStyle(PressableButtonStyle())
                        .padding(.top, 2)
                    }
                    .padding(14)
                }
                .transition(.opacity.combined(with: .move(edge: .top)))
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

    /// 从系统设置返回后刷新相机权限状态（无需退出重进）。
    private func refreshCameraStatus() {
        let status = AVCaptureDevice.authorizationStatus(for: .video)
        if status != .notDetermined {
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
