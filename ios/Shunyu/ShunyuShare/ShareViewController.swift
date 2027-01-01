import UIKit
import UniformTypeIdentifiers

/// 分享扩展：从任意 App 分享文本/链接 → 直接 POST /api/text 到已配对电脑；PC 不可达时写入共享离线队列。
final class ShareViewController: UIViewController {
    private let statusLabel = UILabel()
    private let spinner = UIActivityIndicatorView(style: .medium)
    private let cancelButton = UIButton(type: .system)
    private var task: URLSessionDataTask?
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
                    self.send(t)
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
                    self.send(t)
                }
            }
            return
        }
        fail("没有可发送的文本")
    }

    // MARK: - 发送

    private func send(_ text: String) {
        guard let pairing = SharedStore.loadPairing() else {
            fail("还没有配对电脑，请先扫描电脑二维码")
            return
        }
        guard let url = URL(string: "http://\(pairing.host):\(pairing.port)/api/text?mode=raw&auto_send=1") else {
            fail("电脑地址无效，请重新扫码配对")
            return
        }
        var req = URLRequest(url: url)
        req.httpMethod = "POST"
        req.timeoutInterval = 15
        req.setValue(pairing.token, forHTTPHeaderField: "X-Pair-Token")
        req.setValue(SharedStore.deviceId(), forHTTPHeaderField: "X-Device-Id")
        let allowed = CharacterSet.alphanumerics.union(CharacterSet(charactersIn: "-._~"))
        let rawName = UIDevice.current.name
        let name = rawName.addingPercentEncoding(withAllowedCharacters: allowed) ?? "iPhone"
        req.setValue(name, forHTTPHeaderField: "X-Device-Name")
        req.setValue("application/json", forHTTPHeaderField: "Accept")
        req.setValue("application/json", forHTTPHeaderField: "Content-Type")
        guard let body = try? JSONSerialization.data(withJSONObject: ["text": text]) else {
            fail("没有可发送的文本")
            return
        }
        req.httpBody = body

        task = URLSession.shared.dataTask(with: req) { [weak self] data, response, error in
            DispatchQueue.main.async {
                guard let self else { return }
                if let error = error {
                    let ns = error as NSError
                    if ns.domain == NSURLErrorDomain {
                        SharedStore.appendOutbox(OutboxItem(id: UUID().uuidString, text: text, createdAt: Date()))
                        self.finish(message: "已排队，连接电脑后自动发送", showCancel: false, delay: 1.2)
                    } else {
                        self.fail("网络错误：\(error.localizedDescription)")
                    }
                    return
                }
                guard let http = response as? HTTPURLResponse else {
                    self.fail("电脑端没有返回有效响应")
                    return
                }
                if (200..<300).contains(http.statusCode) {
                    if let data, let res = try? JSONDecoder().decode(UtteranceResponse.self, from: data), res.ok != false {
                        if res.sent == true {
                            self.complete()
                        } else {
                            self.finish(message: res.message ?? "粘贴失败，请检查电脑焦点窗口", showCancel: true, delay: nil)
                        }
                    } else if let data, (try? JSONSerialization.jsonObject(with: data)) != nil {
                        self.complete()
                    } else {
                        self.fail("电脑返回了无法识别的数据")
                    }
                    return
                }
                let err = data.flatMap { try? JSONDecoder().decode(ErrorBody.self, from: $0) }
                if err?.error == "bad_token" {
                    self.finish(message: "配对已失效，请重新扫码配对", showCancel: true, delay: nil)
                } else if let message = err?.message, !message.isEmpty {
                    self.finish(message: message, showCancel: true, delay: nil)
                } else {
                    self.finish(message: "电脑端出错（HTTP \(http.statusCode)）", showCancel: true, delay: nil)
                }
            }
        }
        task?.resume()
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
        task?.cancel()
        extensionContext?.completeRequest(returningItems: nil, completionHandler: nil)
    }

    @objc private func cancelTapped() {
        complete()
    }
}
