import Foundation

/// 主 App 与分享扩展共享的 App Group 存储（配对配置、设备 ID、离线队列）。
/// 没有 App Group 权限时回退到各自的标准 UserDefaults（主 App 功能不受影响）。
enum SharedStore {
    static let appGroup = "group.com.shunyu.voiceinput"
    private static let pairKey = "pairConfig"
    private static let deviceIdKey = "deviceId"
    private static let outboxKey = "outbox"

    static var defaults: UserDefaults { UserDefaults(suiteName: appGroup) ?? .standard }

    static func loadPairing() -> PairConfig? {
        let d = defaults
        if let data = d.data(forKey: pairKey), let cfg = try? JSONDecoder().decode(PairConfig.self, from: data) {
            return cfg
        }
        let old = UserDefaults.standard
        if d !== old, let data = old.data(forKey: pairKey), let cfg = try? JSONDecoder().decode(PairConfig.self, from: data) {
            savePairing(cfg)
            return cfg
        }
        return nil
    }

    static func savePairing(_ config: PairConfig) {
        if let data = try? JSONEncoder().encode(config) {
            defaults.set(data, forKey: pairKey)
        }
    }

    static func clearPairing() {
        defaults.removeObject(forKey: pairKey)
    }

    static func deviceId() -> String {
        let d = defaults
        if let id = d.string(forKey: deviceIdKey), !id.isEmpty {
            return id
        }
        let old = UserDefaults.standard
        if d !== old, let id = old.string(forKey: deviceIdKey), !id.isEmpty {
            d.set(id, forKey: deviceIdKey)
            return id
        }
        let newId = UUID().uuidString
        d.set(newId, forKey: deviceIdKey)
        return newId
    }

    static func loadOutbox() -> [OutboxItem] {
        let d = defaults
        if let data = d.data(forKey: outboxKey), let items = try? JSONDecoder().decode([OutboxItem].self, from: data) {
            return items
        }
        let old = UserDefaults.standard
        if d !== old, let data = old.data(forKey: outboxKey), let items = try? JSONDecoder().decode([OutboxItem].self, from: data) {
            saveOutbox(items)
            return items
        }
        return []
    }

    static func saveOutbox(_ items: [OutboxItem]) {
        if let data = try? JSONEncoder().encode(items) {
            defaults.set(data, forKey: outboxKey)
        }
    }

    static func appendOutbox(_ item: OutboxItem) {
        var items = loadOutbox()
        items.append(item)
        saveOutbox(items)
    }
}
