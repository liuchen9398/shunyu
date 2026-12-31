import SwiftUI

/// PTT 主键：素材图（常态象牙白 / 按下态琥珀）+ 按下时覆盖素材自带文字，换成“松开结束 / 松开取消”。
struct PTTButtonView: View {
    @EnvironmentObject var model: AppModel

    var body: some View {
        ZStack {
            Image(model.isPressing ? "ptt-pressed" : "ptt-idle")
                .resizable()
                .interpolation(.high)
                .frame(width: 232, height: 232)

            if model.isPressing {
                // 遮住素材上的“按住说话 / PTT”，换成当前动作文案
                ZStack {
                    Ellipse()
                        .fill(
                            LinearGradient(
                                colors: [Color(hex: 0xfbe2ba), Color(hex: 0xf3b361), Color(hex: 0xe79c44)],
                                startPoint: .top,
                                endPoint: .bottom
                            )
                        )
                        .frame(width: 188, height: 94)
                        .blur(radius: 8)
                    VStack(spacing: 4) {
                        Text(model.inCancelZone ? "松开取消" : "松开结束")
                            .font(.cn(23, .heavy))
                            .tracking(1.5)
                            .foregroundStyle(Palette.ink)
                        Text(model.inCancelZone ? "CANCEL" : "RELEASE")
                            .font(.tech(10, .semibold))
                            .tracking(3)
                            .foregroundStyle(Palette.ink.opacity(0.72))
                    }
                }
                .offset(y: 4)
                .allowsHitTesting(false)
            }
        }
        .scaleEffect(model.isPressing ? 0.98 : 1.0)
        .offset(y: model.isPressing ? 2 : 0)
        .animation(.easeOut(duration: 0.1), value: model.isPressing)
        .contentShape(Rectangle())
        .gesture(
            DragGesture(minimumDistance: 0)
                .onChanged { value in
                    model.pttChanged(value.translation)
                }
                .onEnded { value in
                    model.pttEnded(value.translation)
                }
        )
        .accessibilityLabel("按住说话")
        .accessibilityHint("按住说话，松手识别；上滑取消")
    }
}
