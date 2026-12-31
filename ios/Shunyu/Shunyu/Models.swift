import Foundation

// MARK: - 配对

struct PairConfig: Codable, Equatable {
    var host: String
    var port: Int
    var token: String
    var name: String

    var addressText: String { "\(host):\(port)" }
}

enum PairURI {
    /// 解析电脑端二维码内容：shunyu://pair?host=..&port=..&token=..&name=..
    static func parse(_ raw: String) -> PairConfig? {
        let trimmed = raw.trimmingCharacters(in: .whitespacesAndNewlines)
        guard let comps = URLComponents(string: trimmed),
              comps.scheme?.lowercased() == "shunyu",
              comps.host?.lowercased() == "pair" else { return nil }
        var values: [String: String] = [:]
        for item in comps.queryItems ?? [] {
            if let value = item.value { values[item.name] = value }
        }
        guard let host = values["host"], !host.isEmpty,
              let token = values["token"], !token.isEmpty else { return nil }
        let port = Int(values["port"] ?? "17890") ?? 17890
        guard port > 0, port <= 65535 else { return nil }
        let name = (values["name"]?.isEmpty == false) ? values["name"]! : "电脑"
        return PairConfig(host: host, port: port, token: token, name: name)
    }
}

enum PairingStore {
    private static let key = "pairConfig"

    static func load() -> PairConfig? {
        guard let data = UserDefaults.standard.data(forKey: key) else { return nil }
        return try? JSONDecoder().decode(PairConfig.self, from: data)
    }

    static func save(_ config: PairConfig) {
        if let data = try? JSONEncoder().encode(config) {
            UserDefaults.standard.set(data, forKey: key)
        }
    }

    static func clear() {
        UserDefaults.standard.removeObject(forKey: key)
    }
}

// MARK: - 历史

struct HistoryItem: Codable, Identifiable, Equatable {
    let id: String
    var text: String
    var date: Date
    var sent: Bool
    var mode: String
}

// MARK: - 接口模型

struct TemplateInfo: Decodable, Identifiable, Equatable {
    let id: String
    let name: String
}

struct HealthInfo: Decodable {
    let ok: Bool?
    let version: String?
    let pc_name: String?
    let paused: Bool?
    let max_seconds: Int?
    let default_mode: String?
    let features: [String]?
    let text_max_chars: Int?
    let templates: [TemplateInfo]?
}

/// 离线待发送队列项（手机文本投送）。
struct OutboxItem: Codable, Identifiable, Equatable {
    let id: String
    let text: String
    let createdAt: Date
}

struct UtteranceResponse: Decodable {
    let ok: Bool?
    let id: String?
    let raw_text: String?
    let text: String?
    let mode: String?
    let auto_send: Bool?
    let sent: Bool?
    let error: String?
    let message: String?
}

struct CommitResponse: Decodable {
    let ok: Bool?
    let id: String?
    let sent: Bool?
    let error: String?
    let message: String?
}

struct ErrorBody: Decodable {
    let ok: Bool?
    let error: String?
    let message: String?
}

// MARK: - 错误与状态

enum ShunyuError: Error {
    case transport(String)
    case http(status: Int, code: String, message: String?)
    case decoding
}

enum ErrorKind: Equatable {
    case none
    case network
    case token
    case paused
    case busy
    case recognition
    case server
}

enum RetryAction {
    case none
    case upload(Data)
    case commit(String)
    case health
}

enum Phase: Equatable {
    case idle
    case recording
    case processing
    case preview
    case sent
    case error
}
