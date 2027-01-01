import Foundation
import UIKit

struct APIClient {
    let config: PairConfig
    let deviceId: String
    let deviceName: String

    init(config: PairConfig, deviceId: String, deviceName: String? = nil) {
        self.config = config
        self.deviceId = deviceId
        if let deviceName, !deviceName.isEmpty {
            self.deviceName = deviceName
        } else {
            var allowed = CharacterSet.alphanumerics
            allowed.insert(charactersIn: "-._~")
            let raw = UIDevice.current.name
            self.deviceName = raw.addingPercentEncoding(withAllowedCharacters: allowed) ?? "iPhone"
        }
    }

    private func makeRequest(
        path: String,
        method: String = "GET",
        contentType: String? = nil,
        body: Data? = nil,
        timeout: TimeInterval,
        fileName: String? = nil
    ) throws -> URLRequest {
        guard let base = URL(string: "http://\(config.host):\(config.port)"),
              let url = URL(string: path, relativeTo: base)?.absoluteURL else {
            throw ShunyuError.transport("电脑地址无效，请重新扫码配对")
        }
        var req = URLRequest(url: url)
        req.httpMethod = method
        req.timeoutInterval = timeout
        req.setValue(config.token, forHTTPHeaderField: "X-Pair-Token")
        req.setValue(deviceId, forHTTPHeaderField: "X-Device-Id")
        req.setValue(deviceName, forHTTPHeaderField: "X-Device-Name")
        req.setValue("application/json", forHTTPHeaderField: "Accept")
        if let contentType {
            req.setValue(contentType, forHTTPHeaderField: "Content-Type")
        }
        if let fileName {
            req.setValue(fileName, forHTTPHeaderField: "X-File-Name")
        }
        req.httpBody = body
        return req
    }

    private func send(_ request: URLRequest) async throws -> (Data, HTTPURLResponse) {
        do {
            let (data, response) = try await URLSession.shared.data(for: request)
            guard let http = response as? HTTPURLResponse else {
                throw ShunyuError.transport("电脑端没有返回有效响应")
            }
            return (data, http)
        } catch let error as ShunyuError {
            throw error
        } catch let error as URLError {
            switch error.code {
            case .timedOut:
                throw ShunyuError.transport("电脑响应超时，请检查电脑端是否正常运行")
            case .cannotConnectToHost, .cannotFindHost, .dnsLookupFailed,
                 .networkConnectionLost, .notConnectedToInternet:
                throw ShunyuError.transport("未连接到电脑，请检查同一 Wi‑Fi 与电脑客户端；若电脑 IP 变化请重新扫码配对")
            default:
                throw ShunyuError.transport("网络错误：\(error.localizedDescription)")
            }
        } catch {
            throw ShunyuError.transport("网络错误：\(error.localizedDescription)")
        }
    }

    private func checkOK(_ data: Data, _ http: HTTPURLResponse) throws {
        if (200..<300).contains(http.statusCode) { return }
        let body = try? JSONDecoder().decode(ErrorBody.self, from: data)
        throw ShunyuError.http(
            status: http.statusCode,
            code: body?.error ?? "http_\(http.statusCode)",
            message: body?.message
        )
    }

    func health(timeout: TimeInterval = 2.5) async throws -> HealthInfo {
        let req = try makeRequest(path: "/api/health", timeout: timeout)
        let (data, http) = try await send(req)
        try checkOK(data, http)
        guard let info = try? JSONDecoder().decode(HealthInfo.self, from: data) else {
            throw ShunyuError.decoding
        }
        return info
    }

    func utterance(wav: Data, mode: String, autoSend: Bool, template: String = "") async throws -> UtteranceResponse {
        let auto = autoSend ? "1" : "0"
        var path = "/api/utterance?mode=\(mode)&auto_send=\(auto)"
        if !template.isEmpty {
            let allowed = CharacterSet(charactersIn: "abcdefghijklmnopqrstuvwxyzABCDEFGHIJKLMNOPQRSTUVWXYZ0123456789-_")
            if let enc = template.addingPercentEncoding(withAllowedCharacters: allowed), !enc.isEmpty {
                path += "&template=\(enc)"
            }
        }
        let req = try makeRequest(path: path, method: "POST", contentType: "audio/wav", body: wav, timeout: 120)
        let (data, http) = try await send(req)
        try checkOK(data, http)
        guard let res = try? JSONDecoder().decode(UtteranceResponse.self, from: data) else {
            throw ShunyuError.decoding
        }
        return res
    }

    func sendText(text: String, mode: String = "raw", autoSend: Bool = true) async throws -> UtteranceResponse {
        let auto = autoSend ? "1" : "0"
        let path = "/api/text?mode=\(mode)&auto_send=\(auto)"
        let body = try JSONSerialization.data(withJSONObject: ["text": text])
        let req = try makeRequest(path: path, method: "POST", contentType: "application/json", body: body, timeout: 15)
        let (data, http) = try await send(req)
        try checkOK(data, http)
        guard let res = try? JSONDecoder().decode(UtteranceResponse.self, from: data) else {
            throw ShunyuError.decoding
        }
        return res
    }

    func uploadMedia(data: Data, mime: String, filename: String, paste: Bool) async throws -> MediaResponse {
        let allowed = CharacterSet.alphanumerics.union(CharacterSet(charactersIn: "-._~"))
        let encName = filename.addingPercentEncoding(withAllowedCharacters: allowed) ?? "file"
        let path = "/api/media?paste=\(paste ? "1" : "0")"
        let req = try makeRequest(path: path, method: "POST", contentType: mime, body: data, timeout: 30, fileName: encName)
        let (resp, http) = try await send(req)
        try checkOK(resp, http)
        guard let res = try? JSONDecoder().decode(MediaResponse.self, from: resp) else {
            throw ShunyuError.decoding
        }
        return res
    }

    func commit(id: String, text: String? = nil) async throws -> CommitResponse {
        var payload: [String: Any] = ["id": id]
        if let text {
            payload["text"] = text
        }
        let body = try JSONSerialization.data(withJSONObject: payload)
        let req = try makeRequest(path: "/api/commit", method: "POST", contentType: "application/json", body: body, timeout: 10)
        let (data, http) = try await send(req)
        try checkOK(data, http)
        guard let res = try? JSONDecoder().decode(CommitResponse.self, from: data) else {
            throw ShunyuError.decoding
        }
        return res
    }

    func cancel(id: String) async {
        guard let body = try? JSONSerialization.data(withJSONObject: ["id": id]),
              let req = try? makeRequest(path: "/api/cancel", method: "POST", contentType: "application/json", body: body, timeout: 3) else {
            return
        }
        _ = try? await send(req)
    }
}
