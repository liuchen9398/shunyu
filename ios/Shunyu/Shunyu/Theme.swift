import SwiftUI

extension Color {
    /// 0xRRGGBB
    init(hex: UInt, alpha: Double = 1.0) {
        self.init(
            .sRGB,
            red: Double((hex >> 16) & 0xFF) / 255.0,
            green: Double((hex >> 8) & 0xFF) / 255.0,
            blue: Double(hex & 0xFF) / 255.0,
            opacity: alpha
        )
    }
}

enum Palette {
    static let carbon = Color(hex: 0x0f1512)
    static let pine = Color(hex: 0x1d2922)
    static let pineDark = Color(hex: 0x151e19)
    static let ivory = Color(hex: 0xf0e8d4)
    static let ivorySoft = Color(hex: 0xd9cdb4)
    static let muted = Color(hex: 0xa9a18d)
    static let dim = Color(hex: 0x7d7869)
    static let brass = Color(hex: 0xc69a5d)
    static let brassHi = Color(hex: 0xf1d5a2)
    static let brassLo = Color(hex: 0x7a5a33)
    static let amber = Color(hex: 0xff9b3d)
    static let amberHi = Color(hex: 0xffc073)
    static let amberDeep = Color(hex: 0xd67b24)
    static let red = Color(hex: 0xff5d50)
    static let green = Color(hex: 0x63d59a)
    static let yellow = Color(hex: 0xffc84a)
    static let ink = Color(hex: 0x2c2113)
    static let line = Color(hex: 0xf7efdb).opacity(0.16)
    static let line2 = Color(hex: 0xf7efdb).opacity(0.30)
}

extension Font {
    static func cn(_ size: CGFloat, _ weight: Font.Weight = .regular) -> Font {
        .system(size: size, weight: weight)
    }

    static func tech(_ size: CGFloat, _ weight: Font.Weight = .semibold) -> Font {
        .system(size: size, weight: weight, design: .monospaced)
    }
}

/// 统一动效曲线：按压回弹、状态切换、手势反馈、页面转场。
enum Motion {
    static let tap = Animation.spring(response: 0.25, dampingFraction: 0.8)
    static let state = Animation.easeInOut(duration: 0.2)
    static let quick = Animation.easeInOut(duration: 0.16)
    static let page = Animation.easeInOut(duration: 0.28)
    static let panel = Animation.spring(response: 0.34, dampingFraction: 0.86)
}

/// 全 App 统一的按压反馈（scale + opacity）。
struct PressableButtonStyle: ButtonStyle {
    var scale: CGFloat = 0.97

    func makeBody(configuration: Configuration) -> some View {
        configuration.label
            .scaleEffect(configuration.isPressed ? scale : 1)
            .opacity(configuration.isPressed ? 0.86 : 1)
            .animation(Motion.tap, value: configuration.isPressed)
    }
}

/// 二级页面左上角返回按钮（视觉 36pt，命中区扩到 44pt）。
struct BackButton: View {
    var title: String = "返回"
    let action: () -> Void

    var body: some View {
        Button(action: action) {
            HStack(spacing: 5) {
                Image(systemName: "chevron.left").font(.system(size: 14, weight: .bold))
                Text(title).font(.cn(14, .semibold)).tracking(1)
            }
            .foregroundStyle(Palette.ivory)
            .padding(.horizontal, 14)
            .frame(height: 36)
            .background(Capsule().fill(Color.white.opacity(0.08)))
            .overlay(Capsule().stroke(Palette.line, lineWidth: 1))
            .frame(height: 44)
            .contentShape(Rectangle())
        }
        .buttonStyle(PressableButtonStyle())
    }
}
