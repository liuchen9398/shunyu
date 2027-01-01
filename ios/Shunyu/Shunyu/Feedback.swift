import AVFoundation
import Foundation

/// 轻量音效反馈：运行时合成短 WAV（不依赖素材文件），在松手结束、识别完成、发送成功/失败等时刻播放。
/// 使用 `.ambient` 会话：尊重静音开关、与其他音频混音；静音时由触觉和界面动效补充反馈。
@MainActor
final class SoundFeedback {
    enum Cue: String, CaseIterable {
        /// 松手结束录音
        case end
        /// 识别完成、进入预览待确认
        case preview
        /// 发送成功（直发 / 提交 / 文本 / 图片）
        case sent
        /// 出错 / 失败
        case error
        /// 取消 / 太短 / 排队等轻提示
        case cancel
    }

    static let shared = SoundFeedback()

    private var players: [Cue: AVAudioPlayer] = [:]

    private init() {
        for cue in Cue.allCases {
            if let player = try? AVAudioPlayer(data: Self.wav(for: cue)) {
                player.prepareToPlay()
                players[cue] = player
            }
        }
    }

    func play(_ cue: Cue) {
        guard let player = players[cue] else { return }
        let session = AVAudioSession.sharedInstance()
        // 录音结束后会话已停用；播放反馈音时切回 ambient（下次录音时 startRecorder 会重新设为 record）
        try? session.setCategory(.ambient, mode: .default, options: [.mixWithOthers])
        try? session.setActive(true)
        player.currentTime = 0
        player.play()
    }

    // MARK: - 音色

    private static func tones(for cue: Cue) -> [(freq: Double, ms: Double)] {
        switch cue {
        case .end:
            return [(880, 45), (660, 55)]
        case .preview:
            return [(660, 55), (880, 85)]
        case .sent:
            return [(660, 50), (880, 50), (1320, 110)]
        case .error:
            return [(330, 90), (220, 130)]
        case .cancel:
            return [(440, 45), (330, 60)]
        }
    }

    private static func wav(for cue: Cue) -> Data {
        let sampleRate = 44100.0
        var samples: [Int16] = []
        for (freq, ms) in tones(for: cue) {
            let count = max(1, Int(sampleRate * ms / 1000.0))
            for i in 0..<count {
                let t = Double(i) / sampleRate
                let x = Double(i) / Double(count)
                let attack = min(1.0, Double(i) / (sampleRate * 0.004))
                let decay = pow(1.0 - x, 1.6)
                let tone = sin(2.0 * .pi * freq * t) * 0.72 + sin(4.0 * .pi * freq * t) * 0.12
                let value = max(-1.0, min(1.0, tone * attack * decay * 0.5))
                samples.append(Int16(value * Double(Int16.max)))
            }
        }
        let dataBytes = samples.count * 2
        var out = Data(capacity: 44 + dataBytes)
        func put(_ s: String) {
            out.append(contentsOf: Array(s.utf8))
        }
        func put32(_ v: UInt32) {
            var x = v.littleEndian
            withUnsafeBytes(of: &x) { out.append(contentsOf: $0) }
        }
        func put16(_ v: UInt16) {
            var x = v.littleEndian
            withUnsafeBytes(of: &x) { out.append(contentsOf: $0) }
        }
        put("RIFF")
        put32(UInt32(36 + dataBytes))
        put("WAVE")
        put("fmt ")
        put32(16)
        put16(1)
        put16(1)
        put32(UInt32(sampleRate))
        put32(UInt32(sampleRate) * 2)
        put16(2)
        put16(16)
        put("data")
        put32(UInt32(dataBytes))
        for s in samples {
            var x = s.littleEndian
            withUnsafeBytes(of: &x) { out.append(contentsOf: $0) }
        }
        return out
    }
}
