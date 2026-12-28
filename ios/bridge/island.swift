// luna_island of luna.h. ActivityKit has no Objective-C.
import ActivityKit
import Foundation

@available(iOS 16.2, *)
@MainActor
private enum Island {
    static var shown: Activity<LunaActivity>?

    static func show(_ state: LunaActivity.ContentState, alert: Bool) async {
        let content = ActivityContent(state: state, staleDate: nil, relevanceScore: Double(state.state))
        // One that an earlier run of the app left is taken over.
        shown = shown ?? Activity<LunaActivity>.activities.first
        if let shown, shown.activityState == .active || shown.activityState == .stale {
            let notice = AlertConfiguration(title: "Luna", body: LocalizedStringResource(stringLiteral: state.english ? "I am listening" : "Pode falar"),
                                            sound: .default)
            await shown.update(content, alertConfiguration: alert ? notice : nil)
            return
        }
        // iOS starts one only while the app is in front, and not at all when the person turned them off.
        guard ActivityAuthorizationInfo().areActivitiesEnabled else { return }
        shown = try? Activity.request(attributes: LunaActivity(), content: content)
    }

    static func end() async {
        for one in Activity<LunaActivity>.activities { await one.end(nil, dismissalPolicy: .immediate) }
        shown = nil
    }
}

@_cdecl("luna_island")
public func lunaIsland(_ state: Int32, _ text: UnsafePointer<CChar>?, _ alert: Int32) {
    guard #available(iOS 16.2, *) else { return }
    // The state of an activity may have 4 KB.
    let words = String((text.map { String(cString: $0) } ?? "").prefix(300))
    let english = luna_language() == 1
    Task { @MainActor in
        if state < 0 { await Island.end() }
        else { await Island.show(.init(state: Int(state), text: words, english: english), alert: alert != 0) }
    }
}
