import AppKit
import Carbon.HIToolbox
import ApplicationServices

private let bundles = ["com.t3tools.t3code", "com.openai.codex", "com.anthropic.claudefordesktop", "com.nousresearch.hermes-bundled"]

func installedDestinations() -> [String?] {
    bundles.map { id in
        guard let url = NSWorkspace.shared.urlForApplication(withBundleIdentifier: id),
              let executable = Bundle(url: url)?.executableURL,
              FileManager.default.isExecutableFile(atPath: executable.path) else { return nil }
        return url.path
    }
}

func composerLabel(_ label: String, target: Int) -> Bool {
    switch target {
    case 0: return label.lowercased().contains("new thread")
    case 1: return label == "Ask ChatGPT"
    case 2: return label.contains("Claude")
    default: return label == "Message Hermes"
    }
}

// Each app opens a new chat with the prompt already in its composer.
// Hermes has no such link, so it keeps using the current chat.
func promptLink(_ prompt: String, target: Int) -> URL? {
    guard target < 3 else { return nil }
    var allowed = CharacterSet.alphanumerics.intersection(CharacterSet(charactersIn: "\0"..."\u{7f}"))
    allowed.insert(charactersIn: "-._~")
    let base = ["t3code://new?prompt=", "codex://threads/new?mode=chat&prompt=", "claude://claude.ai/new?q="][target]
    return prompt.addingPercentEncoding(withAllowedCharacters: allowed).flatMap { URL(string: base + $0) }
}

// Composers render Markdown, so markers and spacing can differ from the prompt.
// Every letter, number and symbol outside that set must still match in order.
func samePrompt(_ value: String, _ prompt: String) -> Bool {
    func plain(_ text: String) -> String {
        String(String.UnicodeScalarView(text.unicodeScalars.filter {
            !CharacterSet.whitespacesAndNewlines.contains($0) && !"*_`#->+~|\\[]()•\u{200b}\u{feff}\u{fffc}".unicodeScalars.contains($0)
        }))
    }
    if value == prompt || value == prompt + "\n" { return true }
    let expected = plain(prompt)
    return !expected.isEmpty && plain(value) == expected
}

// Claude adds a link's prompt on a new line below text that was already there.
func textBefore(_ prompt: String, in value: String) -> String? {
    let value = value.hasSuffix("\n") ? String(value.dropLast()) : value
    guard value.hasSuffix("\n" + prompt) else { return nil }
    let before = String(value.dropLast(prompt.count + 1))
    return before.isEmpty || samePrompt(before, prompt) ? nil : before
}

// 0 sent, 1 not confirmed, 4 not sent because the app holds another unsent draft.
func captureDraft() -> Int32 {
    let files = CommandLine.arguments.dropFirst(2).dropLast().map { URL(fileURLWithPath: $0) }
    guard let target = Int(CommandLine.arguments.last ?? ""), bundles.indices.contains(target),
          let draft = String(data: FileHandle.standardInput.readDataToEndOfFile(), encoding: .utf8),
          !draft.isEmpty || !files.isEmpty, AXIsProcessTrusted(),
          files.allSatisfy({ FileManager.default.isReadableFile(atPath: $0.path) }),
          let url = NSWorkspace.shared.urlForApplication(withBundleIdentifier: bundles[target]) else { return 1 }
    // Long prompts don't fit in a link. Open with the start, then fill in the rest.
    let seed = draft.isEmpty ? files[0].lastPathComponent : String(draft.prefix(1500))
    let running = NSRunningApplication.runningApplications(withBundleIdentifier: bundles[target]).first != nil

    let options = NSWorkspace.OpenConfiguration()
    options.activates = true
    options.arguments = ["--force-renderer-accessibility"]
    var opened: NSRunningApplication?
    var failed = false
    let done: (NSRunningApplication?, Error?) -> Void = { app, error in
        DispatchQueue.main.async { opened = app; failed = error != nil }
    }
    if let link = promptLink(seed, target: target) {
        NSWorkspace.shared.open([link], withApplicationAt: url, configuration: options, completionHandler: done)
    } else {
        NSWorkspace.shared.openApplication(at: url, configuration: options, completionHandler: done)
    }
    let deadline = ProcessInfo.processInfo.systemUptime + (running ? 25 : 60)
    func expired() -> Bool { ProcessInfo.processInfo.systemUptime >= deadline }
    while opened == nil {
        if failed || expired() { return 1 }
        pause(0.02)
    }
    let pid = opened!.processIdentifier
    let ax = AXUIElementCreateApplication(pid)
    AXUIElementSetMessagingTimeout(ax, 1)

    var chat: HermesChat?
    func selected() -> Bool {
        guard target == 3 else { return true }
        guard let window = element(ax, kAXFocusedWindowAttribute) else { return false }
        return chat?.isSelected(in: window) == true
    }
    func value(_ field: AXUIElement) -> String? { attribute(field, kAXValueAttribute) as? String }
    func empty(_ text: String) -> Bool { text.trimmingCharacters(in: .whitespacesAndNewlines).isEmpty }
    // The page can be rebuilt while it loads, so look the composer up each time.
    func composer(_ accept: (String) -> Bool) -> AXUIElement? {
        for window in attribute(ax, kAXWindowsAttribute) as? [AXUIElement] ?? [] {
            if let field = search(window, { node, role in
                role == kAXTextAreaRole &&
                    composerLabel(attribute(node, kAXDescriptionAttribute) as? String ?? "", target: target) &&
                    accept(value(node) ?? "")
            }) { return field }
        }
        return nil
    }
    // Chromium builds its accessibility tree on request, and again after a reload.
    var requested = 0.0
    func requestTree() {
        let now = ProcessInfo.processInfo.systemUptime
        guard now - requested > 0.5 else { return }
        requested = now
        requestAccessibility(ax)
    }

    var field: AXUIElement?
    var blocked: TimeInterval?
    while field == nil {
        if expired() || opened!.isTerminated { return 1 }
        requestTree()
        if target == 3 {
            if chat == nil, let window = element(ax, kAXFocusedWindowAttribute) {
                chat = HermesChat.current(in: window, zone: ProcessInfo.processInfo.environment["CATCHER_HERMES_ZONE"])
            }
            if selected() { field = composer(empty) }
        } else {
            // A failed attempt can leave the same prompt behind. Claude appends to it.
            field = composer { samePrompt($0, seed) || samePrompt($0, seed + seed) }
            if field == nil, let other = composer({ textBefore(seed, in: $0) != nil }) {
                let now = ProcessInfo.processInfo.systemUptime
                if blocked == nil { blocked = now }
                if now - blocked! > 1, let before = value(other).flatMap({ textBefore(seed, in: $0) }) {
                    // Never send or discard someone's draft. Take the new prompt back out.
                    AXUIElementSetAttributeValue(other, kAXValueAttribute as CFString, before as CFString)
                    pause(0.1)
                    return 4
                }
            } else { blocked = nil }
        }
        if field == nil { pause(0.05) }
    }
    guard var field, let controls = AttachmentControls.read(field, target: target),
          controls.names.isEmpty else { return 1 }

    if !samePrompt(value(field) ?? "", draft) && !(draft.isEmpty && empty(value(field) ?? "")) {
        guard selected() else { return 1 }
        if target == 3 {
            // Hermes displays a written value but only registers a real paste.
            guard focus(field, pid: pid), selected(), paste(pid, { $0.setString(draft, forType: .string) }) else { return 1 }
        } else {
            AXUIElementSetAttributeValue(field, kAXValueAttribute as CFString, draft as CFString)
        }
        var filled: AXUIElement?
        for _ in 0..<60 where filled == nil {
            pause(0.05)
            filled = composer { draft.isEmpty ? empty($0) : samePrompt($0, draft) }
        }
        guard let filled, selected() else { return 1 }
        field = filled
    }

    var expected: [String] = []
    if !files.isEmpty {
        guard let names = pasteFiles(files, into: field, pid: pid) else { return 1 }
        expected = names
    }
    let buttons = AttachmentControls.buttons(expected, target: target)
    // Uploads keep Send disabled. Require a settled composer before each press.
    let limit = ProcessInfo.processInfo.systemUptime + (files.isEmpty ? (target == 1 ? 25 : 8) : 45)
    // ChatGPT can drop a press while it reconnects, leaving the whole prompt in place.
    let retries = target == 1 ? 10 : files.isEmpty ? 0 : 1
    var stable: TimeInterval?
    var presses = 0
    while ProcessInfo.processInfo.systemUptime < limit {
        guard selected() else { return 1 }
        let now = ProcessInfo.processInfo.systemUptime
        guard let text = value(field) else {
            // The node was replaced. Pick up the composer holding the same prompt.
            if let next = composer({ samePrompt($0, draft) }) { field = next }
            stable = nil
            pause(0.05)
            continue
        }
        guard let controls = AttachmentControls.read(field, target: target, files: buttons), !controls.busy,
              let button = controls.send,
              files.isEmpty ? controls.names.isEmpty && samePrompt(text, draft)
                : AttachmentControls.matches(controls.names, expected: expected, draft: draft, value: text, target: target)
        else { stable = nil; pause(0.05); continue }
        if stable == nil { stable = now }
        if now - stable! < (files.isEmpty ? 0.05 : 0.25) { pause(0.03); continue }
        guard AXUIElementPerformAction(button, kAXPressAction as CFString) == .success else { return 1 }
        presses += 1
        // Sent means the prompt and every attachment have left the composer.
        func cleared() -> Bool {
            if composer({ !empty($0) && samePrompt($0, draft) }) != nil { return false }
            if files.isEmpty { return true }
            return composer({ _ in true }).map {
                AttachmentControls.read($0, target: target, files: buttons)?.names.isEmpty == true
            } ?? true
        }
        let pressed = ProcessInfo.processInfo.systemUptime
        while ProcessInfo.processInfo.systemUptime - pressed < (target == 1 ? 2 : files.isEmpty ? 8 : 4) {
            pause(0.05)
            if cleared() {
                // A page reload can hide the composer for a moment.
                pause(0.1)
                if cleared() { return 0 }
            }
        }
        // An app can also ignore Send while a file finishes uploading. If nothing
        // left the composer, check it from the start before pressing again.
        if presses > retries { return 1 }
        stable = nil
    }
    return 1
}

private func focus(_ field: AXUIElement, pid: pid_t) -> Bool {
    func ready() -> Bool {
        NSWorkspace.shared.frontmostApplication?.processIdentifier == pid &&
            attribute(field, kAXFocusedAttribute) as? Bool == true
    }
    for attempt in 0..<60 {
        if ready() { return true }
        if attempt % 10 == 0 {
            NSRunningApplication(processIdentifier: pid)?.activate(options: [])
            AXUIElementSetAttributeValue(field, kAXFocusedAttribute as CFString, kCFBooleanTrue)
        }
        pause(0.05)
    }
    return ready()
}

private func paste(_ pid: pid_t, _ write: (NSPasteboard) -> Bool) -> Bool {
    let board = NSPasteboard.general
    board.clearContents()
    return write(board) && chord(kVK_ANSI_V, pid)
}

// Files can only arrive through the clipboard, which needs the composer focused.
private func pasteFiles(_ files: [URL], into field: AXUIElement, pid: pid_t) -> [String]? {
    guard focus(field, pid: pid) else { return nil }
    if files.count == 1, files[0].pathExtension.lowercased() == "png",
       let data = try? Data(contentsOf: files[0], options: .mappedIfSafe) {
        return paste(pid) { $0.setData(data, forType: .png) } ? ["image.png"] : nil
    }
    return paste(pid) { $0.writeObjects(files.map { $0 as NSURL }) } ? files.map(\.lastPathComponent) : nil
}
