// What the app tells the Live Activity. Compiled into both.
import ActivityKit

@available(iOS 16.2, *)
struct LunaActivity: ActivityAttributes {
    struct ContentState: Codable, Hashable {
        var state: Int // 0 waiting for the name, 1 listening, 2 thinking, 3 speaking
        var text: String
        var english: Bool
    }
}
