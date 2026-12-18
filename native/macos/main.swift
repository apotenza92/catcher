import AppKit
import Foundation

// No raw key events leave this process. The parent holds stdin open for the
// lifetime of the session. EOF also restores the mapping after a parent crash.
func reply(_ message: String) {
    FileHandle.standardOutput.write(Data((message + "\n").utf8))
}

let args = Set(CommandLine.arguments.dropFirst())
if args.contains("--insert") { exit(insertDictation() ? 0 : 1) }
if args.contains("--test") {
    precondition(HyperKey.output(for: 4, held: [])?.keyCode == 123)
    precondition(HyperKey.output(for: 34, held: [.maskShift])?.flags.contains(.maskCommand) == true)
    precondition(HyperKey.output(for: 34, held: [.maskShift])?.flags.contains(.maskShift) == true)
    precondition(HyperKey.output(for: 34, held: [.maskControl]) == nil)
    precondition(HyperKey.appKeys.count == 9)
    precondition(HyperKey.pastesPlainText(9, held: []))
    precondition(HyperKey.togglesCapsLock(53))
    precondition(InstantSpacesFeature.target(for: .desktop(1), current: 0, spaces: [true,false,true]) == 2)
    precondition(InstantSpacesFeature.target(for: .next, current: 2, spaces: [true,false,true]) == 0)
    precondition(InstantSpacesFeature.target(for: .previous, current: 0, spaces: [true,false,true]) == 2)
    let other = [[HyperKey.mappingSource: 123, HyperKey.mappingDestination: 456]]
    let mapped = HyperKey.mapping(adding: other)
    precondition(HyperKey.hasOwnEntry(mapped) && HyperKey.mapping(removing: mapped).count == 1)
    reply("ok")
    exit(0)
}
guard args.contains("--keyboard") else {exit(2)}
let hyper = HyperKeyFeature()
let spaces = InstantSpacesFeature()
func conflict() -> Bool {
    for app in NSWorkspace.shared.runningApplications {
        guard let id=app.bundleIdentifier, id=="com.apotenza.SimpleMacFixes" || id=="com.apotenza.SimpleMacFixes.dev" else {continue}
        let prefs=UserDefaults(suiteName:id)
        if prefs?.bool(forKey:"feature.hyperKey.enabled") == true ||
            (args.contains("--spaces") && prefs?.bool(forKey:"feature.desktopShortcuts.enabled") == true) {return true}
    }
    return false
}
if conflict() || HyperKeyFeature.hasCapsMapping() {
    reply("Disable Hyper and Space shortcuts in Simple Mac Fixes and remove other Caps mappings first.")
    exit(1)
}
if args.contains("--check") { reply("No conflicting Caps Lock mapping detected."); exit(0) }
guard AXIsProcessTrusted() else {
    reply("Allow Input Router in System Settings → Privacy & Security → Accessibility.")
    exit(1)
}
if args.contains("--spaces") {
    spaces.configure(systemShortcuts: false, desktopShortcuts: true)
    guard spaces.start() else {reply("Space switching unavailable. Try turning off desktop shortcuts.");exit(1)}
}
guard hyper.start() else {spaces.stop(); reply("Could not start the keyboard event tap.");exit(1)}
func finish() {
    hyper.stop()
    spaces.stop()
    exit(0)
}
DispatchQueue.global().async {
    _ = readLine()
    DispatchQueue.main.async { finish() }
}
let watcher=Timer.scheduledTimer(withTimeInterval: 2, repeats:true) { _ in
    if conflict() { finish() }
}
reply("ready")
RunLoop.main.run()
