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
