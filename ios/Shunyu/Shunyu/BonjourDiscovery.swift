import Foundation

/// 局域网 mDNS 发现（`_shunyu._tcp.`）：电脑端换 Wi-Fi / IP 变化后重新定位已配对电脑。
/// 仅返回候选地址与端口，调用方仍需用已保存的配对 Token 请求 `/api/health` 验证身份。
final class BonjourDiscovery: NSObject, NetServiceBrowserDelegate, NetServiceDelegate {
    struct Candidate {
        let host: String
        let port: Int
    }

    private let browser = NetServiceBrowser()
    private var resolving: [NetService] = []
    private var candidates: [Candidate] = []
    private var seen = Set<String>()
    private var completion: (([Candidate]) -> Void)?
    private var finishWork: DispatchWorkItem?
    private var running = false
    private var finished = true

    /// 浏览 `_shunyu._tcp.` 服务，最多等待 `timeout` 秒后回调候选列表（主线程回调）。
    func discover(timeout: TimeInterval = 2.2, completion: @escaping ([Candidate]) -> Void) {
        DispatchQueue.main.async { [weak self] in
            guard let self else { return }
            guard !self.running else {
                completion([])
                return
            }
            self.running = true
            self.finished = false
            self.candidates = []
            self.seen = []
            self.completion = completion
            self.browser.delegate = self
            self.browser.searchForServices(ofType: "_shunyu._tcp.", inDomain: "local.")
            let work = DispatchWorkItem { [weak self] in self?.finish() }
            self.finishWork = work
            DispatchQueue.main.asyncAfter(deadline: .now() + timeout, execute: work)
        }
    }

    private func finish() {
        guard !finished else { return }
        finished = true
        running = false
        finishWork?.cancel()
        finishWork = nil
        browser.stop()
        for service in resolving {
            service.stop()
        }
        resolving = []
        let result = candidates
        let callback = completion
        completion = nil
        callback?(result)
    }

    func netServiceBrowser(_ browser: NetServiceBrowser, didFind service: NetService, moreComing: Bool) {
        guard !finished else { return }
        service.delegate = self
        resolving.append(service)
        service.resolve(withTimeout: 1.5)
    }

    func netServiceBrowser(_ browser: NetServiceBrowser, didNotSearch errorDict: [String: NSNumber]) {
        finish()
    }

    func netServiceDidResolveAddress(_ sender: NetService) {
        defer {
            sender.stop()
            resolving.removeAll { $0 === sender }
        }
        guard !finished, sender.port > 0 else { return }
        var hosts = Self.ipv4Hosts(from: sender.addresses)
        if hosts.isEmpty,
           let name = sender.hostName?.trimmingCharacters(in: CharacterSet(charactersIn: ".")),
           !name.isEmpty {
            hosts = [name]
        }
        for host in hosts {
            let key = "\(host):\(sender.port)"
            guard !seen.contains(key) else { continue }
            seen.insert(key)
            candidates.append(Candidate(host: host, port: sender.port))
        }
    }

    func netService(_ sender: NetService, didNotResolve errorDict: [String: NSNumber]) {
        sender.stop()
        resolving.removeAll { $0 === sender }
    }

    private static func ipv4Hosts(from addresses: [Data]?) -> [String] {
        guard let addresses else { return [] }
        var result: [String] = []
        for data in addresses {
            guard data.count >= MemoryLayout<sa_family_t>.size else { continue }
            let family = data.withUnsafeBytes { $0.load(as: sa_family_t.self) }
            guard Int32(family) == AF_INET else { continue }
            var addr = sockaddr_in()
            withUnsafeMutableBytes(of: &addr) { raw in
                if let base = raw.baseAddress {
                    data.copyBytes(to: base.assumingMemoryBound(to: UInt8.self), count: min(data.count, raw.count))
                }
            }
            var sinAddr = addr.sin_addr
            var buf = [CChar](repeating: 0, count: Int(INET_ADDRSTRLEN))
            if inet_ntop(AF_INET, &sinAddr, &buf, socklen_t(INET_ADDRSTRLEN)) != nil {
                let ip = String(cString: buf)
                if !ip.isEmpty && !result.contains(ip) {
                    result.append(ip)
                }
            }
        }
        return result
    }
}

extension BonjourDiscovery {
    /// async 包装（供 `AppModel` 调用）。
    func discoverCandidates(timeout: TimeInterval = 2.2) async -> [Candidate] {
        await withCheckedContinuation { continuation in
            discover(timeout: timeout) { candidates in
                continuation.resume(returning: candidates)
            }
        }
    }
}
