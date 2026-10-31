import SwiftUI
import UIKit

/// Design tokens for the "Paper" look: warm off-white ground, serif headlines,
/// one burnt-orange accent. Every color has a light and a dark value; iOS
/// picks between them when the system appearance changes, so views never
/// check the color scheme themselves.
enum Theme {
    static let paper = Color(uiColor: .dynamic(light: 0xF6F3EC, dark: 0x16140F))
    static let accent = Color(uiColor: .dynamic(light: 0xB23A0A, dark: 0xF08A5D))
    static let ink = Color(uiColor: .dynamic(light: 0x1D1B16, dark: 0xEFEBE0))
    static let card = Color(uiColor: .dynamic(light: 0xFFFDF8, dark: 0x1F1C16))
    static let inkSecondary = Color(uiColor: .dynamic(light: 0x2E2B24, dark: 0xD6D0C2))
    static let muted = Color(uiColor: .dynamic(light: 0x6B665B, dark: 0x9C9686))
    static let hairline = Color(uiColor: .dynamic(light: 0xDDD7C9, dark: 0x332F26))
    static let rail = Color(uiColor: .dynamic(light: 0xD8CFBA, dark: 0x4A4437))
    static let hot = Color(uiColor: .dynamic(light: 0xC2410C, dark: 0xF08A5D))

    /// Stories at or above this many points get the orange dot in the list.
    static let hotPointsThreshold = 300

    /// System serif (New York) at a Dynamic Type text style. Using a text
    /// style instead of a fixed point size lets it scale with the user's
    /// text-size setting.
    static func serif(_ style: Font.TextStyle, weight: Font.Weight = .semibold) -> Font {
        .system(style, design: .serif).weight(weight)
    }
}

extension UIColor {
    static func dynamic(light: UInt32, dark: UInt32) -> UIColor {
        UIColor { traits in
            let hex = traits.userInterfaceStyle == .dark ? dark : light
            return UIColor(
                red: CGFloat((hex >> 16) & 0xFF) / 255,
                green: CGFloat((hex >> 8) & 0xFF) / 255,
                blue: CGFloat(hex & 0xFF) / 255,
                alpha: 1
            )
        }
    }
}

extension View {
    /// Row styling shared by every `List` in the app: paper background and
    /// hairline separators instead of the default grouped-gray look.
    func paperRow() -> some View {
        listRowBackground(Theme.paper)
            .listRowSeparatorTint(Theme.hairline)
    }
}
