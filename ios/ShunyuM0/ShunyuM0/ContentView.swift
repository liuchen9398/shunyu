import SwiftUI
import AVFoundation

// MARK: - 接口响应

struct UtteranceResponse: Decodable {
    let ok: Bool
    let id: String?
    let raw_text: String?
    let text: String?
    let error: String?
    let message: String?
    let sent: Bool?
}

struct HealthResponse: Decodable {
    let ok: Bool
    let version: String?
    let pc_name: String?
    let error: String?
    let message: String?
}

struct CommitResponse: Decodable {
    let ok: Bool
    let sent: Bool?
    let error: String?
    let message: String?
}

// MARK: - ViewModel

@MainActor
final class M0ViewModel: NSObject, ObservableObject, AVAudioRecorderDelegate {
    @AppStorage("host") var host: String = "192.168.1.201"
    @AppStorage("port") var port: String = "17890"
    @AppStorage("token") var token: String = ""

    @Published var status: String = "未连接"
    @Published var isConnected = false
    @Published var isRecording = false
    @Published var isProcessing = false
    @Published var resultText: String = ""
    @Published var rawText: String = ""
    @Published var pendingId: String? = nil
    @Published var sent = false
    @Published var errorMessage: String? = nil

    private var recorder: AVAudioRecorder?
    private var recordingURL: URL?

    private var baseURL: String {
        let h = host.trimmingCharacters(in: .whitespacesAndNewlines)
        let p = port.trimmingCharacters(in: .whitespacesAndNewlines)
        return "http://\(h):\(p)"
    }

    private func request(
        _ path: String,
        method: String = "GET",
        contentType: String? = nil,
        body: Data? = nil,
        timeout: TimeInterval = 20
    ) async throws -> (Data, HTTPURLResponse) {
        guard let url = URL(string: baseURL + path) else {
            throw NSError(domain: "Shunyu", code: -1, userInfo: [NSLocalizedDescriptionKey: "地址无效：请检查电脑 IP 与端口"])
        }
        var req = URLRequest(url: url)
        req.httpMethod = method
        req.timeoutInterval = timeout
        req.setValue(token.trimmingCharacters(in: .whitespacesAndNewlines), forHTTPHeaderField: "X-Pair-Token")
        if let contentType {
            req.setValue(contentType, forHTTPHeaderField: "Content-Type")
        }
        req.httpBody = body
        let (data, response) = try await URLSession.shared.data(for: req)
        guard let http = response as? HTTPURLResponse else {
            throw NSError(domain: "Shunyu", code: -2, userInfo: [NSLocalizedDescriptionKey: "无响应"])
        }
        return (data, http)
    }

    func checkHealth() async {
        errorMessage = nil
        status = "连接中…"
        do {
            let (data, http) = try await request("/api/health")
            let decoded = try JSONDecoder().decode(HealthResponse.self, from: data)
            if http.statusCode == 200, decoded.ok {
                isConnected = true
                status = "已连接 · \(decoded.pc_name ?? "电脑")"
            } else {
                isConnected = false
                status = "未连接"
                errorMessage = decoded.message ?? "配对 Token 无效或服务不可用（HTTP \(http.statusCode)）"
            }
        } catch {
            isConnected = false
            status = "未连接"
            errorMessage = "连接失败：\(error.localizedDescription)"
        }
    }

    func startRecording() {
        guard !isRecording, !isProcessing else { return }
        errorMessage = nil
        AVAudioSession.sharedInstance().requestRecordPermission { [weak self] granted in
            guard let self else { return }
            if granted {
                Task { @MainActor in self.beginRecording() }
            } else {
                Task { @MainActor in
                    self.errorMessage = "没有麦克风权限：请在系统设置中允许“瞬语 M0”使用麦克风"
                }
            }
        }
    }

    private func beginRecording() {
        do {
            let session = AVAudioSession.sharedInstance()
            try session.setCategory(.record, mode: .default, options: [])
            try session.setActive(true)
            let url = FileManager.default.temporaryDirectory
                .appendingPathComponent("shunyu_m0_\(UUID().uuidString).wav")
            let settings: [String: Any] = [
                AVFormatIDKey: Int(kAudioFormatLinearPCM),
                AVSampleRateKey: 16000.0,
                AVNumberOfChannelsKey: 1,
                AVLinearPCMBitDepthKey: 16,
                AVLinearPCMIsFloatKey: false,
                AVLinearPCMIsBigEndianKey: false
            ]
            let r = try AVAudioRecorder(url: url, settings: settings)
            r.delegate = self
            r.isMeteringEnabled = true
            r.prepareToRecord()
            guard r.record() else {
                errorMessage = "录音启动失败"
                return
            }
            recorder = r
            recordingURL = url
            isRecording = true
            status = "录音中… 松手上传"
            resultText = ""
            rawText = ""
            pendingId = nil
            sent = false
        } catch {
            errorMessage = "录音失败：\(error.localizedDescription)"
        }
    }

    func stopRecordingAndUpload() {
        guard isRecording, let r = recorder else { return }
        r.stop()
        recorder = nil
        isRecording = false
        try? AVAudioSession.sharedInstance().setActive(false, options: .notifyOthersOnDeactivation)
        guard let url = recordingURL, let data = try? Data(contentsOf: url) else {
            errorMessage = "读取录音失败"
            return
        }
        isProcessing = true
        status = "上传识别中…"
        Task { await upload(data: data) }
    }

    func cancelRecording() {
        guard isRecording else { return }
        recorder?.stop()
        recorder = nil
        isRecording = false
        try? AVAudioSession.sharedInstance().setActive(false, options: .notifyOthersOnDeactivation)
        status = isConnected ? "已取消" : "未连接"
    }

    private func upload(data: Data) async {
        defer { isProcessing = false }
        do {
            let (respData, http) = try await request(
                "/api/utterance?mode=light&auto_send=0",
                method: "POST",
                contentType: "audio/wav",
                body: data,
                timeout: 60
            )
            let decoded = try JSONDecoder().decode(UtteranceResponse.self, from: respData)
            if http.statusCode == 200, decoded.ok, let text = decoded.text {
                rawText = decoded.raw_text ?? ""
                resultText = text
                pendingId = decoded.id
                status = "识别完成 · 点“发送到电脑”"
            } else {
                errorMessage = decoded.message ?? "识别失败（HTTP \(http.statusCode)）"
                status = isConnected ? "识别失败" : "未连接"
            }
        } catch {
            errorMessage = "上传失败：\(error.localizedDescription)"
            status = "处理失败"
        }
    }

    func commitPending() async {
        guard let id = pendingId, !isProcessing else { return }
        isProcessing = true
        status = "发送中…"
        defer { isProcessing = false }
        do {
            let body = try JSONSerialization.data(withJSONObject: ["id": id])
            let (respData, http) = try await request(
                "/api/commit",
                method: "POST",
                contentType: "application/json",
                body: body
            )
            let decoded = try JSONDecoder().decode(CommitResponse.self, from: respData)
            if http.statusCode == 200, decoded.ok, decoded.sent == true {
                sent = true
                pendingId = nil
                status = "已发送到电脑"
            } else {
                errorMessage = decoded.message ?? "发送失败（HTTP \(http.statusCode)）"
                status = "发送失败"
            }
        } catch {
            errorMessage = "发送失败：\(error.localizedDescription)"
            status = "发送失败"
        }
    }

    func resetDraft() {
        resultText = ""
        rawText = ""
        pendingId = nil
        sent = false
        errorMessage = nil
        status = isConnected ? "已连接 · 待命" : "未连接"
    }

    nonisolated func audioRecorderDidFinishRecording(_ recorder: AVAudioRecorder, successfully flag: Bool) {
        if !flag {
            Task { @MainActor in
                self.errorMessage = "录音未成功完成"
            }
        }
    }
}

// MARK: - 界面（M0 调试界面，视觉沿用规划稿的暗色 + 象牙白 + 琥珀）

struct ContentView: View {
    @StateObject private var vm = M0ViewModel()
    @State private var dragOffset: CGFloat = 0
    private let cancelThreshold: CGFloat = 70

    private let bg = Color(red: 0.067, green: 0.094, blue: 0.078)
    private let ivory = Color(red: 0.941, green: 0.910, blue: 0.831)
    private let amber = Color(red: 1.0, green: 0.608, blue: 0.239)

    var body: some View {
        ZStack {
            bg.ignoresSafeArea()
            ScrollView {
                VStack(spacing: 14) {
                    VStack(spacing: 4) {
                        Text("瞬语")
                            .font(.system(size: 26, weight: .bold))
                            .tracking(8)
                            .foregroundStyle(ivory)
                        Text("M0 技术验证 · 手机麦克风 → Windows 输入框")
                            .font(.caption)
                            .foregroundStyle(.secondary)
                    }
                    .padding(.top, 8)

                    // 连接配置
                    VStack(alignment: .leading, spacing: 10) {
                        Text("电脑连接")
                            .font(.headline)
                            .foregroundStyle(ivory)
                        HStack(spacing: 8) {
                            TextField("电脑 IP", text: $vm.host)
                                .keyboardType(.numbersAndPunctuation)
                                .textInputAutocapitalization(.never)
                                .autocorrectionDisabled()
                                .textFieldStyle(.roundedBorder)
                            TextField("端口", text: $vm.port)
                                .keyboardType(.numberPad)
                                .textFieldStyle(.roundedBorder)
                                .frame(width: 76)
                        }
                        TextField("配对 Token", text: $vm.token)
                            .textInputAutocapitalization(.never)
                            .autocorrectionDisabled()
                            .textFieldStyle(.roundedBorder)
                            .font(.system(.footnote, design: .monospaced))
                        HStack(spacing: 8) {
                            Circle()
                                .fill(vm.isConnected ? Color.green : Color.gray)
                                .frame(width: 8, height: 8)
                            Text(vm.status)
                                .font(.footnote)
                                .lineLimit(2)
                            Spacer()
                            Button("测试连接") {
                                Task { await vm.checkHealth() }
                            }
                            .buttonStyle(.borderedProminent)
                            .tint(amber)
                        }
                        if let err = vm.errorMessage {
                            Text(err)
                                .font(.footnote)
                                .foregroundStyle(.red)
                        }
                    }
                    .cardStyle()

                    // 结果
                    VStack(alignment: .leading, spacing: 8) {
                        Text("识别结果")
                            .font(.headline)
                            .foregroundStyle(ivory)
                        if vm.resultText.isEmpty {
                            Text("按住下方按钮说话，松手上传识别")
                                .font(.subheadline)
                                .foregroundStyle(.secondary)
                        } else {
                            Text(vm.resultText)
                                .font(.title3.weight(.semibold))
                                .foregroundStyle(ivory)
                                .textSelection(.enabled)
                            if !vm.rawText.isEmpty && vm.rawText != vm.resultText {
                                Text("原始：\(vm.rawText)")
                                    .font(.footnote)
                                    .foregroundStyle(.secondary)
                            }
                            if vm.sent {
                                Label("已输入到电脑当前光标", systemImage: "checkmark.circle.fill")
                                    .font(.footnote)
                                    .foregroundStyle(.green)
                            }
                        }
                    }
                    .frame(maxWidth: .infinity, alignment: .leading)
                    .cardStyle()

                    // PTT 按钮
                    pttButton
                        .padding(.top, 6)

                    Text("按住说话 · 松手识别 · 上滑取消")
                        .font(.footnote)
                        .foregroundStyle(.secondary)

                    HStack(spacing: 12) {
                        Button {
                            vm.resetDraft()
                        } label: {
                            Label("重说", systemImage: "arrow.counterclockwise")
                                .frame(maxWidth: .infinity)
                        }
                        .buttonStyle(.bordered)
                        .controlSize(.large)

                        Button {
                            Task { await vm.commitPending() }
                        } label: {
                            Label("发送到电脑", systemImage: "paperplane.fill")
                                .frame(maxWidth: .infinity)
                        }
                        .buttonStyle(.borderedProminent)
                        .tint(amber)
                        .controlSize(.large)
                        .disabled(vm.pendingId == nil || vm.isProcessing)
                    }
                    .padding(.top, 4)
                }
                .padding(20)
            }
        }
        .task { await vm.checkHealth() }
    }

    private var pttButton: some View {
        ZStack {
            Circle()
                .fill(vm.isRecording ? amber : Color(red: 0.945, green: 0.910, blue: 0.835))
                .frame(width: 196, height: 196)
                .overlay(
                    Circle()
                        .stroke(Color.white.opacity(vm.isRecording ? 0.55 : 0.8), lineWidth: 2)
                        .padding(4)
                )
                .shadow(color: .black.opacity(0.45), radius: 18, y: 10)
            VStack(spacing: 4) {
                Image(systemName: "mic.fill")
                    .font(.title2)
                Text(vm.isRecording ? (dragOffset < -cancelThreshold ? "松开取消" : "松开结束") : "按住说话")
                    .font(.title3.bold())
                Text("PTT")
                    .font(.caption2)
                    .tracking(4)
                    .opacity(0.55)
            }
            .foregroundStyle(Color(red: 0.18, green: 0.14, blue: 0.08))
        }
        .scaleEffect(vm.isRecording ? 0.96 : 1.0)
        .animation(.easeOut(duration: 0.12), value: vm.isRecording)
        .gesture(
            DragGesture(minimumDistance: 0)
                .onChanged { value in
                    dragOffset = value.translation.height
                    if !vm.isRecording, !vm.isProcessing, vm.pendingId == nil, !vm.sent {
                        vm.startRecording()
                    }
                }
                .onEnded { value in
                    let cancelled = value.translation.height < -cancelThreshold
                    dragOffset = 0
                    if vm.isRecording {
                        if cancelled {
                            vm.cancelRecording()
                        } else {
                            vm.stopRecordingAndUpload()
                        }
                    }
                }
        )
    }
}

private extension View {
    func cardStyle() -> some View {
        self
            .padding(16)
            .background(
                RoundedRectangle(cornerRadius: 20, style: .continuous)
                    .fill(Color.white.opacity(0.06))
            )
            .overlay(
                RoundedRectangle(cornerRadius: 20, style: .continuous)
                    .stroke(Color.white.opacity(0.12), lineWidth: 1)
            )
    }
}
