import UIKit
import UniformTypeIdentifiers

/// 分享扩展：从任意 App 分享文本/链接/图片/PDF 到已配对电脑；
/// 文本在 PC 不可达时写入共享离线队列，图片/PDF 直接上传（失败显示提示）。
final class ShareViewController: UIViewController {
    private let statusLabel = UILabel()
    private let spinner = UIActivityIndicatorView(style: .medium)
    private let cancelButton = UIButton(type: .system)
    private var finished = false

    private let ivory = UIColor(red: 0xF0 / 255.0, green: 0xE8 / 255.0, blue: 0xD4 / 255.0, alpha: 1)
    private let amber = UIColor(red: 0xFF / 255.0, green: 0x9B / 255.0, blue: 0x3D / 255.0, alpha: 1)

    override func viewDidLoad() {
        super.viewDidLoad()
        view.backgroundColor = UIColor(red: 0x0F / 255.0, green: 0x15 / 255.0, blue: 0x12 / 255.0, alpha: 1)

        spinner.color = amber
        spinner.translatesAutoresizingMaskIntoConstraints = false
        statusLabel.textColor = ivory
        statusLabel.font = .systemFont(ofSize: 15, weight: .medium)
        statusLabel.numberOfLines = 0
        statusLabel.textAlignment = .center
        statusLabel.text = "发送中…"
        statusLabel.translatesAutoresizingMaskIntoConstraints = false
        cancelButton.setTitle("取消", for: .normal)
        cancelButton.setTitleColor(amber, for: .normal)
        cancelButton.titleLabel?.font = .systemFont(ofSize: 15, weight: .semibold)
        cancelButton.isHidden = true
        cancelButton.addTarget(self, action: #selector(cancelTapped), for: .touchUpInside)
        cancelButton.translatesAutoresizingMaskIntoConstraints = false

        view.addSubview(spinner)
        view.addSubview(statusLabel)
        view.addSubview(cancelButton)
        NSLayoutConstraint.activate([
            spinner.centerXAnchor.constraint(equalTo: view.centerXAnchor),
            spinner.centerYAnchor.constraint(equalTo: view.centerYAnchor, constant: -36),
            statusLabel.topAnchor.constraint(equalTo: spinner.bottomAnchor, constant: 16),
            statusLabel.leadingAnchor.constraint(equalTo: view.leadingAnchor, constant: 28),
            statusLabel.trailingAnchor.constraint(equalTo: view.trailingAnchor, constant: -28),
            cancelButton.topAnchor.constraint(equalTo: statusLabel.bottomAnchor, constant: 18),
            cancelButton.centerXAnchor.constraint(equalTo: view.centerXAnchor),
            cancelButton.heightAnchor.constraint(equalToConstant: 36),
            cancelButton.widthAnchor.constraint(greaterThanOrEqualToConstant: 96),
        ])

        spinner.startAnimating()
        extractPayload()
    }

    private func makeClient() -> APIClient? {
        guard let pairing = SharedStore.loadPairing() else {
            fail("还没有配对电脑，请先扫描电脑二维码")
            return nil
        }
        return APIClient(config: pairing, deviceId: SharedStore.deviceId())
    }

    // MARK: - 提取分享内容

    private func extractPayload() {
        guard let items = extensionContext?.inputItems as? [NSExtensionItem] else {
            fail("没有可发送的文本")
            return
        }
        let providers = items.flatMap { $0.attachments ?? [] }

        if let p = providers.first(where: { $0.hasItemConformingToTypeIdentifier(UTType.plainText.identifier) }) {
            p.loadItem(forTypeIdentifier: UTType.plainText.identifier, options: nil) { [weak self] item, _ in
                let text: String?
                if let s = item as? String {
                    text = s
                } else if let s = item as? NSString {
                    text = s as String
                } else if let d = item as? Data {
                    text = String(data: d, encoding: .utf8)
                } else if let u = item as? URL {
                    text = u.absoluteString
                } else {
                    text = nil
                }
                DispatchQueue.main.async {
                    guard let self else { return }
                    guard let t = text?.trimmingCharacters(in: .whitespacesAndNewlines), !t.isEmpty else {
                        self.fail("没有可发送的文本")
                        return
                    }
                    self.sendText(t)
                }
            }
            return
        }
        if let p = providers.first(where: { $0.hasItemConformingToTypeIdentifier(UTType.url.identifier) }) {
            p.loadItem(forTypeIdentifier: UTType.url.identifier, options: nil) { [weak self] item, _ in
                let url: String?
                if let u = item as? URL {
                    url = u.absoluteString
                } else if let s = item as? String {
                    url = s
                } else {
                    url = nil
                }
                DispatchQueue.main.async {
                    guard let self else { return }
                    guard let t = url?.trimmingCharacters(in: .whitespacesAndNewlines), !t.isEmpty else {
                        self.fail("没有可发送的文本")
                        return
                    }
                    self.sendText(t)
                }
            }
            return
        }
        if let p = providers.first(where: { $0.hasItemConformingToTypeIdentifier(UTType.image.identifier) }) {
            p.loadItem(forTypeIdentifier: UTType.image.identifier, options: nil) { [weak self] item, _ in
                let image: UIImage?
                if let img = item as? UIImage {
                    image = img
                } else if let data = item as? Data {
                    image = UIImage(data: data)
                } else if let url = item as? URL, let data = try? Data(contentsOf: url) {
                    image = UIImage(data: data)
                } else {
                    image = nil
                }
                DispatchQueue.main.async {
                    guard let self else { return }
                    guard let image else {
                        self.fail("没有可发送的文本")
                        return
                    }
                    self.uploadImage(image)
                }
            }
            return
        }
        let fileTypes = [UTType.pdf.identifier, UTType.fileURL.identifier, UTType.data.identifier]
        if let p = providers.first(where: { pt in fileTypes.contains(where: { pt.hasItemConformingToTypeIdentifier($0) }) }),
           let typeId = fileTypes.first(where: { p.hasItemConformingToTypeIdentifier($0) }) {
            p.loadItem(forTypeIdentifier: typeId, options: nil) { [weak self] item, _ in
                DispatchQueue.main.async {
                    guard let self else { return }
                    self.handleFileItem(item, typeId: typeId)
                }
            }
            return
        }
        fail("没有可发送的文本")
    }

    private func handleFileItem(_ item: Any?, typeId: String) {
        var data: Data?
        var name = "file.pdf"
        var isPdf = (typeId == UTType.pdf.identifier)
        if let url = item as? URL {
            name = url.lastPathComponent
            if url.pathExtension.lowercased() == "pdf" {
                isPdf = true
            }
            if let attrs = try? FileManager.default.attributesOfItem(atPath: url.path), let size = attrs[.size] as? NSNumber, size.intValue > 20 * 1024 * 1024 {
                fail("文件过大（上限 20 MB）")
                return
            }
            data = try? Data(contentsOf: url)
        } else if let d = item as? Data {
            data = d
        }
        guard let payload = data, !payload.isEmpty else {
            fail("没有可发送的文本")
            return
        }
        guard isPdf else {
            fail("不支持的文件类型")
            return
        }
        if payload.count > 20 * 1024 * 1024 {
            fail("文件过大（上限 20 MB）")
            return
        }
        guard let client = makeClient() else { return }
        let filename = name.isEmpty ? "scan.pdf" : name
        Task { @MainActor in
            do {
                _ = try await client.uploadMedia(data: payload, mime: "application/pdf", filename: filename, paste: false)
                self.complete()
            } catch {
                self.fail(Self.describe(error))
            }
        }
    }

    private static func pngData(from image: UIImage, maxDimension: CGFloat = 2000) -> Data? {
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

    private func uploadImage(_ image: UIImage) {
        guard let png = Self.pngData(from: image) else {
            fail("不支持的文件类型")
            return
        }
        guard let client = makeClient() else { return }
        Task { @MainActor in
            do {
                _ = try await client.uploadMedia(data: png, mime: "image/png", filename: "image.png", paste: true)
                self.complete()
            } catch {
                self.fail(Self.describe(error))
            }
        }
    }

    // MARK: - 发送文本

    private func sendText(_ text: String) {
        guard let client = makeClient() else { return }
        Task { @MainActor in
            do {
                let res = try await client.sendText(text: text, mode: "raw", autoSend: true)
                if res.sent == true {
                    self.complete()
                } else {
                    self.finish(message: res.message ?? "粘贴失败，请检查电脑焦点窗口", showCancel: true, delay: nil)
                }
            } catch {
                if let e = error as? ShunyuError, case .transport = e {
                    SharedStore.appendOutbox(OutboxItem(id: UUID().uuidString, text: text, createdAt: Date()))
                    self.finish(message: "已排队，连接电脑后自动发送", showCancel: false, delay: 1.2)
                } else {
                    self.fail(Self.describe(error))
                }
            }
        }
    }

    private static func describe(_ error: Error) -> String {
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
            case "bad_token": return "配对已失效，请重新扫码配对"
            case "paused": return "电脑端已暂停接收"
            case "busy": return "电脑正在处理上一条，请稍后重试"
            default: return "电脑端出错（HTTP \(status)）"
            }
        }
    }

    // MARK: - 状态与结束

    private func finish(message: String?, showCancel: Bool, delay: TimeInterval?) {
        spinner.stopAnimating()
        if let message {
            statusLabel.text = message
        }
        cancelButton.isHidden = !showCancel
        if let delay {
            DispatchQueue.main.asyncAfter(deadline: .now() + delay) { [weak self] in
                self?.complete()
            }
        } else if !showCancel {
            complete()
        }
    }

    private func fail(_ message: String) {
        finish(message: message, showCancel: true, delay: nil)
    }

    private func complete() {
        guard !finished else { return }
        finished = true
        extensionContext?.completeRequest(returningItems: nil, completionHandler: nil)
    }

    @objc private func cancelTapped() {
        complete()
    }
}
