// Interactive test. Run with swift tests/macos-insertion.swift /path/to/catcher-keys
// Requires Accessibility. Takes focus and replaces the clipboard with a test string.
import AppKit

let app = NSApplication.shared
app.setActivationPolicy(.accessory)
let window = NSWindow(contentRect: NSRect(x: 0, y: 0, width: 440, height: 140),
                      styleMask: [.titled], backing: .buffered, defer: false)
window.title = "Catcher insertion test"
let first = NSTextField(frame: NSRect(x: 10, y: 90, width: 420, height: 30))
let second = NSTextField(frame: NSRect(x: 10, y: 50, width: 420, height: 30))
let secure = NSSecureTextField(frame: NSRect(x: 10, y: 10, width: 420, height: 30))
for field in [first, second, secure] { window.contentView!.addSubview(field) }
app.finishLaunching()
window.center()
window.makeKeyAndOrderFront(nil)
app.activate(ignoringOtherApps: true)

func pump(_ seconds: Double) {
    let until = Date().addingTimeInterval(seconds)
    while Date() < until, let event = app.nextEvent(matching: .any, until: until, inMode: .default, dequeue: true) {
        app.sendEvent(event)
    }
}

let marker = "Catcher test"
let board = NSPasteboard.general
board.clearContents()
board.setString(marker, forType: .string)
func check(_ name: String, field: NSTextField, move: Bool = false, replace: Bool = false) throws {
    let initial = "🌱 left OLD right"
    field.stringValue = initial
    window.makeFirstResponder(field)
    let range = (initial as NSString).range(of: "OLD")
    field.currentEditor()!.selectedRange = NSRange(location: range.location, length: replace ? 3 : 0)
    pump(0.2)
    guard app.isActive else { print("Test window lost focus"); exit(1) }
    // Keep the helper's parent distinct from the target, as in external dictation.
    let helper = Process()
    helper.executableURL = URL(fileURLWithPath: "/bin/sh")
    helper.arguments = ["-c", "\"$1\" --insert; exit $?", "test", CommandLine.arguments[1]]
    let pipe = Pipe()
    helper.standardInput = pipe
    try helper.run()
    pump(0.6)
    if move { window.makeFirstResponder(second); pump(0.15) }
    pipe.fileHandleForWriting.write(Data(marker.utf8))
    pipe.fileHandleForWriting.closeFile()
    let limit = Date().addingTimeInterval(4)
    while helper.isRunning && Date() < limit { pump(0.02) }
    pump(0.15)
    // The transcript follows the cursor. Secure fields never receive it.
    let skip = field === secure
    let expected = skip || move ? initial : "🌱 left " + marker + (replace ? "" : "OLD") + " right"
    precondition(!helper.isRunning && helper.terminationStatus == (skip ? 1 : 0), name)
    precondition(field.stringValue == expected && second.stringValue == (move ? marker : ""), name)
    second.stringValue = ""
    precondition(board.string(forType: .string) == marker)
    print("Passed", name)
}
try check("caret", field: first)
try check("selection", field: first, replace: true)
try check("focus change", field: first, move: true)
try check("password", field: secure)

// Exercise the same line protocol the dictation worker uses. The helper
// should report just the dictated phrase and stop on unrelated edits.
func checkObservation() throws {
    first.stringValue = "left  right"
    window.makeFirstResponder(first)
    first.currentEditor()!.selectedRange = NSRange(location: 5, length: 0)
    pump(0.2)
    let helper = Process()
    helper.executableURL = URL(fileURLWithPath: "/bin/sh")
    helper.arguments = ["-c", "\"$1\" --insert --observe; exit $?", "test", CommandLine.arguments[1]]
    let input = Pipe(), output = Pipe()
    helper.standardInput = input
    helper.standardOutput = output
    try helper.run()
    pump(0.45)
    input.fileHandleForWriting.write(try JSONEncoder().encode(marker))
    input.fileHandleForWriting.write(Data("\n".utf8))
    pump(0.6)
    precondition(first.stringValue == "left Catcher test right")
    let editor = first.currentEditor()!
    editor.replaceCharacters(in: NSRange(location: 5, length: marker.utf16.count), with: "Catcher Test")
    editor.selectedRange = NSRange(location: 5 + marker.utf16.count, length: 0)
    input.fileHandleForWriting.write(Data("sample\n".utf8))
    pump(0.4)
    editor.replaceCharacters(in: NSRange(location: 0, length: 4), with: "other")
    input.fileHandleForWriting.write(Data("sample\n".utf8))
    pump(0.4)
    input.fileHandleForWriting.closeFile()
    pump(0.2)
    precondition(!helper.isRunning)
    let lines = String(decoding: output.fileHandleForReading.readDataToEndOfFile(), as: UTF8.self)
    precondition(lines == "verified\n\"Catcher Test\"\n")
    print("Passed scoped edit observation")
}
try checkObservation()
