import Foundation
import SwiftUI

struct HomeView: View {
    @EnvironmentObject var model: AppModel
    @FocusState private var previewFocused: Bool

    /// 预览编辑（键盘弹出）时收起格栅与 PTT 区，给编辑框和发送/重说按钮留出空间。
    private var compact: Bool { model.phase == .preview && previewFocused }

    var body: some View {
        GeometryReader { geo in
            // 基准布局约 758pt 高；可用高度不足（SE / mini / 键盘弹出）时按比例压缩格栅、显示屏与 PTT。
            let available = geo.size.height
            let fitScale: CGFloat = min(1, max(0.74, (available - 210) / 554))
            let displayHeight: CGFloat = compact ? max(120, available - 172) : 170 * fitScale
            VStack(spacing: 0) {
                TopBarView()
                if !compact {
                    GrilleView(
                        isRecording: model.phase == .recording,
                        meter: model.meter,
                        canceling: model.inCancelZone,
                        height: 152 * fitScale
                    )
                    .padding(.top, 6)
                }
                StatusLineView()
                    .padding(.top, 14)
                DisplayCardView(previewFocused: $previewFocused, height: displayHeight)
                    .padding(.top, 14)
                ActionAreaView()
                    .padding(.top, 14)
                    .frame(height: 60, alignment: .center)
                Spacer(minLength: 0)
                if !compact {
                    PTTZoneView(size: 232 * fitScale)
                    Text(model.pttCaption)
                        .font(.cn(12.5, .medium))
                        .tracking(0.8)
                        .foregroundStyle(model.phase == .recording && model.inCancelZone ? Palette.amber : Palette.muted)
                        .contentTransition(.opacity)
                        .lineLimit(1)
                        .minimumScaleFactor(0.85)
                        .padding(.top, 8)
                        .padding(.bottom, 2)
                        .animation(Motion.quick, value: model.inCancelZone)
                }
            }
            .frame(width: geo.size.width, height: geo.size.height, alignment: .top)
        }
        .padding(.horizontal, 24)
        .animation(Motion.panel, value: compact)
    }
}

// MARK: - 顶栏

struct TopBarView: View {
    @EnvironmentObject var model: AppModel

    var body: some View {
        HStack(spacing: 9) {
            ScrewView()
            Text("瞬语")
                .font(.cn(21, .bold))
                .tracking(4)
                .foregroundStyle(Palette.ivory)
            Text("SHUNYU")
                .font(.tech(9.5, .semibold))
                .tracking(3)
                .foregroundStyle(Palette.brass)
            Text("SY-01")
                .font(.tech(8.5, .semibold))
                .tracking(1.4)
                .foregroundStyle(Palette.brassHi)
                .padding(.horizontal, 5)
                .padding(.vertical, 2)
                .background(RoundedRectangle(cornerRadius: 3).fill(Color.black.opacity(0.18)))
                .overlay(RoundedRectangle(cornerRadius: 3).stroke(Palette.brass.opacity(0.55), lineWidth: 1))
            Spacer(minLength: 4)
            Button {
                model.openSend()
            } label: {
                Image(systemName: "paperplane")
                    .font(.system(size: 14, weight: .semibold))
                    .foregroundStyle(Palette.ivory)
                    .frame(width: 36, height: 36)
                    .background(
                        Circle().fill(
                            LinearGradient(
                                colors: [Color(hex: 0xfaf3e2).opacity(0.13), Color(hex: 0xfaf3e2).opacity(0.03), Color.black.opacity(0.18)],
                                startPoint: .topLeading,
                                endPoint: .bottomTrailing
                            )
                        )
                    )
                    .overlay(Circle().stroke(Palette.line, lineWidth: 1))
                    .shadow(color: .black.opacity(0.35), radius: 8, x: 0, y: 6)
                    .frame(width: 44, height: 44)
                    .contentShape(Rectangle())
            }
            .buttonStyle(PressableButtonStyle())
            .disabled(model.isPressing || model.phase == .recording || model.phase == .processing)
            .accessibilityLabel("发送")
        }
        .frame(height: 48)
    }
}

struct ScrewView: View {
    var body: some View {
        ZStack {
            Circle()
                .fill(
                    RadialGradient(
                        colors: [Color(hex: 0xecd9b8), Color(hex: 0xa2855a), Color(hex: 0x4c3a21)],
                        center: UnitPoint(x: 0.35, y: 0.3),
                        startRadius: 0.5,
                        endRadius: 5.5
                    )
                )
            Rectangle()
                .fill(Color(hex: 0x23180a).opacity(0.75))
                .frame(width: 6.5, height: 1)
                .rotationEffect(.degrees(-28))
        }
        .frame(width: 9, height: 9)
        .overlay(Circle().stroke(Color.black.opacity(0.45), lineWidth: 0.6))
    }
}

// MARK: - 扬声器格栅

struct GrilleView: View {
    let isRecording: Bool
    @ObservedObject var meter: AudioLevelModel
    var canceling: Bool = false
    var height: CGFloat = 152

    /// 录音时随音量变化的暖光强度（0–0.85）；停止或取消区为 0。
    private var glow: Double {
        guard isRecording, !canceling else { return 0 }
        return Double(min(0.85, max(0, (meter.level - 0.08) / 0.72)))
    }

    var body: some View {
        ZStack {
            RoundedRectangle(cornerRadius: 28, style: .continuous)
                .fill(
                    LinearGradient(
                        colors: [Color(hex: 0x8f7e64), Color(hex: 0x4c4639), Color(hex: 0x2c2a24), Color(hex: 0x5b5446), Color(hex: 0x3c382f)],
                        startPoint: .topLeading,
                        endPoint: .bottomTrailing
                    )
                )
            RoundedRectangle(cornerRadius: 22, style: .continuous)
                .fill(Color(hex: 0x1a211c))
                .overlay(
                    GrilleMesh(isRecording: isRecording, level: meter.level, canceling: canceling)
                        .clipShape(RoundedRectangle(cornerRadius: 22, style: .continuous))
                )
                .overlay(
                    LinearGradient(colors: [Color.white.opacity(0.10), Color.clear, Color.black.opacity(0.40)], startPoint: .top, endPoint: .bottom)
                        .clipShape(RoundedRectangle(cornerRadius: 22, style: .continuous))
                )
                .overlay(
                    RoundedRectangle(cornerRadius: 22, style: .continuous)
                        .stroke(Color.black.opacity(0.58), lineWidth: 1)
                )
                .overlay(
                    RoundedRectangle(cornerRadius: 22, style: .continuous)
                        .stroke(Palette.amber.opacity(glow * 0.42), lineWidth: 2.2)
                        .blur(radius: 6)
                        .allowsHitTesting(false)
                )
                .padding(6)

            txBadge
                .frame(maxWidth: .infinity, maxHeight: .infinity, alignment: .topTrailing)
                .padding(20)
            brandPlate
                .frame(maxWidth: .infinity, maxHeight: .infinity, alignment: .bottom)
                .padding(.bottom, 15)
            rivets
        }
        .frame(height: height)
        .shadow(color: .black.opacity(0.45), radius: 12, x: 0, y: 10)
        .shadow(color: Palette.amber.opacity(glow * 0.36), radius: 16, x: 0, y: 5)
        .animation(Motion.quick, value: canceling)
        .animation(Motion.quick, value: isRecording)
    }

    private var txBadge: some View {
        HStack(spacing: 5) {
            Circle()
                .fill(isRecording ? Palette.red : Color(hex: 0x3a1d1a))
                .frame(width: 6, height: 6)
                .shadow(color: isRecording ? Palette.red.opacity(0.85) : Color.clear, radius: 4)
            Text("TX")
                .font(.tech(8, .semibold))
                .tracking(1.6)
                .foregroundStyle(isRecording ? Palette.ivory : Palette.muted)
        }
        .padding(.horizontal, 7)
        .padding(.vertical, 3)
        .background(RoundedRectangle(cornerRadius: 4).fill(Color(hex: 0x080b09).opacity(0.74)))
        .overlay(RoundedRectangle(cornerRadius: 4).stroke(Color.white.opacity(0.10), lineWidth: 1))
    }

    private var brandPlate: some View {
        HStack(spacing: 6) {
            Circle().fill(Palette.ink.opacity(0.55)).frame(width: 3, height: 3)
            Text("SHUNYU")
                .font(.tech(9, .bold))
                .tracking(2.6)
                .foregroundStyle(Palette.ink)
            Circle().fill(Palette.ink.opacity(0.55)).frame(width: 3, height: 3)
        }
        .padding(.horizontal, 13)
        .padding(.vertical, 4)
        .background(
            RoundedRectangle(cornerRadius: 6, style: .continuous)
                .fill(LinearGradient(colors: [Color(hex: 0xdab98a), Color(hex: 0xab8652), Color(hex: 0x8d6c40)], startPoint: .top, endPoint: .bottom))
        )
        .overlay(RoundedRectangle(cornerRadius: 6, style: .continuous).stroke(Color.white.opacity(0.35), lineWidth: 0.5))
        .shadow(color: .black.opacity(0.5), radius: 2, x: 0, y: 2)
    }

    private var rivets: some View {
        VStack {
            HStack {
                RivetView()
                Spacer()
                RivetView()
            }
            Spacer()
            HStack {
                RivetView()
                Spacer()
                RivetView()
            }
        }
        .padding(.horizontal, 8)
        .padding(.vertical, 4)
    }
}

struct RivetView: View {
    var body: some View {
        Circle()
            .fill(
                RadialGradient(
                    colors: [Color(hex: 0xf0ddbd), Color(hex: 0x9a7d52), Color(hex: 0x4a3820)],
                    center: UnitPoint(x: 0.35, y: 0.3),
                    startRadius: 0.3,
                    endRadius: 2.6
                )
            )
            .frame(width: 4.5, height: 4.5)
            .overlay(Circle().stroke(Color.black.opacity(0.5), lineWidth: 0.5))
    }
}

struct GrilleMesh: View {
    let isRecording: Bool
    var level: Float = 0
    var canceling: Bool = false
    @Environment(\.accessibilityReduceMotion) private var reduceMotion

    private var glowing: Bool { isRecording && !canceling }
    private var animating: Bool { glowing && !reduceMotion }

    /// 暗孔 + 7 档暖光（暗红棕 → 琥珀 → 灯芯高亮）。
    private static let holeColors: [Color] = [
        Color(hex: 0x050806, alpha: 0.94),
        Color(hex: 0x1c120b),
        Color(hex: 0x3d1d0d),
        Color(hex: 0x6e300f),
        Color(hex: 0xa64916),
        Color(hex: 0xd9711f),
        Color(hex: 0xff9b3d),
        Color(hex: 0xffc887),
    ]
    private static let haloAlphas: [CGFloat] = [0.055, 0.085, 0.12]

    var body: some View {
        TimelineView(.animation(minimumInterval: 1.0 / 30.0, paused: !animating)) { timeline in
            Canvas { context, size in
                let t = animating ? timeline.date.timeIntervalSinceReferenceDate : 0
                let lv = CGFloat(max(0, min(1, level)))
                // 静音（约 0.1）几乎不亮，说话时（0.5–1）驱动出明显的背光闪烁
                let drive: CGFloat = glowing ? max(0, min(1, (lv - 0.08) / 0.72)) : 0

                context.fill(Path(CGRect(origin: .zero, size: size)), with: .color(Color(hex: 0x202822)))

                let spacing: CGFloat = 9
                let r: CGFloat = 2.05
                let buckets = 8
                var holePaths = [Path](repeating: Path(), count: buckets)
                var haloPaths = [Path](repeating: Path(), count: 3)
                var rimPath = Path()
                let center = CGPoint(x: size.width * 0.5, y: size.height * 0.56)

                var y: CGFloat = 5
                var row = 0
                while y < size.height {
                    var x: CGFloat = 5
                    var col = 0
                    while x < size.width {
                        let hole = CGRect(x: x - r, y: y - r, width: r * 2, height: r * 2)
                        rimPath.addEllipse(in: CGRect(x: x - r + 0.7, y: y - r + 0.7, width: r * 2, height: r * 2))
                        var bucket = 0
                        if drive > 0.001 {
                            let dx = (x - center.x) / size.width
                            let dy = (y - center.y) / size.height
                            let dist = min(1.2, sqrt(dx * dx + dy * dy) / 0.62)
                            let spatial = max(0.35, 1 - dist * 0.68)
                            let shimmer: CGFloat
                            if reduceMotion {
                                shimmer = 0.82
                            } else {
                                // 每个孔错开相位：内部灯光随声音强弱不均匀地闪动
                                let p1 = sin(t * 8.6 + Double(col) * 0.83 + Double(row) * 1.27)
                                let p2 = sin(t * 14.5 - Double(col) * 0.61 + Double(row) * 0.92)
                                shimmer = CGFloat(max(0.08, min(1, 0.58 + 0.27 * p1 + 0.15 * p2)))
                            }
                            let intensity = max(0, min(1, drive * (0.58 + 0.42 * spatial) * shimmer * 1.75))
                            bucket = min(buckets - 1, Int(intensity * CGFloat(buckets - 1) + 0.5))
                            if intensity > 0.22 {
                                let hb = min(2, Int(intensity * 3.0))
                                haloPaths[hb].addEllipse(in: hole.insetBy(dx: -1.7, dy: -1.7))
                            }
                        }
                        holePaths[bucket].addEllipse(in: hole)
                        x += spacing
                        col += 1
                    }
                    y += spacing
                    row += 1
                }

                // 孔外暖光（低/中/高三档叠加）
                for i in 0..<3 where !haloPaths[i].isEmpty {
                    context.fill(haloPaths[i], with: .color(Palette.amber.opacity(Double(Self.haloAlphas[i] * drive))))
                }
                // 孔洞（暗孔 + 暖光档位，按累积路径批量绘制）
                for i in 0..<buckets where !holePaths[i].isEmpty {
                    context.fill(holePaths[i], with: .color(Self.holeColors[i]))
                }
                // 原版孔缘微高光
                context.fill(rimPath, with: .color(Color.white.opacity(0.045)))

                // 整体暖色泛光（叠加在面板上，带轻微呼吸闪烁）
                if glowing && drive > 0.001 {
                    let flicker: CGFloat
                    if reduceMotion {
                        flicker = 0.72
                    } else {
                        flicker = CGFloat(max(0.35, min(1, 0.66 + 0.24 * sin(t * 11.0) + 0.10 * sin(t * 23.0))))
                    }
                    let radius = max(size.width, size.height) * 0.72
                    let grad = Gradient(colors: [
                        Color(hex: 0xffb45a).opacity(Double(min(0.34, 0.22 * drive * flicker))),
                        Color(hex: 0xff9b3d).opacity(Double(min(0.14, 0.08 * drive * flicker))),
                        Color.clear,
                    ])
                    context.fill(
                        Path(CGRect(origin: .zero, size: size)),
                        with: .radialGradient(grad, center: center, startRadius: 0, endRadius: radius)
                    )
                }
            }
            .frame(maxWidth: .infinity, maxHeight: .infinity)
        }
        .background(Color(hex: 0x202822))
    }
}

// MARK: - 状态行

struct StatusLineView: View {
    @EnvironmentObject var model: AppModel

    var body: some View {
        HStack(spacing: 10) {
            Button {
                model.checkHealth()
            } label: {
                HStack(spacing: 7) {
                    Circle()
                        .fill(statusColor)
                        .frame(width: 7, height: 7)
                        .shadow(color: statusColor.opacity(model.connected ? 0.6 : 0.0), radius: 4)
                    Text(model.connectionText)
                        .font(.cn(12, .medium))
                        .tracking(0.3)
                        .foregroundStyle(Palette.ivorySoft)
                        .lineLimit(1)
                        .contentTransition(.opacity)
                }
                .padding(.vertical, 11)
                .contentShape(Rectangle())
            }
            .buttonStyle(PressableButtonStyle(scale: 0.98))
            .padding(.vertical, -11)
            Spacer(minLength: 6)
            rightBadge
                .id(model.phase)
                .transition(.opacity)
        }
        .frame(height: 22)
        .animation(Motion.state, value: model.phase)
        .animation(Motion.state, value: model.connected)
        .animation(Motion.state, value: model.connecting)
        .animation(Motion.state, value: model.pairingInvalid)
        .animation(Motion.state, value: model.pcPaused)
        .animation(Motion.state, value: model.connectionText)
    }

    private var statusColor: Color {
        if model.connecting { return Palette.yellow }
        if model.pairingInvalid { return Palette.red }
        if model.connected { return model.pcPaused ? Palette.amber : Palette.green }
        return Color(hex: 0x3b4a41)
    }

    @ViewBuilder
    private var rightBadge: some View {
        switch model.phase {
        case .recording:
            HStack(spacing: 10) {
                ChipView(text: "TX", color: Palette.ivory)
                Text(Self.format(model.elapsed))
                    .font(.tech(12.5, .semibold))
                    .tracking(1.2)
                    .foregroundStyle(Palette.red)
                    .frame(width: 44, alignment: .trailing)
                    .contentTransition(.numericText())
                    .animation(Motion.state, value: model.elapsed)
            }
        case .processing:
            HStack(spacing: 10) {
                ChipView(text: "CH 01")
                PillView(text: "处理中", color: Palette.amberHi, border: Palette.amber.opacity(0.45), background: Palette.amber.opacity(0.10))
            }
        case .preview:
            HStack(spacing: 10) {
                ChipView(text: "CH 01")
                PillView(text: "待确认", color: Palette.amberHi, border: Palette.amber.opacity(0.45), background: Palette.amber.opacity(0.10))
            }
        case .sent:
            HStack(spacing: 10) {
                ChipView(text: "CH 01")
                PillView(text: "已上屏", color: Palette.green, border: Palette.green.opacity(0.42), background: Palette.green.opacity(0.10))
            }
        case .error:
            HStack(spacing: 10) {
                ChipView(text: "CH 01")
                PillView(text: model.isTokenError ? "需重新配对" : "出错了", color: Palette.red, border: Palette.red.opacity(0.45), background: Palette.red.opacity(0.10))
            }
        case .idle:
            if model.pairingInvalid {
                HStack(spacing: 10) {
                    ChipView(text: "CH 01")
                    PillView(text: "需重新配对", color: Palette.red, border: Palette.red.opacity(0.45), background: Palette.red.opacity(0.10))
                }
            } else if model.connected && model.pcPaused {
                HStack(spacing: 10) {
                    ChipView(text: "CH 01")
                    PillView(text: "电脑已暂停", color: Palette.amberHi, border: Palette.amber.opacity(0.45), background: Palette.amber.opacity(0.10))
                }
            } else {
                HStack(spacing: 10) {
                    ChipView(text: "CH 01")
                    Text("00:00")
                        .font(.tech(12, .medium))
                        .tracking(1.2)
                        .foregroundStyle(Palette.muted)
                        .frame(width: 44, alignment: .trailing)
                }
            }
        }
    }

    static func format(_ t: TimeInterval) -> String {
        let sec = max(0, Int(t))
        return String(format: "%02d:%02d", sec / 60, sec % 60)
    }
}

// MARK: - 显示屏

struct DisplayCardView: View {
    @EnvironmentObject var model: AppModel
    @Environment(\.accessibilityReduceMotion) private var reduceMotion
    var previewFocused: FocusState<Bool>.Binding
    var height: CGFloat = 170
    /// 状态变化时边框光晕脉冲（预览琥珀 / 发送成功绿 / 出错红）。
    @State private var edgePulse = false

    var body: some View {
        GlassCard(cornerRadius: 28) {
            ZStack(alignment: .topLeading) {
                Ellipse()
                    .fill(LinearGradient(colors: [Color.white.opacity(0.13), Color.clear], startPoint: .top, endPoint: .bottom))
                    .frame(width: 250, height: 62)
                    .offset(x: 26, y: -32)
                    .allowsHitTesting(false)
                VStack(alignment: .leading, spacing: 0) {
                    HStack {
                        HStack(spacing: 6) {
                            Circle()
                                .fill(tagDot)
                                .frame(width: 6, height: 6)
                                .shadow(color: tagDot.opacity(0.65), radius: 3)
                            Text(tagText)
                                .font(.tech(9.5, .semibold))
                                .tracking(2.2)
                                .foregroundStyle(tagColor)
                        }
                        Spacer(minLength: 8)
                        Text(model.metaText)
                            .font(.cn(10.5, .medium))
                            .tracking(1)
                            .foregroundStyle(Palette.muted)
                            .lineLimit(1)
                    }
                    .frame(height: 16)
                    bodyContent
                        .id(model.phase)
                        .transition(.opacity.combined(with: .scale(scale: 0.98)))
                        .frame(maxWidth: .infinity, maxHeight: .infinity)
                }
                .padding(.top, 15)
                .padding(.horizontal, 20)
                .padding(.bottom, 10)
            }
            .frame(height: height)
            .clipShape(RoundedRectangle(cornerRadius: 28, style: .continuous))
        }
        .overlay(
            RoundedRectangle(cornerRadius: 28, style: .continuous)
                .stroke(pulseColor.opacity(edgePulse ? 0 : 0.9), lineWidth: 2)
                .shadow(color: pulseColor.opacity(edgePulse ? 0 : 0.55), radius: 12)
                .allowsHitTesting(false)
        )
        .frame(height: height)
        .animation(Motion.state, value: model.phase)
        .animation(Motion.quick, value: model.inCancelZone)
        .onChange(of: model.phase) { _, phase in
            triggerEdgePulse(for: phase)
        }
    }

    private var pulseColor: Color {
        switch model.phase {
        case .preview: return Palette.amber
        case .sent: return Palette.green
        case .error: return Palette.red
        default: return .clear
        }
    }

    private func triggerEdgePulse(for phase: Phase) {
        guard phase == .preview || phase == .sent || phase == .error, !reduceMotion else { return }
        // 先渲染一次高亮描边，再在下一帧淡出（同帧内 false→true 不会产生过渡）
        edgePulse = false
        DispatchQueue.main.async {
            withAnimation(.easeOut(duration: 0.7)) { edgePulse = true }
        }
    }

    private var tagText: String {
        switch model.phase {
        case .idle: return "READY"
        case .recording: return "REC"
        case .processing: return "PROCESSING"
        case .preview: return "PREVIEW"
        case .sent: return "SENT"
        case .error: return "ERROR"
        }
    }

    private var tagDot: Color {
        switch model.phase {
        case .recording, .error: return Palette.red
        case .sent: return Palette.green
        case .processing, .preview: return Palette.amber
        case .idle: return Palette.amber
        }
    }

    private var tagColor: Color {
        switch model.phase {
        case .recording, .error: return Palette.red
        default: return Palette.brassHi
        }
    }

    @ViewBuilder
    private var bodyContent: some View {
        switch model.phase {
        case .idle:
            VStack(spacing: 9) {
                Text("待命中")
                    .font(.cn(31, .bold))
                    .tracking(7)
                    .foregroundStyle(Palette.ivory)
                    .offset(x: 3.5)
                Text("按住下方按键说话 · 松手上滑取消")
                    .font(.cn(11.5, .medium))
                    .tracking(1.2)
                    .foregroundStyle(Palette.muted)
            }
            .frame(maxWidth: .infinity, maxHeight: .infinity)

        case .recording:
            VStack(spacing: 0) {
                Text(model.inCancelZone ? "松开取消" : "正在聆听…")
                    .font(.cn(23, .semibold))
                    .tracking(3)
                    .foregroundStyle(model.inCancelZone ? Palette.amberHi : Palette.ivory)
                    .contentTransition(.opacity)
                LevelBarsView(meter: model.meter, active: !model.inCancelZone)
                    .frame(height: 24)
                    .padding(.top, 11)
                    .padding(.bottom, 7)
                Text(model.inCancelZone ? "松手不发送 · 上滑回可继续" : "松手结束 · 上滑取消")
                    .font(.cn(11.5, .medium))
                    .tracking(1)
                    .foregroundStyle(model.inCancelZone ? Palette.amber : Palette.muted)
                    .contentTransition(.opacity)
            }
            .frame(maxWidth: .infinity, maxHeight: .infinity)

        case .processing:
            VStack(spacing: 10) {
                Text("正在识别…")
                    .font(.cn(23, .semibold))
                    .tracking(3)
                    .foregroundStyle(Palette.ivory)
                ProgressView()
                    .progressViewStyle(.circular)
                    .tint(Palette.amber)
                    .scaleEffect(0.75)
            }
            .frame(maxWidth: .infinity, maxHeight: .infinity)

        case .preview:
            VStack(alignment: .leading, spacing: 5) {
                // 预览结果可直接编辑，点“发送”后连同修改一起提交（/api/commit 的可选 text）
                TextEditor(text: $model.currentText)
                    .focused(previewFocused)
                    .scrollContentBackground(.hidden)
                    .background(Color.clear)
                    .foregroundStyle(Palette.ivory)
                    .tint(Palette.amber)
                    .font(.cn(20, .semibold))
                    .lineSpacing(8)
                    .frame(maxWidth: .infinity, maxHeight: .infinity, alignment: .topLeading)
                    .padding(.horizontal, -4)
                    .padding(.bottom, 4)
                if let message = model.errorMessage, !message.isEmpty {
                    Text(message)
                        .font(.cn(11, .medium))
                        .foregroundStyle(Palette.amberHi)
                        .lineLimit(2)
                }
            }
            .frame(maxWidth: .infinity, maxHeight: .infinity, alignment: .topLeading)
            .padding(.top, 6)

        case .sent:
            SentResultView(text: model.currentText)

        case .error:
            VStack(spacing: 6) {
                Text(model.errorMessage ?? "出错了")
                    .font(.cn(17, .semibold))
                    .lineSpacing(3)
                    .multilineTextAlignment(.center)
                    .foregroundStyle(Palette.ivory)
                    .lineLimit(3)
                    .minimumScaleFactor(0.8)
                if model.isTokenError {
                    Text("请重新扫描电脑端二维码")
                        .font(.cn(11.5, .medium))
                        .tracking(0.5)
                        .foregroundStyle(Palette.muted)
                }
            }
            .frame(maxWidth: .infinity, maxHeight: .infinity)
            .padding(.top, 6)
        }
    }
}

/// 发送成功态：勾号弹入 + 绿色光环扩散（减弱动态效果时直接显示静态结果）。
struct SentResultView: View {
    let text: String
    @Environment(\.accessibilityReduceMotion) private var reduceMotion
    @State private var checkIn = false
    @State private var ring = false

    var body: some View {
        VStack(spacing: 8) {
            ZStack {
                Circle()
                    .stroke(Palette.green.opacity(ring ? 0 : 0.55), lineWidth: 2)
                    .frame(width: 40, height: 40)
                    .scaleEffect(ring ? 2.0 : 0.65)
                    .opacity(ring ? 0 : 0.9)
                HStack(spacing: 8) {
                    Image(systemName: "checkmark")
                        .font(.system(size: 20, weight: .bold))
                        .foregroundStyle(Palette.green)
                        .scaleEffect(checkIn ? 1 : 0.35)
                        .opacity(checkIn ? 1 : 0)
                    Text("已发送到电脑")
                        .font(.cn(22, .bold))
                        .tracking(2)
                        .foregroundStyle(Palette.ivory)
                        .opacity(checkIn ? 1 : 0)
                        .offset(x: checkIn ? 0 : 6)
                }
            }
            .frame(height: 40)
            Text(text.replacingOccurrences(of: "\n", with: " "))
                .font(.cn(12.5, .regular))
                .lineSpacing(3)
                .foregroundStyle(Palette.muted)
                .multilineTextAlignment(.center)
                .lineLimit(2)
                .padding(.horizontal, 6)
        }
        .frame(maxWidth: .infinity, maxHeight: .infinity)
        .onAppear {
            if reduceMotion {
                checkIn = true
                ring = true
                return
            }
            withAnimation(.spring(response: 0.34, dampingFraction: 0.58)) { checkIn = true }
            withAnimation(.easeOut(duration: 0.75).delay(0.05)) { ring = true }
        }
    }
}

struct LevelBarsView: View {
    @ObservedObject var meter: AudioLevelModel
    let active: Bool
    @Environment(\.accessibilityReduceMotion) private var reduceMotion

    private static let pattern: [CGFloat] = [0.35, 0.55, 0.82, 0.45, 0.95, 0.7, 0.4, 0.88, 0.6, 0.92, 0.52, 0.36]
    private let barWidth: CGFloat = 4
    private let barSpacing: CGFloat = 4

    var body: some View {
        TimelineView(.animation(minimumInterval: 1.0 / 60.0, paused: !active || reduceMotion)) { timeline in
            Canvas { context, size in
                let t = timeline.date.timeIntervalSinceReferenceDate
                let lv = CGFloat(max(0.08, min(1, meter.level)))
                let animating = active && !reduceMotion
                let energy: CGFloat = animating ? (0.14 + 0.86 * lv) : (active ? (0.28 + 0.52 * lv) : 0.42)
                let count = Self.pattern.count
                let totalW = CGFloat(count) * barWidth + CGFloat(count - 1) * barSpacing
                let startX = (size.width - totalW) / 2
                let midY = size.height / 2
                for i in 0..<count {
                    let base = Self.pattern[i]
                    let wave: CGFloat
                    if animating {
                        // 两道错相位的行波叠加：竖线随音量起伏，视觉上像声波从左往右流动
                        let p1 = sin(t * 6.8 - Double(i) * 0.62)
                        let p2 = sin(t * 11.7 + Double(i) * 1.43)
                        wave = CGFloat(max(0, min(1, 0.5 + 0.34 * p1 + 0.16 * p2)))
                    } else {
                        wave = 0.55
                    }
                    let factor = max(0.06, min(1, base * energy * (0.42 + 0.58 * wave) + (animating ? 0.04 : 0)))
                    let h = max(5, min(size.height, 5 + (size.height - 5) * factor))
                    let rect = CGRect(x: startX + CGFloat(i) * (barWidth + barSpacing), y: midY - h / 2, width: barWidth, height: h)
                    let path = Path(roundedRect: rect, cornerRadius: barWidth / 2)
                    let topColor: Color = active ? Palette.amberHi : Palette.dim.opacity(0.55)
                    let bottomColor: Color = active ? Palette.amber : Palette.dim.opacity(0.35)
                    context.fill(
                        path,
                        with: .linearGradient(
                            Gradient(colors: [topColor, bottomColor]),
                            startPoint: CGPoint(x: rect.midX, y: rect.minY),
                            endPoint: CGPoint(x: rect.midX, y: rect.maxY)
                        )
                    )
                }
            }
            .frame(maxWidth: .infinity, maxHeight: .infinity)
        }
        .frame(maxWidth: .infinity)
        .frame(height: 24)
        .shadow(color: Palette.amber.opacity(active ? 0.25 : 0), radius: 5)
    }
}

// MARK: - 操作区（模式切换 / 预览 / 错误）

struct ActionAreaView: View {
    @EnvironmentObject var model: AppModel

    var body: some View {
        ZStack {
            Group {
                switch model.phase {
                case .idle:
                    ModeSelectorView()
                        .opacity(model.isPressing ? 0 : 1)
                        .allowsHitTesting(!model.isPressing)
                case .preview:
                    PreviewActionsView()
                case .error:
                    ErrorActionsView()
                default:
                    Color.clear.frame(height: 46)
                }
            }
            .id(model.phase)
            .transition(.opacity.combined(with: .scale(scale: 0.98)))
        }
        .frame(maxWidth: .infinity)
        .animation(Motion.state, value: model.phase)
        .animation(Motion.quick, value: model.isPressing)
    }
}

struct ModeSelectorView: View {
    @EnvironmentObject var model: AppModel

    var body: some View {
        HStack(spacing: 0) {
            segment(title: "预览确认", selected: !model.sendDirect) {
                if model.sendDirect { model.toggleSendDirect() }
            }
            segment(title: "直发", selected: model.sendDirect) {
                if !model.sendDirect { model.toggleSendDirect() }
            }
        }
        .padding(4)
        .frame(width: 236, height: 46)
        .background(RoundedRectangle(cornerRadius: 15, style: .continuous).fill(Color.black.opacity(0.28)))
        .overlay(RoundedRectangle(cornerRadius: 15, style: .continuous).stroke(Color.white.opacity(0.12), lineWidth: 1))
    }

    private func segment(title: String, selected: Bool, action: @escaping () -> Void) -> some View {
        Button(action: action) {
            HStack(spacing: 6) {
                if selected {
                    Circle()
                        .fill(Palette.amber)
                        .frame(width: 6, height: 6)
                        .shadow(color: Palette.amber.opacity(0.7), radius: 3)
                }
                Text(title)
                    .font(.cn(13.5, selected ? .bold : .medium))
                    .tracking(0.5)
                    .foregroundStyle(selected ? Palette.ink : Palette.muted)
            }
            .frame(maxWidth: .infinity, maxHeight: .infinity)
            .background(
                RoundedRectangle(cornerRadius: 12, style: .continuous)
                    .fill(
                        selected
                            ? AnyShapeStyle(LinearGradient(colors: [Color(hex: 0xfbf6e9), Color(hex: 0xe6d8bd)], startPoint: .top, endPoint: .bottom))
                            : AnyShapeStyle(Color.clear)
                    )
            )
            .shadow(color: selected ? Color.black.opacity(0.35) : Color.clear, radius: 4, x: 0, y: 3)
            .animation(Motion.tap, value: selected)
        }
        .buttonStyle(PressableButtonStyle(scale: 0.98))
        .frame(maxWidth: .infinity)
    }
}

struct GhostActionLabel: View {
    let title: String
    let icon: String
    var width: CGFloat? = nil

    var body: some View {
        HStack(spacing: 7) {
            Image(systemName: icon).font(.system(size: 14, weight: .semibold))
            Text(title).font(.cn(15, .semibold)).tracking(1)
        }
        .foregroundStyle(Palette.ivory)
        .frame(width: width)
        .frame(height: 46)
        .frame(maxWidth: width == nil ? .infinity : nil)
        .background(RoundedRectangle(cornerRadius: 16, style: .continuous).fill(Color.white.opacity(0.07)))
        .overlay(RoundedRectangle(cornerRadius: 16, style: .continuous).stroke(Color.white.opacity(0.16), lineWidth: 1))
    }
}

struct PrimaryActionLabel: View {
    let title: String
    let icon: String
    var loading: Bool = false

    var body: some View {
        HStack(spacing: 8) {
            if loading {
                ProgressView()
                    .progressViewStyle(.circular)
                    .tint(Palette.ink)
                    .scaleEffect(0.75)
            } else {
                Image(systemName: icon).font(.system(size: 14, weight: .bold))
            }
            Text(title).font(.cn(16, .bold)).tracking(1.5)
        }
        .foregroundStyle(Palette.ink)
        .frame(maxWidth: .infinity)
        .frame(height: 46)
        .background(
            RoundedRectangle(cornerRadius: 16, style: .continuous)
                .fill(LinearGradient(colors: [Color(hex: 0xffb45a), Color(hex: 0xff9b3d)], startPoint: .top, endPoint: .bottom))
                .shadow(color: Palette.amber.opacity(0.25), radius: 8, x: 0, y: 4)
        )
        .overlay(RoundedRectangle(cornerRadius: 16, style: .continuous).stroke(Color.white.opacity(0.35), lineWidth: 0.8))
    }
}

struct PreviewActionsView: View {
    @EnvironmentObject var model: AppModel

    var body: some View {
        HStack(spacing: 10) {
            Button {
                model.discardPreview()
            } label: {
                GhostActionLabel(title: "重说", icon: "arrow.counterclockwise", width: 128)
            }
            .buttonStyle(PressableButtonStyle())
            .disabled(model.isCommitting)

            Button {
                model.commitPending()
            } label: {
                PrimaryActionLabel(title: model.isCommitting ? "发送中…" : "发送", icon: "arrow.right.to.line", loading: model.isCommitting)
            }
            .buttonStyle(PressableButtonStyle())
            .disabled(model.isCommitting || model.currentText.trimmingCharacters(in: .whitespacesAndNewlines).isEmpty)
        }
        .frame(maxWidth: .infinity)
    }
}

struct ErrorActionsView: View {
    @EnvironmentObject var model: AppModel

    var body: some View {
        Group {
            if model.isTokenError {
                Button {
                    model.openRescanPairing()
                } label: {
                    PrimaryActionLabel(title: "重新扫码配对", icon: "qrcode.viewfinder")
                }
                .buttonStyle(PressableButtonStyle())
            } else if model.canRetry {
                HStack(spacing: 10) {
                    Button {
                        model.dismissError()
                    } label: {
                        GhostActionLabel(title: "重说", icon: "arrow.counterclockwise", width: 128)
                    }
                    .buttonStyle(PressableButtonStyle())
                    Button {
                        model.retryLastAction()
                    } label: {
                        PrimaryActionLabel(title: "重试", icon: "arrow.clockwise")
                    }
                    .buttonStyle(PressableButtonStyle())
                }
            } else {
                Button {
                    model.dismissError()
                } label: {
                    GhostActionLabel(title: "重说", icon: "arrow.counterclockwise")
                }
                .buttonStyle(PressableButtonStyle())
            }
        }
        .frame(maxWidth: .infinity)
    }
}

// MARK: - PTT 区

struct PTTZoneView: View {
    @EnvironmentObject var model: AppModel
    var size: CGFloat = 232

    var body: some View {
        ZStack {
            HStack {
                SideButtonView(title: "记录", icon: "clock") {
                    model.openHistory()
                }
                .disabled(model.phase == .recording || model.phase == .processing)
                Spacer()
                SideButtonView(title: "设置", icon: "slider.horizontal.3") {
                    model.openSettings()
                }
                .disabled(model.isPressing)
            }
            .padding(.horizontal, 22)
            PTTButtonView(scale: size / 232)
        }
        .frame(height: size)
    }
}

struct SideButtonView: View {
    let title: String
    let icon: String
    let action: () -> Void

    var body: some View {
        Button(action: action) {
            VStack(spacing: 4) {
                Image(systemName: icon)
                    .font(.system(size: 17, weight: .semibold))
                    .foregroundStyle(Palette.ivory)
                    .frame(width: 54, height: 54)
                    .background(
                        Circle().fill(
                            LinearGradient(
                                colors: [Color(hex: 0xfaf3e2).opacity(0.13), Color(hex: 0xfaf3e2).opacity(0.03), Color.black.opacity(0.18)],
                                startPoint: .topLeading,
                                endPoint: .bottomTrailing
                            )
                        )
                    )
                    .overlay(Circle().stroke(Palette.line, lineWidth: 1))
                    .shadow(color: .black.opacity(0.35), radius: 8, x: 0, y: 6)
                Text(title)
                    .font(.cn(11, .medium))
                    .tracking(1)
                    .foregroundStyle(Palette.muted)
            }
        }
        .buttonStyle(PressableButtonStyle(scale: 0.94))
        .offset(y: 9)
    }
}
