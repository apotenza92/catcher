import Carbon.HIToolbox
import CoreGraphics
import Foundation


private func output(_ key: Int, _ held: CGEventFlags = []) -> HyperKey.Output? {
    HyperKey.output(for: Int64(key), held: held)
}

private func modifiers(_ output: HyperKey.Output?) -> CGEventFlags {
    (output?.flags ?? []).intersection([.maskShift, .maskControl, .maskAlternate, .maskCommand])
}

private func hjklAreTheArrowKeys() {
    precondition(output(kVK_ANSI_H)?.keyCode == Int64(kVK_LeftArrow))
    precondition(output(kVK_ANSI_J)?.keyCode == Int64(kVK_DownArrow))
    precondition(output(kVK_ANSI_K)?.keyCode == Int64(kVK_UpArrow))
    precondition(output(kVK_ANSI_L)?.keyCode == Int64(kVK_RightArrow))
    precondition(modifiers(output(kVK_ANSI_J)).isEmpty)
    // An arrow from a real keyboard carries these flags.
    precondition(output(kVK_ANSI_J)?.flags.contains([.maskSecondaryFn, .maskNumericPad]) == true)
}

private func shiftSelectsAsTheKeysMove() {
    let down = output(kVK_ANSI_J, .maskShift)
    precondition(down?.keyCode == Int64(kVK_DownArrow))
    precondition(modifiers(down) == .maskShift)
    let wordBack = output(kVK_ANSI_Semicolon, .maskShift)
    precondition(wordBack?.keyCode == Int64(kVK_LeftArrow))
    precondition(modifiers(wordBack) == [.maskShift, .maskAlternate])
    let lineEnd = output(kVK_ANSI_O, .maskShift)
    precondition(modifiers(lineEnd) == [.maskShift, .maskCommand])
}

private func wordLineAndPageKeys() {
    precondition(output(kVK_ANSI_Semicolon) == HyperKey.Output(kVK_LeftArrow, .maskAlternate))
    precondition(output(kVK_ANSI_Quote) == HyperKey.Output(kVK_RightArrow, .maskAlternate))
    precondition(output(kVK_ANSI_I) == HyperKey.Output(kVK_LeftArrow, .maskCommand))
    precondition(output(kVK_ANSI_O) == HyperKey.Output(kVK_RightArrow, .maskCommand))
    precondition(output(kVK_ANSI_U)?.keyCode == Int64(kVK_PageUp))
    precondition(output(kVK_ANSI_P)?.keyCode == Int64(kVK_PageDown))
}

private func deleteAndTypingKeysWorkWithoutShiftOnly() {
    precondition(output(kVK_ANSI_M) == HyperKey.Output(kVK_Delete))
    precondition(output(kVK_ANSI_N) == HyperKey.Output(kVK_Delete, .maskAlternate))
    precondition(output(kVK_ANSI_Comma) == HyperKey.Output(kVK_ForwardDelete))
    precondition(output(kVK_ANSI_Period) == HyperKey.Output(kVK_ForwardDelete, .maskAlternate))
    precondition(output(kVK_Space) == HyperKey.Output(kVK_Return))
    precondition(output(kVK_Delete) == HyperKey.Output(kVK_ForwardDelete))
    // With Shift these stay Hyper shortcuts (⌃⌥⇧⌘M and so on).
    precondition(output(kVK_ANSI_M, .maskShift) == nil)
    precondition(output(kVK_Space, .maskShift) == nil)
}

private func otherKeysAndOtherModifiersKeepTheirOwnCode() {
    precondition(output(kVK_ANSI_A) == nil)
    precondition(output(kVK_ANSI_1) == nil)
    precondition(output(kVK_ANSI_J, .maskCommand) == nil)
    precondition(HyperKey.flags(adding: .maskShift) == [.maskShift, .maskControl, .maskAlternate, .maskCommand])
}

private func escapeTurnsCapsLockOnOrOff() {
    precondition(HyperKey.togglesCapsLock(Int64(kVK_Escape)))
    precondition(!HyperKey.togglesCapsLock(Int64(kVK_ANSI_A)))
}

private func theMappingKeepsAKeyboardsOtherEntries() {
    let swap: [String: Any] = [HyperKey.mappingSource: NSNumber(value: Int64(0x7_0000_00E2)),
                               HyperKey.mappingDestination: NSNumber(value: Int64(0x7_0000_00E3))]
    let capsToEscape: [String: Any] = [HyperKey.mappingSource: NSNumber(value: HyperKey.capsLockUsage),
                                       HyperKey.mappingDestination: NSNumber(value: Int64(0x7_0000_0029))]
    let added = HyperKey.mapping(adding: [swap, capsToEscape])
    precondition(added.count == 2)
    precondition(HyperKey.hasOwnEntry(added))
    precondition((added[0][HyperKey.mappingSource] as? NSNumber)?.int64Value == 0x7_0000_00E2)
    let removed = HyperKey.mapping(removing: added)
    precondition(removed.count == 1)
    precondition(!HyperKey.hasOwnEntry(removed))
    precondition(HyperKey.mapping(adding: nil).count == 1)
    precondition(HyperKey.mapping(removing: nil).isEmpty)
}

@main struct HyperKeyTests {
    static func main() {
        hjklAreTheArrowKeys()
        shiftSelectsAsTheKeysMove()
        wordLineAndPageKeys()
        deleteAndTypingKeysWorkWithoutShiftOnly()
        otherKeysAndOtherModifiersKeepTheirOwnCode()
        escapeTurnsCapsLockOnOrOff()
        theMappingKeepsAKeyboardsOtherEntries()
    }
}
