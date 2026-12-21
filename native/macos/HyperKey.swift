import Carbon.HIToolbox
import CoreGraphics
import Foundation

/// The rules of the Hyper key, kept apart from the event tap so tests can check them.
///
/// Caps Lock is changed to F18 below the event taps (`UserKeyMapping` on each keyboard), since
/// Caps Lock itself reports no release. While F18 is held, every key gets Control, Option and
/// Command (Hyper); with Shift held too, that is Control-Option-Shift-Command. Some keys under
/// Hyper become text keys instead.
public enum HyperKey {
    /// The key that Caps Lock becomes.
    public static let keyCode = Int64(kVK_F18)
    /// HID usages (page 7) for the keyboard's key mapping.
    static let capsLockUsage: Int64 = 0x7_0000_0039
    static let f18Usage: Int64 = 0x7_0000_006D
    static let mappingSource = "HIDKeyboardModifierMappingSrc"
    static let mappingDestination = "HIDKeyboardModifierMappingDst"

    /// The modifiers that Hyper adds.
    public static let flags: CGEventFlags = [.maskControl, .maskAlternate, .maskCommand]
    /// A press and release of Hyper with no other key, within this time, types Escape.
    public static let aloneTimeout: CFTimeInterval = 1

    /// A key that Hyper turns into another key.
    public struct Output: Equatable {
        public let keyCode: Int64
        /// Every modifier of the new key press; the held keys' own are not kept.
        public let flags: CGEventFlags

        init(_ keyCode: Int, _ flags: CGEventFlags = []) {
            self.keyCode = Int64(keyCode)
            // Arrow keys, Page Up and Down and Forward Delete carry these flags from a real keyboard.
            var flags = flags
            switch keyCode {
            case kVK_LeftArrow, kVK_RightArrow, kVK_UpArrow, kVK_DownArrow:
                flags.formUnion([.maskSecondaryFn, .maskNumericPad])
            case kVK_PageUp, kVK_PageDown, kVK_ForwardDelete:
                flags.insert(.maskSecondaryFn)
            default: break
            }
            self.flags = flags
        }

        public static func == (lhs: Output, rhs: Output) -> Bool {
            lhs.keyCode == rhs.keyCode && lhs.flags.rawValue == rhs.flags.rawValue
        }
    }

    /// Keys that move, with Shift to select as they move.
    static let movement: [Int: Output] = [
        kVK_ANSI_H: Output(kVK_LeftArrow),
        kVK_ANSI_J: Output(kVK_DownArrow),
        kVK_ANSI_K: Output(kVK_UpArrow),
        kVK_ANSI_L: Output(kVK_RightArrow),
        kVK_ANSI_Semicolon: Output(kVK_LeftArrow, .maskAlternate),
        kVK_ANSI_Quote: Output(kVK_RightArrow, .maskAlternate),
        kVK_ANSI_U: Output(kVK_PageUp),
        kVK_ANSI_P: Output(kVK_PageDown),
        kVK_ANSI_I: Output(kVK_LeftArrow, .maskCommand),
        kVK_ANSI_O: Output(kVK_RightArrow, .maskCommand),
    ]

    /// Keys that delete or type, without Shift only.
    static let editing: [Int: Output] = [
        kVK_ANSI_N: Output(kVK_Delete, .maskAlternate),
        kVK_ANSI_M: Output(kVK_Delete),
        kVK_ANSI_Comma: Output(kVK_ForwardDelete),
        kVK_ANSI_Period: Output(kVK_ForwardDelete, .maskAlternate),
        kVK_Space: Output(kVK_Return),
        kVK_Delete: Output(kVK_ForwardDelete),
    ]

    /// What Hyper and this key do, given the modifiers held on the keyboard itself. Nil when the
    /// key keeps its own code and only gets Hyper's modifiers. Another held modifier (Control,
    /// Option, Command) means the person wants Hyper with it, so nothing is changed then.
    public static func output(for keyCode: Int64, held: CGEventFlags) -> Output? {
        let others = held.intersection([.maskControl, .maskAlternate, .maskCommand])
        guard others.isEmpty else { return nil }
        let key = Int(keyCode)
        if held.contains(.maskShift) {
            guard let move = movement[key] else { return nil }
            return Output(Int(move.keyCode), move.flags.union(.maskShift))
        }
        return movement[key] ?? editing[key]
    }

    /// Whether this key under Hyper turns Caps Lock on or off.
    public static func togglesCapsLock(_ keyCode: Int64) -> Bool {
        keyCode == Int64(kVK_Escape)
    }

    /// The modifiers a key press gets while Hyper is held: the held ones plus Hyper's.
    public static func flags(adding held: CGEventFlags) -> CGEventFlags {
        held.union(flags)
    }

    // MARK: Key mapping

    /// A keyboard's mapping with Caps Lock sent to F18. Any other mapping of Caps Lock gives way;
    /// every other entry stays.
    static func mapping(adding current: [[String: Any]]?) -> [[String: Any]] {
        var mapping = (current ?? []).filter { ($0[mappingSource] as? NSNumber)?.int64Value != capsLockUsage }
        mapping.append([mappingSource: capsLockUsage, mappingDestination: f18Usage])
        return mapping
    }

    /// A keyboard's mapping without this app's entry.
    static func mapping(removing current: [[String: Any]]?) -> [[String: Any]] {
        (current ?? []).filter { !isOwnEntry($0) }
    }

    static func hasCaps(_ current: [[String: Any]]?) -> Bool {
        current?.contains { ($0[mappingSource] as? NSNumber)?.int64Value == capsLockUsage } ?? false
    }

    static func hasOwnEntry(_ current: [[String: Any]]?) -> Bool {
        (current ?? []).contains(where: isOwnEntry)
    }

    private static func isOwnEntry(_ entry: [String: Any]) -> Bool {
        (entry[mappingSource] as? NSNumber)?.int64Value == capsLockUsage
            && (entry[mappingDestination] as? NSNumber)?.int64Value == f18Usage
    }
}
