import AppKit
import Foundation

// No raw key events leave this process. The parent holds stdin open for the
// lifetime of the session. EOF also restores the mapping after a parent crash.
func reply(_ message: String) {
    FileHandle.standardOutput.write(Data((message + "\n").utf8))
}

let args = Set(CommandLine.arguments.dropFirst())
if args.contains("--grammar-available") { exit(grammarAvailable() ? 0 : 1) }
if args.contains("--grammar") { correctGrammar() }
if args.contains("--insert") { exit(insertDictation()) }
if args.contains("--destinations") {
    FileHandle.standardOutput.write(try JSONEncoder().encode(installedDestinations()))
    exit(0)
}
if args.contains("--capture") { exit(captureDraft()) }
if args.contains("--test") {
    let matches = AttachmentControls.matches
    precondition(matches(["image.png"], ["image.png"], "hello", "hello \n\nimage.png ", 0))
    precondition(matches(["net.png"], ["net.png","notes.txt"], "hello", "hello \n\nnotes.txt \n\nnet.png ", 0))
    precondition(matches(["net.png"], ["net.png"], "", "net.png ", 0))
    precondition(!matches([], ["net.png","notes.txt"], "hello", "hello \n\nnotes.txt \n\nnet.png ", 0))
    precondition(matches(["image_4e93f1.png"], ["image.png"], "hello", "hello\n", 3))
    precondition(matches(["image.webp"], ["image.png"], "hello", "hello", 1))
    precondition(matches(["image(12).webp","notes(1).txt"], ["image.png","notes.txt"], "hello", "hello", 1))
    precondition(!matches(["notes(1).txt"], ["notes.txt"], "hello", "hello", 2))
    precondition(matches(["1797909595289_image.png"], ["image.png"], "hello", "hello", 2))
    precondition(matches(["a.pdf","b.png"], ["b.png","a.pdf"], "", "\n", 1))
    precondition(!matches(["image.png"], ["image.png","extra.png"], "hello", "hello", 0))
    precondition(!matches(["a.png","a.png"], ["a.png","b.png"], "hello", "hello", 1))
    precondition(!matches(["image.png"], ["image.png"], "hello", "edited", 2))
    precondition(promptLink("a&b=c #1\n🌱 + 100%", target: 1)?.absoluteString
        == "codex://threads/new?mode=chat&prompt=a%26b%3Dc%20%231%0A%F0%9F%8C%B1%20%2B%20100%25")
    precondition(promptLink("hi", target: 2)?.absoluteString == "claude://claude.ai/new?q=hi")
    precondition(promptLink("hi", target: 3) == nil)
    precondition(samePrompt("hello\n", "hello") && samePrompt("one\ntwo\n", "- one\n- **two**"))
    precondition(!samePrompt("old draft hello", "hello") && !samePrompt("hell", "hello") && !samePrompt("", "hello"))
    precondition(samePrompt("", "") && !samePrompt("typed", ""))
    precondition(!samePrompt("pay $5", "pay $50") && !samePrompt("", "***"))
    precondition(textBefore("new", in: "old\ntext\nnew\n") == "old\ntext")
    precondition(textBefore("new", in: "new") == nil && textBefore("new", in: "new\nnew") == nil && textBefore("new", in: "renew") == nil)
    precondition(HyperKey.output(for: 4, held: [])?.keyCode == 123)
    precondition(HyperKey.output(for: 34, held: [.maskShift])?.flags.contains(.maskCommand) == true)
    precondition(HyperKey.output(for: 34, held: [.maskShift])?.flags.contains(.maskShift) == true)
    precondition(HyperKey.output(for: 34, held: [.maskControl]) == nil)
    precondition(HyperKey.output(for: 9, held: []) == nil)
    precondition(HyperKey.togglesCapsLock(53))
    let other = [[HyperKey.mappingSource: 123, HyperKey.mappingDestination: 456]]
    let mapped = HyperKey.mapping(adding: other)
    precondition(HyperKey.hasOwnEntry(mapped) && HyperKey.mapping(removing: mapped).count == 1)
    reply("ok")
    exit(0)
}
guard args.contains("--keyboard") else {exit(2)}
let hyper = HyperKeyFeature()
let devID = "com.apotenza.SimpleMacFixes.dev"
let check = args.contains("--check")
let probe = args.contains("--check-handoff")
enum KeyboardOwnership { case available, awaitingDev, conflict }
// Bundle caches Info.plist by URL, but Dev is replaced at the same path.
// Only cache a successful check for the lifetime of that running app.
var independentBuilds: [String: NSRunningApplication] = [:]
func handlesHyper(_ app: NSRunningApplication, id: String) -> Bool {
    if independentBuilds[id] == app { return false }
    guard let url = app.bundleURL?.appendingPathComponent("Contents/Info.plist"),
          let data = try? Data(contentsOf: url),
          let info = try? PropertyListSerialization.propertyList(from: data, format: nil) as? [String: Any],
          info["SMFManagesHyperKey"] as? Bool == false else { return true }
    independentBuilds[id] = app
    return false
}
func ownership() -> KeyboardOwnership {
    var result = KeyboardOwnership.available
    for app in NSWorkspace.shared.runningApplications {
        guard let id=app.bundleIdentifier, id=="com.apotenza.SimpleMacFixes" || id=="com.apotenza.SimpleMacFixes.dev" else {continue}
        // Older Simple Mac Fixes builds still own Caps Lock and need a handoff.
        guard handlesHyper(app, id: id) else { continue }
        let prefs=UserDefaults(suiteName:id)
        if id == devID && !check {
            // Wait for Dev to release its event taps and HID mapping before claiming either.
            if prefs?.integer(forKey: "runtime.inputRouterPID") == Int(getpid()) { continue }
            result = .awaitingDev
            continue
        }
        if prefs?.bool(forKey: "feature.hyperKey.enabled") == true { return .conflict }
    }
    return result
}
if !check {
    if !probe && !AXIsProcessTrustedWithOptions(["AXTrustedCheckOptionPrompt": true] as CFDictionary) {
        reply("Allow Catcher in Privacy & Security → Accessibility, then start Hyper again.")
        exit(1)
    }
    // Keep this descriptor open for the entire worker lifetime. Even SIGKILL
    // releases the lock, allowing Simple Mac Fixes Dev to resume automatically.
    let path = NSHomeDirectory() + "/Library/Caches/com.apotenza.InputRouter.keyboard"
    let fd = open(path, O_RDWR | O_CREAT | O_NOFOLLOW | O_CLOEXEC, 0o600)
    var claim = flock()
    claim.l_type = Int16(F_WRLCK)
    claim.l_whence = Int16(SEEK_SET)
    guard fd >= 0, fcntl(fd, F_SETLK, &claim) == 0 else {
        reply("Keyboard already in use or unavailable.")
        exit(1)
    }
    let deadline = ProcessInfo.processInfo.systemUptime + 2
    while ownership() != .available && ProcessInfo.processInfo.systemUptime < deadline {
        Thread.sleep(forTimeInterval: 0.05)
    }
}
if ownership() != .available || HyperKeyFeature.hasCapsMapping() {
    reply("Turn off other Caps Lock mappings before starting Hyper.")
    exit(1)
}
if check || probe { reply("No conflicting Caps Lock mapping detected."); exit(0) }
guard hyper.start() else {reply("Could not start the keyboard event tap.");exit(1)}
func finish() {
    hyper.stop()
    exit(0)
}
DispatchQueue.global().async {
    _ = readLine()
    DispatchQueue.main.async { finish() }
}
// Dev can be visible to NSWorkspace before its controller reads our lock.
// Only an already running helper may wait through that launch interval.
var awaitingDevSince: TimeInterval?
let watcher = Timer.scheduledTimer(withTimeInterval: 0.5, repeats: true) { _ in
    switch ownership() {
    case .available:
        awaitingDevSince = nil
    case .conflict:
        finish()
    case .awaitingDev:
        let now = ProcessInfo.processInfo.systemUptime
        if let since = awaitingDevSince {
            if now - since >= 2 { finish() }
        } else {
            awaitingDevSince = now
        }
    }
}
reply("ready")
RunLoop.main.run()
