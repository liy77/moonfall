// Luna on the lock screen and in the Dynamic Island. iOS lets no app draw over another one: this
// is the place that it gives for it.
import ActivityKit
import SwiftUI
import WidgetKit

private let glow: [Color] = [
    Color(red: 0.30, green: 0.38, blue: 1.00), Color(red: 0.62, green: 0.36, blue: 0.98), Color(red: 0.98, green: 0.36, blue: 0.62),
    Color(red: 1.00, green: 0.62, blue: 0.32), Color(red: 0.24, green: 0.80, blue: 0.96), Color(red: 0.30, green: 0.38, blue: 1.00),
]

@available(iOS 16.2, *)
private struct Orb: View {
    let state: Int
    let size: CGFloat
    var body: some View {
        ZStack {
            Circle().fill(AngularGradient(colors: glow, center: .center, angle: .degrees(Double(state) * 90)))
                .blur(radius: size * 0.12)
            Circle().fill(RadialGradient(colors: [.white.opacity(0.85), .clear], center: .init(x: 0.38, y: 0.32), startRadius: 0, endRadius: size * 0.5))
            if state == 1 { Image(systemName: "waveform").font(.system(size: size * 0.42, weight: .semibold)).foregroundStyle(.white) }
        }
        .frame(width: size, height: size)
        .opacity(state == 0 ? 0.55 : 1)
    }
}

@available(iOS 16.2, *)
private extension LunaActivity.ContentState {
    var title: String {
        switch state {
        case 1: return english ? "I am listening" : "Pode falar"
        case 2: return english ? "Thinking…" : "Pensando…"
        case 3: return "Luna"
        default: return english ? "Say “Hey Luna”" : "Diga “Ei Luna”"
        }
    }
}

@available(iOS 16.2, *)
struct LunaLiveActivity: Widget {
    var body: some WidgetConfiguration {
        ActivityConfiguration(for: LunaActivity.self) { context in
            HStack(spacing: 14) {
                Orb(state: context.state.state, size: 44)
                words(context.state)
                Spacer(minLength: 0)
            }
            .padding(16)
            .activityBackgroundTint(Color(red: 0.05, green: 0.07, blue: 0.13).opacity(0.85))
            .activitySystemActionForegroundColor(.white)
            .widgetURL(address(context.state))
        } dynamicIsland: { context in
            DynamicIsland {
                DynamicIslandExpandedRegion(.leading) { Orb(state: context.state.state, size: 48).padding(.leading, 4) }
                DynamicIslandExpandedRegion(.center) { words(context.state).frame(maxWidth: .infinity, alignment: .leading) }
                DynamicIslandExpandedRegion(.bottom) {
                    Capsule().fill(LinearGradient(colors: glow, startPoint: .leading, endPoint: .trailing))
                        .frame(height: 5).blur(radius: 3).opacity(context.state.state == 0 ? 0.3 : 1)
                }
            } compactLeading: {
                Orb(state: context.state.state, size: 22)
            } compactTrailing: {
                Image(systemName: ["moon.fill", "waveform", "ellipsis", "speaker.wave.2.fill"][min(max(context.state.state, 0), 3)])
                    .foregroundStyle(glow[1])
            } minimal: {
                Orb(state: context.state.state, size: 20)
            }
            .keylineTint(glow[1])
            .widgetURL(address(context.state))
        }
    }

    // A touch while she waits starts a conversation; otherwise it only shows it.
    private func address(_ state: LunaActivity.ContentState) -> URL? {
        URL(string: state.state == 0 ? "moonfall://talk" : "moonfall://show")
    }

    private func words(_ state: LunaActivity.ContentState) -> some View {
        VStack(alignment: .leading, spacing: 3) {
            Text(state.title).font(.headline).foregroundStyle(.white)
            if !state.text.isEmpty { Text(state.text).font(.subheadline).foregroundStyle(.white.opacity(0.85)).lineLimit(3) }
        }
    }
}

@available(iOS 16.2, *)
@main
struct LunaWidgets: WidgetBundle {
    var body: some Widget { LunaLiveActivity() }
}
