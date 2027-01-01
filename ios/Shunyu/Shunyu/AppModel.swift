import AVFoundation
import Combine
import Foundation
import SwiftUI
import UIKit
import Vision

/// 实时电平单独用 ObservableObject 承载，避免 20Hz 的麦克风电平变化驱动整个首页重算。
final class AudioLevelModel: ObservableObject {
    @Published var level: Float = 0
}

@MainActor
final class AppModel: ObservableObject {
    // MARK: - 配对与连接
    @Published var pairing: PairConfig?
    @Published var connected = false
    @Published var connecting = false
    @Published var pairingInvalid = false
    @Published var pcPaused = false
    @Published var pcName = "电脑"
    @Published var templates: [TemplateInfo] = []
    @Published var showSettings = false
    @Published var showHistory = false
    @Published var showSend = false
    @Published var showPairing = false

    // MARK: - 状态机
    @Published var phase: Phase = .idle
    @Published var isPressing = false
    @Published var inCancelZone = false
    @Published var elapsed: TimeInterval = 0
    /// 麦克风电平（独立对象，仅 Grille / LevelBars 观察）。
    let meter = AudioLevelModel()
    var level: Float {
        get { meter.level }
        set { meter.level = newValue }
    }
    @Published var currentText = ""
    @Published var resultMode = "light"
    @Published var isCommitting = false
    /// 单次录音时长上限（秒）：来自电脑端 /api/health 的 long_max_seconds（长语音 300 秒；旧电脑回退 max_seconds）。
    @Published var recordLimit: TimeInterval = 60
    @Published var errorMessage: String?
    @Published var errorKind: ErrorKind = .none
    @Published var toast = ""
    /// 每次 toast 自增，相同文案也能重新触发出入场动画。
    @Published var toastSeq = 0

    // MARK: - 设置（写入 UserDefaults）
    @Published var sendDirect: Bool {
        didSet { defaults.set(sendDirect, forKey: Keys.sendDirect) }
    }
    @Published var cleanMode: String {
        didSet { defaults.set(cleanMode, forKey: Keys.cleanMode) }
    }
    @Published var keepScreenOn: Bool {
        didSet {
            defaults.set(keepScreenOn, forKey: Keys.keepScreenOn)
            updateIdleTimer()
        }
    }
    @Published var hapticsEnabled: Bool {
        didSet { defaults.set(hapticsEnabled, forKey: Keys.hapticsEnabled) }
    }
    @Published var soundEnabled: Bool {
        didSet { defaults.set(soundEnabled, forKey: Keys.soundEnabled) }
    }
    @Published var keepHistory: Bool {
        didSet {
            defaults.set(keepHistory, forKey: Keys.keepHistory)
            if !keepHistory {
                history = []
                persistHistory()
            } else {
                persistHistory()
            }
        }
    }
    /// 场景模板 id（空 = 不套用）；模板列表由电脑端 /api/health 下发。
    @Published var template: String {
        didSet { defaults.set(template, forKey: Keys.template) }
    }

    // MARK: - 历史
    @Published var history: [HistoryItem] = []

    // MARK: - 文本与媒体投送
    @Published var sendDraft = ""
    @Published var isSendingText = false
    @Published var isSendingMedia = false
    @Published var isRecognizing = false
    @Published var outbox: [OutboxItem] = []
    var outboxCount: Int { outbox.count }

    // MARK: - 私有
    let deviceId: String
    private let defaults = UserDefaults.standard
    private var recorder: AVAudioRecorder?
    private var recordingURL: URL?
    private var timer: Timer?
    private var recordingStart = Date()
    private var pendingId: String?
    private var resultUid: String?
    private var errorRetry: RetryAction = .none
    private var pressToken = 0
    private var toastTask: Task<Void, Never>?
    private var sentResetTask: Task<Void, Never>?
    private var interruptionObserver: NSObjectProtocol?
    private let cancelThreshold: CGFloat = 70
    private var connectedTicks = 0
    private var flushingOutbox = false
    private let discovery = BonjourDiscovery()
    private var discovering = false
    private var lastDiscoveryAt = Date.distantPast
    private static let pageAnimation = Motion.page
    // 常驻触觉生成器（避免每次新建实例造成延迟）
    private let hapticLight = UIImpactFeedbackGenerator(style: .light)
    private let hapticMedium = UIImpactFeedbackGenerator(style: .medium)
    private let hapticRigid = UIImpactFeedbackGenerator(style: .rigid)
    private let hapticNotify = UINotificationFeedbackGenerator()

    private enum Keys {
        static let sendDirect = "sendDirect"
        static let cleanMode = "cleanMode"
        static let keepScreenOn = "keepScreenOn"
        static let hapticsEnabled = "hapticsEnabled"
        static let soundEnabled = "soundEnabled"
        static let keepHistory = "keepHistory"
        static let history = "history"
        static let template = "template"
    }

    private enum HapticKind {
        case light, medium, rigid, success, error, warning
    }

    // MARK: - 初始化

    init() {
        let d = UserDefaults.standard
        let loaded = PairingStore.load()
        self.pairing = loaded
        self.pcName = loaded?.name ?? "电脑"
        self.deviceId = SharedStore.deviceId()
        self.sendDirect = d.bool(forKey: Keys.sendDirect)
        self.cleanMode = d.string(forKey: Keys.cleanMode) ?? "light"
        self.keepScreenOn = d.object(forKey: Keys.keepScreenOn) as? Bool ?? true
        self.hapticsEnabled = d.object(forKey: Keys.hapticsEnabled) as? Bool ?? true
        self.soundEnabled = d.object(forKey: Keys.soundEnabled) as? Bool ?? true
        self.keepHistory = d.object(forKey: Keys.keepHistory) as? Bool ?? true
        self.template = d.string(forKey: Keys.template) ?? ""
        if self.keepHistory, let data = d.data(forKey: Keys.history),
           let items = try? JSONDecoder().decode([HistoryItem].self, from: data) {
            self.history = Array(items.prefix(20))
        }
        self.outbox = SharedStore.loadOutbox()
        self.interruptionObserver = NotificationCenter.default.addObserver(
            forName: AVAudioSession.interruptionNotification,
            object: nil,
            queue: .main
        ) { [weak self] note in
            guard let raw = note.userInfo?[AVAudioSessionInterruptionTypeKey] as? UInt,
                  let type = AVAudioSession.InterruptionType(rawValue: raw),
                  type == .began else { return }
            Task { @MainActor [weak self] in
                self?.handleInterruption()
            }
        }
    }

    // MARK: - 计算属性

    var addressText: String { pairing?.addressText ?? "" }
    var modeLabel: String { cleanMode == "raw" ? "原样" : "轻整理" }
    var resultModeLabel: String { resultMode == "raw" ? "原样" : "轻整理" }
    var isTokenError: Bool { errorKind == .token || pairingInvalid }
    var templateName: String? {
        guard !template.isEmpty else { return nil }
        return templates.first(where: { $0.id == template })?.name
    }
    var templateValueText: String { template.isEmpty ? "不套用" : (templateName ?? "已选择模板") }

    var canRetry: Bool {
        switch errorRetry {
        case .none: return false
        case .upload, .commit, .health: return true
        }
    }

    var connectionText: String {
        if connecting { return "连接中…" }
        if pairingInvalid { return "配对已失效 · 点此重扫" }
        if connected { return pcPaused ? "已连接 · \(pcName) · 已暂停" : "已连接 · \(pcName)" }
        return "未连接 · 点此重试"
    }

    var metaText: String {
        let tpl = templateName.map { "\($0) · " } ?? ""
        switch phase {
        case .preview, .sent:
            return "\(tpl)\(resultModeLabel) · \(currentText.count) 字"
        case .error:
            return isTokenError ? "配对失效" : "出错了"
        default:
            return "\(tpl)\(modeLabel) · 中文"
        }
    }

    var pttCaption: String {
        switch phase {
        case .idle: return sendDirect ? "松手上滑取消 · 直发模式" : "松手上滑取消 · 默认预览确认"
        case .recording: return inCancelZone ? "松开取消（不发送）" : "松手结束 · 上滑取消"
        case .processing: return "正在上传识别…"
        case .preview: return "按住重新说话"
        case .sent: return "已输入到当前光标"
        case .error: return "按住重新说话"
        }
    }

    // MARK: - 配对与连接

    private func makeClient() -> APIClient? {
        guard let cfg = pairing else { return nil }
        return APIClient(config: cfg, deviceId: deviceId)
    }

    func bootstrap() {
        updateIdleTimer()
        prepareHaptics()
        if pairing != nil { checkHealth() }
    }

    // MARK: - 页面导航（统一带过渡动画）

    func openSettings() {
        guard !isPressing else { return }
        withAnimation(Self.pageAnimation) { showSettings = true }
    }

    func closeSettings() {
        withAnimation(Self.pageAnimation) { showSettings = false }
    }

    func openHistory() {
        withAnimation(Self.pageAnimation) { showHistory = true }
    }

    func closeHistory() {
        withAnimation(Self.pageAnimation) { showHistory = false }
    }

    func openSend() {
        guard !isPressing, phase != .recording, phase != .processing else { return }
        withAnimation(Self.pageAnimation) { showSend = true }
        flushOutboxIfNeeded()
    }

    func closeSend() {
        withAnimation(Self.pageAnimation) { showSend = false }
    }

    func openRescanPairing() {
        withAnimation(Self.pageAnimation) { showPairing = true }
    }

    func closeRescanPairing() {
        withAnimation(Self.pageAnimation) { showPairing = false }
    }

    func checkHealth() {
        if pairingInvalid {
            openRescanPairing()
            return
        }
        Task { _ = await refreshHealth(announceFailure: false) }
    }

    private func isTransportError(_ error: Error) -> Bool {
        if let e = error as? ShunyuError, case .transport = e { return true }
        return false
    }

    private func isBadTokenError(_ error: Error) -> Bool {
        guard let e = error as? ShunyuError, case .http(_, let code, _) = e else { return false }
        return code == "bad_token"
    }

    @discardableResult
    private func refreshHealth(announceFailure: Bool = false) async -> Bool {
        guard let cfg = pairing, let client = makeClient() else {
            connected = false
            return false
        }
        if connecting { return connected }
        connecting = true
        defer { connecting = false }
        for attempt in 0..<2 {
            do {
                let info = try await client.health()
                applyHealth(info, fallbackName: cfg.name)
                flushOutboxIfNeeded()
                return true
            } catch {
                if isBadTokenError(error) {
                    connected = false
                    pairingInvalid = true
                    pcPaused = false
                    if announceFailure { showToast("配对已失效，请重新扫码配对") }
                    return false
                }
                // 第一次连接失败时先尝试 mDNS 重新定位电脑（电脑 IP 变化后旧地址不可达），
                // 找到并验证成功后立即返回，不必在旧地址上再等一次超时。
                if attempt == 0, isTransportError(error) {
                    if await rediscoverPairedPC() { return true }
                    try? await Task.sleep(nanoseconds: 450_000_000)
                    continue
                }
                break
            }
        }
        // 电脑 IP 变化 / 换 Wi-Fi：通过 mDNS 重新定位已配对电脑，并用已保存 Token 验证
        if await rediscoverPairedPC() {
            return true
        }
        connected = false
        pcPaused = false
        if announceFailure {
            showToast(pairingInvalid ? "配对已失效，请重新扫码配对" : "已保存配对，但暂时连不上电脑")
        }
        return false
    }

    private func applyHealth(_ info: HealthInfo, fallbackName: String) {
        connected = true
        pairingInvalid = false
        pcPaused = info.paused ?? false
        if let name = info.pc_name, !name.isEmpty {
            pcName = name
        } else {
            pcName = fallbackName
        }
        if let long = info.long_max_seconds, long > 0 {
            recordLimit = TimeInterval(min(max(long, 10), 900))
        } else if let m = info.max_seconds, m > 0 {
            recordLimit = TimeInterval(min(max(m, 10), 900))
        }
        if let list = info.templates {
            templates = list
            if !template.isEmpty && !list.contains(where: { $0.id == template }) {
                template = ""
            }
        }
    }

    /// 已配对电脑的 IP 变化后，通过 mDNS（`_shunyu._tcp.`）重新发现并用已保存 Token 验证身份。
    /// `force` 为 true 时跳过 15 秒节流（用于上传前失败重试等需要立即重连的场景）。
    private func rediscoverPairedPC(force: Bool = false) async -> Bool {
        guard let cfg = pairing, !pairingInvalid, !discovering else { return false }
        let now = Date()
        if !force, now.timeIntervalSince(lastDiscoveryAt) <= 15 { return false }
        lastDiscoveryAt = now
        discovering = true
        defer { discovering = false }
        let candidates = await discovery.discoverCandidates(timeout: 2.2)
        for c in candidates {
            if c.host == cfg.host && c.port == cfg.port { continue }
            var updated = cfg
            updated.host = c.host
            updated.port = c.port
            let client = APIClient(config: updated, deviceId: deviceId)
            if let info = try? await client.health(timeout: 1.5) {
                pairing = updated
                PairingStore.save(updated)
                applyHealth(info, fallbackName: updated.name)
                flushOutboxIfNeeded()
                return true
            }
        }
        return false
    }

    func periodicReconnect() {
        guard pairing != nil, !connecting, phase != .processing, phase != .recording else { return }
        if pairingInvalid { return }
        if !connected {
            connectedTicks = 0
            Task { _ = await refreshHealth() }
            return
        }
        // 已连接时每 30 秒（5 个 6 秒周期）轻量刷新一次，同步暂停/模板变化
        connectedTicks += 1
        if connectedTicks >= 5 {
            connectedTicks = 0
            Task { _ = await refreshHealth() }
        }
    }

    func savePairing(_ config: PairConfig) {
        withAnimation(.easeInOut(duration: 0.3)) {
            pairing = config
            showPairing = false
        }
        PairingStore.save(config)
        pcName = config.name
        connected = false
        pairingInvalid = false
        pcPaused = false
        lastDiscoveryAt = Date.distantPast
        resetToIdle()
        haptic(.success)
        sound(.sent)
        Task { _ = await refreshHealth(announceFailure: true) }
    }

    func unpair() {
        if phase == .recording { cancelRecording(withToast: false) }
        sentResetTask?.cancel()
        sentResetTask = nil
        PairingStore.clear()
        withAnimation(Self.pageAnimation) {
            pairing = nil
            showSettings = false
            showHistory = false
            showSend = false
            showPairing = false
        }
        connected = false
        connecting = false
        pairingInvalid = false
        pcPaused = false
        templates = []
        template = ""
        outbox = []
        persistOutbox()
        sendDraft = ""
        isSendingText = false
        resetToIdle()
        showToast("已移除配对")
    }

    func setTemplate(_ id: String) {
        template = id
        haptic(.light)
    }

    func resetToIdle() {
        sentResetTask?.cancel()
        sentResetTask = nil
        phase = .idle
        currentText = ""
        pendingId = nil
        resultUid = nil
        errorMessage = nil
        errorKind = .none
        errorRetry = .none
        isPressing = false
        inCancelZone = false
        elapsed = 0
        level = 0
        isCommitting = false
        updateIdleTimer()
    }

    func dismissError() {
        resetToIdle()
        haptic(.light)
    }

    // MARK: - 设置操作

    func toggleSendDirect() {
        guard phase != .recording, phase != .processing else { return }
        sendDirect.toggle()
        haptic(.light)
    }

    func cycleCleanMode() {
        cleanMode = cleanMode == "light" ? "raw" : "light"
        haptic(.light)
    }

    func toggleHaptics() {
        hapticsEnabled.toggle()
    }

    func toggleSound() {
        soundEnabled.toggle()
        if soundEnabled {
            sound(.preview)
        }
    }

    // MARK: - 历史

    private func persistHistory() {
        if keepHistory, let data = try? JSONEncoder().encode(history) {
            defaults.set(data, forKey: Keys.history)
        } else {
            defaults.removeObject(forKey: Keys.history)
        }
    }

    private func historyAddOrUpdate(id: String, text: String, mode: String, sent: Bool) {
        guard keepHistory else { return }
        var items = history
        if let idx = items.firstIndex(where: { $0.id == id }) {
            items[idx].text = text
            items[idx].sent = sent
            items[idx].mode = mode
            items[idx].date = Date()
        } else {
            items.insert(HistoryItem(id: id, text: text, date: Date(), sent: sent, mode: mode), at: 0)
        }
        history = Array(items.prefix(20))
        persistHistory()
    }

    private func historyMarkSent(id: String, text: String) {
        guard keepHistory else { return }
        var items = history
        guard let idx = items.firstIndex(where: { $0.id == id }) else { return }
        items[idx].text = text
        items[idx].sent = true
        history = items
        persistHistory()
    }

    private func historyRemove(id: String) {
        guard keepHistory else { return }
        let items = history.filter { $0.id != id }
        if items.count != history.count {
            history = items
            persistHistory()
        }
    }

    func setKeepHistory(_ value: Bool) {
        keepHistory = value
    }

    func clearHistory() {
        history = []
        persistHistory()
        showToast("历史已清空")
    }

    /// 单条删除手机端记录（仅本机历史，不影响电脑端记录）。
    func deleteHistory(id: String) {
        guard keepHistory, history.contains(where: { $0.id == id }) else { return }
        withAnimation(Motion.state) {
            history.removeAll { $0.id == id }
        }
        persistHistory()
        showToast("已删除")
    }

    // MARK: - 文本投送

    private func persistOutbox() {
        SharedStore.saveOutbox(outbox)
    }

    private func enqueueOutbox(_ text: String) {
        outbox.append(OutboxItem(id: UUID().uuidString, text: text, createdAt: Date()))
        persistOutbox()
    }

    private func sendDidSucceed(text: String, id: String?) {
        connected = true
        historyAddOrUpdate(id: id ?? UUID().uuidString, text: text, mode: "raw", sent: true)
    }

    func sendDraftText() {
        guard !isSendingText else { return }
        let text = sendDraft.trimmingCharacters(in: .whitespacesAndNewlines)
        guard !text.isEmpty else { return }
        guard makeClient() != nil else {
            showToast("还没有配对电脑，请重新扫码")
            return
        }
        isSendingText = true
        haptic(.light)
        Task { @MainActor [weak self] in
            guard let self else { return }
            defer { self.isSendingText = false }
            do {
                // 电脑 IP 变化后先自动重新定位，再发送文本
                guard await self.ensureReachableForUpload(), let liveClient = self.makeClient() else {
                    throw ShunyuError.transport("未连接到电脑")
                }
                let res = try await liveClient.sendText(text: text, mode: "raw", autoSend: true)
                if res.sent == true {
                    self.sendDidSucceed(text: res.text ?? text, id: res.id)
                    self.haptic(.success)
                    self.sound(.sent)
                    self.showToast("已发送到电脑")
                } else {
                    let message = res.message ?? "粘贴失败，请检查电脑焦点窗口"
                    self.historyAddOrUpdate(id: res.id ?? UUID().uuidString, text: res.text ?? text, mode: "raw", sent: false)
                    self.haptic(.warning)
                    self.sound(.error)
                    self.showToast(message)
                }
                self.sendDraft = ""
            } catch {
                let kind = self.classify(error)
                if kind == .network {
                    self.connected = false
                    self.enqueueOutbox(text)
                    self.sendDraft = ""
                    self.haptic(.warning)
                    self.sound(.cancel)
                    self.showToast("已排队，连接电脑后自动发送")
                } else if kind == .token {
                    self.connected = false
                    self.pairingInvalid = true
                    self.haptic(.error)
                    self.sound(.error)
                    self.showToast("配对已失效，请重新扫码配对")
                } else {
                    self.haptic(.error)
                    self.sound(.error)
                    self.showToast(self.describe(error))
                }

            }
        }
    }

    func flushOutboxIfNeeded() {
        guard !outbox.isEmpty, !flushingOutbox, !pairingInvalid, let client = makeClient() else { return }
        flushingOutbox = true
        Task { @MainActor [weak self] in
            guard let self else { return }
            defer { self.flushingOutbox = false }
            var sentAny = false
            while let item = self.outbox.first {
                do {
                    let res = try await client.sendText(text: item.text, mode: "raw", autoSend: true)
                    self.outbox.removeAll { $0.id == item.id }
                    self.persistOutbox()
                    if res.sent == true {
                        self.sendDidSucceed(text: res.text ?? item.text, id: res.id ?? item.id)
                        sentAny = true
                    } else {
                        self.historyAddOrUpdate(id: res.id ?? item.id, text: res.text ?? item.text, mode: "raw", sent: false)
                        self.showToast(res.message ?? "粘贴失败，请检查电脑焦点窗口")
                    }
                } catch {
                    let kind = self.classify(error)
                    if kind == .token {
                        self.pairingInvalid = true
                        self.connected = false
                    } else if kind == .network {
                        self.connected = false
                    }
                    break
                }
            }
            if sentAny {
                self.haptic(.success)
                self.sound(.sent)
                self.showToast("已发送到电脑")
            }
        }
    }

    // MARK: - 图片 / 扫描 / OCR 投送

    private func handleMediaError(_ error: Error) {
        let kind = classify(error)
        if kind == .network {
            connected = false
        } else if kind == .token {
            connected = false
            pairingInvalid = true
        }
        haptic(.error)
        sound(.error)
        if kind == .token {
            showToast("配对已失效，请重新扫码配对")
        } else {
            showToast(describe(error))
        }
    }

    private func uploadMedia(data: Data, mime: String, filename: String, paste: Bool) {
        guard !isSendingMedia else { return }
        guard makeClient() != nil else {
            showToast("还没有配对电脑，请重新扫码")
            return
        }
        isSendingMedia = true
        haptic(.light)
        Task { @MainActor [weak self] in
            guard let self else { return }
            defer { self.isSendingMedia = false }
            guard await self.ensureReachableForUpload() else {
                self.handleMediaError(ShunyuError.transport("未连接到电脑，请确认手机与电脑在同一 Wi‑Fi，并检查电脑端是否正常运行"))
                return
            }
            var rediscovered = false
            while true {
                guard let liveClient = self.makeClient() else { return }
                do {
                    _ = try await liveClient.uploadMedia(data: data, mime: mime, filename: filename, paste: paste)
                    self.connected = true
                    self.haptic(.success)
                    self.sound(.sent)
                    self.showToast("已发送到电脑")
                    return
                } catch {
                    let kind = self.classify(error)
                    // 上传途中电脑 IP 变化/网络切换：重新发现电脑后用已保存 Token 重试一次
                    if kind == .network, !rediscovered, await self.rediscoverPairedPC(force: true) {
                        rediscovered = true
                        continue
                    }
                    self.handleMediaError(error)
                    return
                }
            }
        }
    }

    private func resizedPngData(_ image: UIImage, maxDimension: CGFloat = 2000) -> Data? {
        let w = image.size.width
        let h = image.size.height
        guard w > 0, h > 0 else { return nil }
        let scale = min(1, maxDimension / max(w, h))
        if scale >= 1 {
            return image.pngData()
        }
        let target = CGSize(width: (w * scale).rounded(), height: (h * scale).rounded())
        let format = UIGraphicsImageRendererFormat()
        format.scale = 1
        let renderer = UIGraphicsImageRenderer(size: target, format: format)
        let resized = renderer.image { _ in
            image.draw(in: CGRect(origin: .zero, size: target))
        }
        return resized.pngData()
    }

    func sendImage(_ image: UIImage) {
        guard let png = resizedPngData(image) else { return }
        uploadMedia(data: png, mime: "image/png", filename: "image.png", paste: true)
    }

    private func makeScanPdf(_ images: [UIImage]) -> Data? {
        let pageRect = CGRect(x: 0, y: 0, width: 595.2, height: 841.8)
        let format = UIGraphicsPDFRendererFormat()
        let renderer = UIGraphicsPDFRenderer(bounds: pageRect, format: format)
        return renderer.pdfData { ctx in
            for image in images {
                ctx.beginPage()
                let w = image.size.width
                let h = image.size.height
                guard w > 0, h > 0 else { continue }
                let scale = min(pageRect.width / w, pageRect.height / h)
                let size = CGSize(width: w * scale, height: h * scale)
                let origin = CGPoint(x: (pageRect.width - size.width) / 2, y: (pageRect.height - size.height) / 2)
                image.draw(in: CGRect(origin: origin, size: size))
            }
        }
    }

    func sendScan(_ images: [UIImage]) {
        guard !images.isEmpty else { return }
        if images.count == 1 {
            sendImage(images[0])
            return
        }
        guard let pdf = makeScanPdf(images) else { return }
        uploadMedia(data: pdf, mime: "application/pdf", filename: "scan.pdf", paste: false)
    }

    func recognizeText(from image: UIImage) {
        guard let cg = image.cgImage else { return }
        guard !isRecognizing else { return }
        isRecognizing = true
        haptic(.light)
        Task.detached(priority: .userInitiated) { [weak self] in
            let request = VNRecognizeTextRequest()
            request.recognitionLevel = .accurate
            request.recognitionLanguages = ["zh-Hans", "en-US"]
            request.usesLanguageCorrection = true
            let handler = VNImageRequestHandler(cgImage: cg, options: [:])
            try? handler.perform([request])
            var lines: [String] = []
            for obs in (request.results ?? []) {
                if let top = obs.topCandidates(1).first {
                    lines.append(top.string)
                }
            }
            let text = lines.joined(separator: "\n").trimmingCharacters(in: .whitespacesAndNewlines)
            await MainActor.run { [weak self] in
                guard let self else { return }
                self.isRecognizing = false
                if text.isEmpty {
                    self.haptic(.warning)
                    self.sound(.error)
                    self.showToast("没有可发送的文本")
                } else {
                    self.sendDraft = text
                    self.haptic(.success)
                    self.sound(.preview)
                }
            }
        }
    }

    // MARK: - Toast / 触觉 / 常亮

    func showToast(_ message: String) {
        toast = message
        toastSeq &+= 1
        toastTask?.cancel()
        // 时长随字数增加，长提示（如粘贴失败原因）保证读得完
        let seconds = min(4.0, 1.9 + Double(message.count) * 0.03)
        toastTask = Task { @MainActor [weak self] in
            try? await Task.sleep(nanoseconds: UInt64(seconds * 1_000_000_000))
            guard let self, !Task.isCancelled else { return }
            if self.toast == message { self.toast = "" }
        }
    }

    func prepareHaptics() {
        hapticLight.prepare()
        hapticRigid.prepare()
        hapticNotify.prepare()
    }

    private func haptic(_ kind: HapticKind) {
        guard hapticsEnabled else { return }
        switch kind {
        case .light:
            hapticLight.impactOccurred()
            hapticLight.prepare()
        case .medium:
            hapticMedium.impactOccurred()
            hapticMedium.prepare()
        case .rigid:
            hapticRigid.impactOccurred()
            hapticRigid.prepare()
        case .success:
            hapticNotify.notificationOccurred(.success)
            hapticNotify.prepare()
        case .error:
            hapticNotify.notificationOccurred(.error)
            hapticNotify.prepare()
        case .warning:
            hapticNotify.notificationOccurred(.warning)
            hapticNotify.prepare()
        }
    }

    /// 音效反馈（独立于触觉开关；由 `SoundFeedback` 合成短提示音）。
    private func sound(_ cue: SoundFeedback.Cue) {
        guard soundEnabled else { return }
        SoundFeedback.shared.play(cue)
    }

    private func updateIdleTimer() {
        let shouldStayOn = keepScreenOn || phase == .recording || phase == .processing
        UIApplication.shared.isIdleTimerDisabled = shouldStayOn
    }

    // MARK: - PTT 手势

    func pttChanged(_ translation: CGSize) {
        switch phase {
        case .idle, .preview, .sent, .error:
            if !isPressing { beginPress() }
        case .recording:
            let inZone = translation.height < -cancelThreshold
            if inZone != inCancelZone {
                inCancelZone = inZone
                haptic(inZone ? .rigid : .light)
            }
        case .processing:
            break
        }
    }

    func pttEnded(_ translation: CGSize) {
        guard phase == .recording else {
            if isPressing {
                isPressing = false
                pressToken += 1
                showToast("按住说话")
            }
            return
        }
        let cancelled = translation.height < -cancelThreshold || inCancelZone
        inCancelZone = false
        if cancelled {
            cancelRecording(withToast: true)
        } else {
            finishRecordingAndUpload()
        }
    }

    private func beginPress() {
        guard pairing != nil else { return }
        pressToken += 1
        let token = pressToken
        isPressing = true
        errorMessage = nil
        haptic(.light)

        switch phase {
        case .preview:
            discardPreviewShared()
        case .sent:
            sentResetTask?.cancel()
            sentResetTask = nil
            phase = .idle
            currentText = ""
            pendingId = nil
            resultUid = nil
        case .error:
            phase = .idle
            errorMessage = nil
            errorKind = .none
            errorRetry = .none
        default:
            break
        }

        Task { @MainActor [weak self] in
            let granted = await AVAudioApplication.requestRecordPermission()
            guard let self, self.pressToken == token, self.isPressing else { return }
            if granted {
                self.startRecorder()
            } else {
                self.isPressing = false
                self.setError("没有麦克风权限，请在系统设置里允许“瞬语”使用麦克风", kind: .server, retry: .none)
            }
        }
    }

    // MARK: - 预览 / 提交 / 重试

    private func discardPreviewShared() {
        if let id = pendingId {
            let client = makeClient()
            Task { await client?.cancel(id: id) }
            historyRemove(id: id)
        }
        pendingId = nil
        resultUid = nil
        currentText = ""
        errorMessage = nil
        errorKind = .none
        errorRetry = .none
        phase = .idle
        updateIdleTimer()
    }

    func discardPreview() {
        guard phase == .preview, !isCommitting else { return }
        discardPreviewShared()
        haptic(.light)
    }

    func commitPending() {
        guard let id = pendingId, phase == .preview, !isCommitting else { return }
        let edited = currentText.trimmingCharacters(in: .whitespacesAndNewlines)
        guard !edited.isEmpty else { return }
        isCommitting = true
        errorMessage = nil
        haptic(.light)
        Task { @MainActor [weak self] in
            guard let self else { return }
            defer { self.isCommitting = false }
            guard let client = self.makeClient() else {
                self.setError("还没有配对电脑，请重新扫码", kind: .token, retry: .none)
                return
            }
            do {
                let res = try await client.commit(id: id, text: edited)
                if res.ok != false && res.sent == true {
                    self.currentText = edited
                    self.pendingId = nil
                    self.errorMessage = nil
                    self.errorKind = .none
                    self.errorRetry = .none
                    self.phase = .sent
                    self.connected = true
                    if let uid = self.resultUid { self.historyMarkSent(id: uid, text: edited) }
                    self.haptic(.success)
                    self.sound(.sent)
                    self.scheduleSentReset()
                    self.updateIdleTimer()
                } else {
                    let message = res.message ?? "粘贴失败，请检查电脑焦点窗口"
                    self.errorMessage = message
                    self.errorKind = .server
                    self.errorRetry = .commit(id)
                    self.showToast(message)
                    self.haptic(.error)
                    self.sound(.error)
                }
            } catch {
                let kind = self.classify(error)
                let message = self.describe(error)
                if kind == .token {
                    self.setError(message, kind: .token, retry: .none)
                } else {
                    if kind == .network { self.connected = false }
                    self.errorMessage = message
                    self.errorKind = .server
                    self.errorRetry = .commit(id)
                    self.showToast(message)
                    self.haptic(.error)
                    self.sound(.error)
                    self.updateIdleTimer()
                }
            }
        }
    }

    func retryLastAction() {
        switch errorRetry {
        case .none:
            return
        case .health:
            phase = .idle
            errorMessage = nil
            errorKind = .none
            errorRetry = .none
            checkHealth()
        case .upload(let data):
            let mode = cleanMode
            let direct = sendDirect
            errorMessage = nil
            errorKind = .none
            phase = .processing
            updateIdleTimer()
            Task { @MainActor [weak self] in
                await self?.performUpload(data, mode: mode, direct: direct)
            }
        case .commit(let id):
            if phase == .error {
                pendingId = id
                errorMessage = nil
                errorKind = .none
                phase = .preview
                commitPending()
            } else {
                commitPending()
            }
        }
    }

    private func scheduleSentReset() {
        sentResetTask?.cancel()
        sentResetTask = Task { @MainActor [weak self] in
            try? await Task.sleep(nanoseconds: 2_000_000_000)
            guard let self, !Task.isCancelled, self.phase == .sent else { return }
            self.phase = .idle
            self.currentText = ""
            self.pendingId = nil
            self.resultUid = nil
            self.elapsed = 0
            self.updateIdleTimer()
        }
    }

    // MARK: - 上传与错误映射

    /// 上传前快速确认电脑可达：先对当前地址做一次短超时 health 探活；
    /// 不可达时立即通过 mDNS 重新发现已配对电脑（电脑 IP 变化后自动切换新地址）。
    /// 返回 true 时 `pairing` 已更新到可用地址（或电脑可达但 Token 失效，交给后续请求返回 401）。
    private func ensureReachableForUpload() async -> Bool {
        guard let cfg = pairing else { return false }
        if let client = makeClient() {
            do {
                let info = try await client.health(timeout: 2.0)
                applyHealth(info, fallbackName: cfg.name)
                connected = true
                pairingInvalid = false
                return true
            } catch {
                // 电脑可达但 Token 失效：立即交给上传请求处理（直接返回 401，不重发现）
                if isBadTokenError(error) { return true }
            }
        }
        // 若后台正有一次 mDNS 发现在进行，等它结束（最多约 3 秒）再看结果
        var waited = 0
        while discovering && waited < 60 {
            try? await Task.sleep(nanoseconds: 50_000_000)
            waited += 1
        }
        if await rediscoverPairedPC(force: true) {
            return true
        }
        connected = false
        return false
    }

    private func performUpload(_ data: Data, mode: String, direct: Bool) async {
        guard makeClient() != nil else {
            setError("还没有配对电脑，请先扫描电脑二维码", kind: .token, retry: .none)
            return
        }
        // 先确认电脑可达，避免旧 IP 上的一次语音请求白等 120 秒才报超时
        guard await ensureReachableForUpload() else {
            setError("未连接到电脑，请确认手机与电脑在同一 Wi‑Fi，并检查电脑端是否正常运行", kind: .network, retry: .upload(data))
            return
        }
        var rediscovered = false
        while true {
            guard let client = makeClient() else {
                setError("还没有配对电脑，请先扫描电脑二维码", kind: .token, retry: .none)
                return
            }
            do {
                let res = try await client.utterance(wav: data, mode: mode, autoSend: direct, template: template)
                handleUploadResult(res, data: data, mode: mode, direct: direct)
                return
            } catch {
                let kind = classify(error)
                // 上传途中电脑 IP 变化/网络切换：重新发现电脑后用已保存 Token 重试一次
                if kind == .network, !rediscovered, await rediscoverPairedPC(force: true) {
                    rediscovered = true
                    continue
                }
                setError(describe(error), kind: kind, retry: .upload(data))
                return
            }
        }
    }

    private func handleUploadResult(_ res: UtteranceResponse, data: Data, mode: String, direct: Bool) {
        guard let text = res.text, !text.isEmpty else {
            setError("识别失败，请再说一次", kind: .recognition, retry: .upload(data))
            return
        }
        connected = true
        currentText = text
        resultMode = res.mode ?? mode
        pendingId = res.id
        resultUid = res.id ?? UUID().uuidString
        let uid = resultUid ?? UUID().uuidString
        let sent = res.sent == true

        if direct && sent {
            errorMessage = nil
            errorKind = .none
            errorRetry = .none
            phase = .sent
            historyAddOrUpdate(id: uid, text: text, mode: resultMode, sent: true)
            haptic(.success)
            sound(.sent)
            scheduleSentReset()
        } else if direct {
            // 直发但电脑端粘贴失败：回到预览，可点“发送”重试
            errorMessage = res.message ?? "自动粘贴失败，可点“发送”重试"
            errorKind = .server
            if let rid = res.id {
                errorRetry = .commit(rid)
            } else {
                errorRetry = .upload(data)
            }
            phase = .preview
            historyAddOrUpdate(id: uid, text: text, mode: resultMode, sent: false)
            haptic(.warning)
            sound(.error)
        } else {
            errorMessage = nil
            errorKind = .none
            if let rid = res.id {
                errorRetry = .commit(rid)
            } else {
                errorRetry = .none
            }
            phase = .preview
            historyAddOrUpdate(id: uid, text: text, mode: resultMode, sent: false)
            haptic(.light)
            sound(.preview)
        }
        updateIdleTimer()
    }

    private func classify(_ error: Error) -> ErrorKind {
        guard let e = error as? ShunyuError else { return .server }
        switch e {
        case .transport:
            return .network
        case .decoding:
            return .server
        case .http(_, let code, _):
            switch code {
            case "bad_token": return .token
            case "paused": return .paused
            case "busy": return .busy
            case "empty_text", "invalid_audio", "audio_too_large": return .recognition
            default: return .server
            }
        }
    }

    private func describe(_ error: Error) -> String {
        guard let e = error as? ShunyuError else {
            return "出错了：\(error.localizedDescription)"
        }
        switch e {
        case .transport(let message):
            return message
        case .decoding:
            return "电脑返回了无法识别的数据"
        case .http(let status, let code, let message):
            if let message, !message.isEmpty { return message }
            switch code {
            case "bad_token": return "配对已失效，请重新扫描电脑二维码"
            case "paused": return "电脑端已暂停接收"
            case "busy": return "电脑正在处理上一条，请稍后重试"
            case "empty_text": return "未识别到有效语音，请再说一次"
            case "invalid_audio": return "音频无效，请重说"
            case "audio_too_large": return "录音太长，请控制在 5 分钟以内"
            case "expired": return "待发送内容已过期，请重说"
            default: return "电脑端出错（HTTP \(status)）"
            }
        }
    }

    private func setError(_ message: String, kind: ErrorKind, retry: RetryAction) {
        sentResetTask?.cancel()
        sentResetTask = nil
        phase = .error
        errorMessage = message
        errorKind = kind
        errorRetry = retry
        isPressing = false
        inCancelZone = false
        elapsed = 0
        level = 0
        if kind == .network || kind == .token { connected = false }
        if kind == .token { pairingInvalid = true }
        if kind == .paused { pcPaused = true }
        haptic(.error)
        sound(.error)
        updateIdleTimer()
    }

    // MARK: - 录音

    private func startRecorder() {
        guard pairing != nil else {
            isPressing = false
            return
        }
        do {
            let session = AVAudioSession.sharedInstance()
            try session.setCategory(.record, mode: .default, options: [])
            try session.setActive(true)
            let url = FileManager.default.temporaryDirectory.appendingPathComponent("shunyu_\(UUID().uuidString).wav")
            let settings: [String: Any] = [
                AVFormatIDKey: Int(kAudioFormatLinearPCM),
                AVSampleRateKey: 16000.0,
                AVNumberOfChannelsKey: 1,
                AVLinearPCMBitDepthKey: 16,
                AVLinearPCMIsFloatKey: false,
                AVLinearPCMIsBigEndianKey: false,
            ]
            let r = try AVAudioRecorder(url: url, settings: settings)
            r.isMeteringEnabled = true
            r.prepareToRecord()
            guard r.record() else {
                isPressing = false
                setError("录音启动失败，请重试", kind: .server, retry: .none)
                return
            }
            recorder = r
            recordingURL = url
            recordingStart = Date()
            elapsed = 0
            level = 0
            inCancelZone = false
            currentText = ""
            pendingId = nil
            resultUid = nil
            errorMessage = nil
            errorKind = .none
            errorRetry = .none
            phase = .recording
            startTimer()
            updateIdleTimer()
        } catch {
            isPressing = false
            setError("录音失败：\(error.localizedDescription)", kind: .server, retry: .none)
        }
    }

    private func startTimer() {
        stopTimer()
        let t = Timer(timeInterval: 0.05, repeats: true) { [weak self] _ in
            Task { @MainActor [weak self] in
                self?.tick()
            }
        }
        RunLoop.main.add(t, forMode: .common)
        timer = t
    }

    private func stopTimer() {
        timer?.invalidate()
        timer = nil
    }

    private func tick() {
        guard phase == .recording, let r = recorder else { return }
        r.updateMeters()
        let db = r.averagePower(forChannel: 0)
        let norm = max(0, min(1, (db + 50) / 50))
        let raw = Float(max(0.1, norm))
        // 快起慢落：让电平条与喇叭背光平滑跟随音量，保留一点余韵。
        // 只写 AudioLevelModel，不触发 AppModel 的 objectWillChange（首页不跟着 20Hz 重算）。
        let cur = meter.level
        let next = raw > cur ? cur + (raw - cur) * 0.65 : cur + (raw - cur) * 0.16
        meter.level = next
        // 计时只按整秒发布，避免 20Hz 刷新“00:0x”文本
        let now = Date().timeIntervalSince(recordingStart)
        let secs = floor(now)
        if secs != elapsed {
            elapsed = secs
        }
        if now >= recordLimit {
            finishRecordingAndUpload()
        }
    }

    private func deactivateSession() {
        try? AVAudioSession.sharedInstance().setActive(false, options: .notifyOthersOnDeactivation)
    }

    private func cleanupFile(_ url: URL?) {
        guard let url else { return }
        try? FileManager.default.removeItem(at: url)
    }

    private func cancelRecording(withToast: Bool) {
        stopTimer()
        recorder?.stop()
        recorder = nil
        deactivateSession()
        cleanupFile(recordingURL)
        recordingURL = nil
        isPressing = false
        inCancelZone = false
        elapsed = 0
        level = 0
        phase = .idle
        if withToast {
            haptic(.light)
            sound(.cancel)
            showToast("已取消")
        }
        updateIdleTimer()
    }

    private func finishRecordingAndUpload() {
        guard phase == .recording else { return }
        let duration = max(elapsed, Date().timeIntervalSince(recordingStart))
        let url = recordingURL
        stopTimer()
        recorder?.stop()
        recorder = nil
        deactivateSession()
        recordingURL = nil
        isPressing = false
        inCancelZone = false
        level = 0
        guard let url else {
            phase = .idle
            updateIdleTimer()
            return
        }
        let data = try? Data(contentsOf: url)
        cleanupFile(url)
        guard let data, !data.isEmpty else {
            setError("读取录音失败，请重说", kind: .recognition, retry: .none)
            return
        }
        guard duration >= 0.35 else {
            elapsed = 0
            phase = .idle
            haptic(.warning)
            sound(.cancel)
            showToast("按住说话（时间太短）")
            updateIdleTimer()
            return
        }
        let mode = cleanMode
        let direct = sendDirect
        errorMessage = nil
        errorKind = .none
        errorRetry = .upload(data)
        // 松手结束录音：短促“松手音” + 中等触觉，随后进入识别中状态（卡片切换动画）
        haptic(.medium)
        sound(.end)
        phase = .processing
        updateIdleTimer()
        Task { @MainActor [weak self] in
            await self?.performUpload(data, mode: mode, direct: direct)
        }
    }

    private func handleInterruption() {
        if phase == .recording {
            cancelRecording(withToast: false)
            showToast("录音被中断，请重说")
        }
    }

    // MARK: - 前后台

    func appDidBecomeActive() {
        updateIdleTimer()
        // 分享扩展可能向共享离线队列追加了条目，回到前台时同步一次
        let sharedOutbox = SharedStore.loadOutbox()
        if sharedOutbox != outbox {
            outbox = sharedOutbox
        }
        if pairing != nil {
            Task { _ = await refreshHealth() }
        }
    }

    func appDidEnterBackground() {
        if phase == .recording {
            cancelRecording(withToast: false)
            showToast("录音被中断，请重说")
        }
    }
}
