import Combine
import SwiftUI
import UIKit

@main
struct ShunyuApp: App {
    var body: some Scene {
        WindowGroup {
            RootView()
        }
    }
}

struct RootView: View {
    @StateObject private var model = AppModel()
    @Environment(\.scenePhase) private var scenePhase
    @Environment(\.accessibilityReduceMotion) private var reduceMotion

    var body: some View {
        ZStack {
            MetalBackground()
            if model.pairing == nil {
                PairingView(mode: .initial)
                    .transition(.opacity)
                    .zIndex(1)
            } else {
                HomeView()
                    .transition(.opacity)
                    .zIndex(0)
                if model.showSettings {
                    // 设置页为原生系统样式（自带不透明系统背景），不再套复古金属背景
                    SettingsView()
                        .transition(pageTransition)
                        .zIndex(3)
                }
                if model.showHistory {
                    pageLayer { HistoryView() }
                        .zIndex(4)
                }
                if model.showSend {
                    pageLayer { SendView() }
                        .zIndex(5)
                }
            }
            if model.showPairing && model.pairing != nil {
                pageLayer { PairingView(mode: .reScan) }
                    .zIndex(10)
            }
            ToastOverlay()
                .zIndex(20)
        }
        .environmentObject(model)
        .preferredColorScheme(preferredScheme)
        .task { model.bootstrap() }
        .onChange(of: scenePhase) { _, newPhase in
            if newPhase == .active {
                model.appDidBecomeActive()
            } else if newPhase == .background {
                model.appDidEnterBackground()
            }
        }
        .onReceive(Timer.publish(every: 6, on: .main, in: .common).autoconnect()) { _ in
            model.periodicReconnect()
        }
    }

    /// 主页保持暗色复古皮肤；设置、记录、发送、重新扫码配对等原生页面跟随系统外观。
    private var preferredScheme: ColorScheme? {
        if model.showSettings || model.showHistory || model.showSend || model.showPairing {
            return nil
        }
        return .dark
    }

    /// 原生二级页面使用系统分组背景 + 从右滑入过渡，避免透出下层页面造成重叠观感。
    private func pageLayer<Content: View>(@ViewBuilder content: () -> Content) -> some View {
        ZStack {
            Color(.systemGroupedBackground).ignoresSafeArea()
            content()
        }
        .transition(pageTransition)
    }

    /// 减弱动态效果时改为纯淡入淡出。
    private var pageTransition: AnyTransition {
        if reduceMotion {
            return .opacity
        }
        return .asymmetric(
            insertion: .move(edge: .trailing).combined(with: .opacity),
            removal: .move(edge: .trailing).combined(with: .opacity)
        )
    }
}

struct MetalBackground: View {
    var body: some View {
        GeometryReader { geo in
            Image("bg-metal")
                .resizable()
                .scaledToFill()
                .frame(width: geo.size.width, height: geo.size.height)
                .clipped()
        }
        .ignoresSafeArea()
        .background(Palette.carbon)
    }
}

struct ToastOverlay: View {
    @EnvironmentObject var model: AppModel

    /// 原生页面里用系统材质提示，主页保留复古胶囊。
    private var nativeStyle: Bool {
        model.showSettings || model.showHistory || model.showSend || model.showPairing
    }

    var body: some View {
        VStack {
            Spacer()
            if !model.toast.isEmpty {
                Text(model.toast)
                    .font(nativeStyle ? .subheadline.weight(.medium) : .cn(12.5, .medium))
                    .foregroundStyle(nativeStyle ? Color.primary : Palette.ivory)
                    .multilineTextAlignment(.center)
                    .padding(.horizontal, 16)
                    .padding(.vertical, 9)
                    .background {
                        if nativeStyle {
                            Capsule().fill(.regularMaterial)
                        } else {
                            Capsule().fill(Color(hex: 0x0b100e).opacity(0.94))
                        }
                    }
                    .overlay {
                        if nativeStyle {
                            Capsule().stroke(Color.primary.opacity(0.08), lineWidth: 0.5)
                        } else {
                            Capsule().stroke(Palette.brass.opacity(0.42), lineWidth: 1)
                        }
                    }
                    .shadow(color: .black.opacity(nativeStyle ? 0.18 : 0.45), radius: 10, x: 0, y: 4)
                    .padding(.horizontal, 28)
                    .padding(.bottom, 74)
                    .id(model.toastSeq)
                    .transition(.opacity.combined(with: .move(edge: .bottom)))
            }
        }
        .animation(Motion.panel, value: model.toastSeq)
        .animation(Motion.state, value: model.toast)
        .allowsHitTesting(false)
    }
}

struct GlassCard<Content: View>: View {
    var cornerRadius: CGFloat = 28
    private let content: () -> Content

    init(cornerRadius: CGFloat = 28, @ViewBuilder content: @escaping () -> Content) {
        self.cornerRadius = cornerRadius
        self.content = content
    }

    var body: some View {
        content()
            .background(
                RoundedRectangle(cornerRadius: cornerRadius, style: .continuous)
                    .fill(
                        LinearGradient(
                            colors: [
                                Color(hex: 0xfaf3e2).opacity(0.16),
                                Color(hex: 0xfaf3e2).opacity(0.055),
                                Color(hex: 0x050806).opacity(0.20),
                            ],
                            startPoint: .topLeading,
                            endPoint: .bottomTrailing
                        )
                    )
            )
            .overlay(
                RoundedRectangle(cornerRadius: cornerRadius, style: .continuous)
                    .stroke(Color(hex: 0xfaf3e2).opacity(0.20), lineWidth: 1)
            )
            .shadow(color: Color.black.opacity(0.36), radius: 12, x: 0, y: 10)
    }
}

struct ChipView: View {
    let text: String
    var color: Color = Palette.brassHi

    var body: some View {
        Text(text)
            .font(.tech(10, .semibold))
            .tracking(1.6)
            .foregroundStyle(color)
            .padding(.horizontal, 6)
            .padding(.vertical, 2)
            .background(RoundedRectangle(cornerRadius: 3).fill(Color.black.opacity(0.20)))
            .overlay(RoundedRectangle(cornerRadius: 3).stroke(Palette.brass.opacity(0.42), lineWidth: 1))
    }
}

struct PillView: View {
    let text: String
    var color: Color
    var border: Color
    var background: Color

    var body: some View {
        Text(text)
            .font(.cn(11, .medium))
            .tracking(1)
            .foregroundStyle(color)
            .padding(.horizontal, 9)
            .padding(.vertical, 2.5)
            .background(Capsule().fill(background))
            .overlay(Capsule().stroke(border, lineWidth: 1))
    }
}
