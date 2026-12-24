import AppKit
import Carbon.HIToolbox
import ApplicationServices

func attribute(_ element: AXUIElement, _ name: String) -> CFTypeRef? {
    var value: CFTypeRef?
    guard AXUIElementCopyAttributeValue(element, name as CFString, &value) == .success else {return nil}
    return value
}

private func editable(_ pid: pid_t) -> AXUIElement? {
    guard AXIsProcessTrusted(), pid != getppid(),
          NSWorkspace.shared.frontmostApplication?.processIdentifier == pid,
          let field = attribute(AXUIElementCreateApplication(pid), kAXFocusedUIElementAttribute),
          CFGetTypeID(field) == AXUIElementGetTypeID() else {return nil}
    let element = field as! AXUIElement
    guard let role = attribute(element, kAXRoleAttribute) as? String,
          [kAXTextAreaRole,kAXTextFieldRole,kAXComboBoxRole].contains(role),
          (attribute(element,kAXSubroleAttribute) as? String) != kAXSecureTextFieldSubrole else {return nil}
    return element
}

// Tell the parent when its own editor had focus. Never direct a paste at
// a different app or field if the user switched during transcription.
func insertDictation() -> Int32 {
    guard let pid = NSWorkspace.shared.frontmostApplication?.processIdentifier else { return 1 }
    let app = AXUIElementCreateApplication(pid)
    if pid != getppid() && editable(pid) == nil {
        AXUIElementSetAttributeValue(app, "AXManualAccessibility" as CFString, kCFBooleanTrue)
        RunLoop.current.run(until: Date().addingTimeInterval(0.08))
    }
    let original = editable(pid)
    let observe = CommandLine.arguments.contains("--observe")
    let data: Data
    if observe {
        guard let line = readLine(), let value = try? JSONDecoder().decode(String.self, from: Data(line.utf8)) else { return 1 }
        data = Data(value.utf8)
    } else {
        data = FileHandle.standardInput.readDataToEndOfFile()
    }
    // Refresh Workspace after the synchronous wait for the Rust speech worker.
    RunLoop.current.run(until: Date().addingTimeInterval(0.02))
    guard let text = String(data: data, encoding: .utf8), !text.isEmpty,
          NSWorkspace.shared.frontmostApplication?.processIdentifier == pid else { return 1 }
    if pid == getppid() { return 2 }
    guard let original, let current = editable(pid), CFEqual(original, current),
          NSPasteboard.general.string(forType: .string) == text,
          attribute(current, "AXProtectedContent") as? Bool != true else { return 1 }

    func stillFocused() -> Bool {
        guard let field = editable(pid) else { return false }
        return CFEqual(original, field)
    }

    let initial = attribute(current, kAXValueAttribute) as? String
    let selected = selection(current)
    func inserted() -> Int32 {
        guard observe, let before = initial, let range = selected,
              before.utf16.count <= 4096, text.utf16.count <= 1024,
              range.location >= 0, range.location <= before.utf16.count,
              range.length >= 0, range.length <= before.utf16.count - range.location,
              stillFocused() else { return 0 }
        let prefix = (before as NSString).substring(to: range.location)
        let suffix = (before as NSString).substring(from: NSMaxRange(range))
        guard let verified = attribute(current, kAXValueAttribute) as? String,
              verified == prefix + text + suffix else { return 0 }
        reply("verified")
        AXUIElementSetMessagingTimeout(current, 0.2)
        let deadline = Date().addingTimeInterval(14)
        while readLine() == "sample" && Date() < deadline {
            RunLoop.current.run(until: Date().addingTimeInterval(0.005))
            guard stillFocused(), attribute(current,"AXProtectedContent") as? Bool != true,
                  let value = attribute(current, kAXValueAttribute) as? String,
                  value.hasPrefix(prefix), value.hasSuffix(suffix),
                  value.utf16.count >= prefix.utf16.count + suffix.utf16.count,
                  abs(value.utf16.count - verified.utf16.count) <= 40,
                  let caret = selection(current), caret.location >= range.location,
                  NSMaxRange(caret) <= value.utf16.count - suffix.utf16.count else { break }
            let span = String(value.dropFirst(prefix.count).dropLast(suffix.count))
            guard !span.isEmpty, let encoded = try? JSONEncoder().encode(span) else { break }
            reply(String(decoding: encoded, as: UTF8.self))
        }
        return 0
    }

    // AppKit supports replacing the selection directly, including in apps
    // without a Paste menu. Some web editors acknowledge the write but ignore it.
    if let before = initial,
       let range = selected, range.location >= 0, range.length >= 0,
       range.location <= before.utf16.count, range.length <= before.utf16.count - range.location,
       stillFocused() {
        let expected = (before as NSString).replacingCharacters(
            in: range, with: text)
        let status = AXUIElementSetAttributeValue(current, kAXSelectedTextAttribute as CFString, text as CFString)
        if status == .success {
            for _ in 0..<6 {
                RunLoop.current.run(until: Date().addingTimeInterval(0.02))
                guard stillFocused(), let after = attribute(current, kAXValueAttribute) as? String else { return 1 }
                if after == expected { return inserted() }
                // A formatter or user edit may have changed the field. Never paste twice.
                if after != before { return 1 }
            }
        }
        guard attribute(current, kAXValueAttribute) as? String == before,
              selection(current) == range else { return 1 }
    }
    guard stillFocused(), NSPasteboard.general.string(forType: .string) == text,
          chord(kVK_ANSI_V, pid) else { return 1 }
    // Let the destination consume the events before the helper exits.
    RunLoop.current.run(until: Date().addingTimeInterval(0.08))
    return inserted()
}

private func selection(_ field: AXUIElement) -> NSRange? {
    guard let raw = attribute(field, kAXSelectedTextRangeAttribute),
          CFGetTypeID(raw) == AXValueGetTypeID() else { return nil }
    var range = CFRange()
    guard AXValueGetValue(raw as! AXValue, .cfRange, &range) else { return nil }
    return NSRange(location: range.location, length: range.length)
}

// Only submit after the focused composer confirms the exact draft.
private func chord(_ key: Int, _ pid: pid_t, option: Bool = false, command: Bool = true) -> Bool {
    guard NSWorkspace.shared.frontmostApplication?.processIdentifier == pid,
          let source = CGEventSource(stateID: .privateState),
          let down = CGEvent(keyboardEventSource: source, virtualKey: CGKeyCode(key), keyDown: true),
          let up = CGEvent(keyboardEventSource: source, virtualKey: CGKeyCode(key), keyDown: false)
    else { return false }
    for event in [down, up] {
        event.flags = command ? (option ? [.maskCommand, .maskAlternate] : .maskCommand) : []
        event.setIntegerValueField(.eventSourceUserData, value: HyperKeyFeature.ownEvent)
        event.postToPid(pid)
    }
    return true
}

// ChatGPT sometimes focuses the main landmark instead of its composer after Cmd-N.
private func chatComposer(_ node: AXUIElement, depth: Int = 0) -> AXUIElement? {
    guard depth < 45 else { return nil }
    if attribute(node, kAXRoleAttribute) as? String == kAXTextAreaRole,
       attribute(node, kAXDescriptionAttribute) as? String == "Ask ChatGPT" { return node }
    for child in (attribute(node, kAXChildrenAttribute) as? [AXUIElement] ?? []).reversed() {
        if let field = chatComposer(child, depth: depth + 1) { return field }
    }
    return nil
}

// Search only the control group around the verified ChatGPT composer.
private func sendButton(_ node: AXUIElement, depth: Int = 0) -> AXUIElement? {
    guard depth <= 9 else { return nil }
    if attribute(node, kAXRoleAttribute) as? String == kAXButtonRole,
       attribute(node, kAXDescriptionAttribute) as? String == "Send",
       attribute(node, kAXEnabledAttribute) as? Bool == true { return node }
    for child in (attribute(node, kAXChildrenAttribute) as? [AXUIElement] ?? []).reversed() {
        if let button = sendButton(child, depth: depth + 1) { return button }
    }
    return nil
}

private func nearbySend(_ field: AXUIElement) -> AXUIElement? {
    var parent = field
    for _ in 0..<12 {
        guard let next = attribute(parent, kAXParentAttribute) else { return nil }
        parent = next as! AXUIElement
        if let button = sendButton(parent) { return button }
    }
    return nil
}

func captureDraft() -> Int32 {
    let files = CommandLine.arguments.dropFirst(2).dropLast().map { URL(fileURLWithPath: $0) }
    let bundles = ["com.t3tools.t3code", "com.openai.codex", "com.anthropic.claudefordesktop", "com.nousresearch.hermes-bundled"]
    guard let target = Int(CommandLine.arguments.last ?? ""), bundles.indices.contains(target),
          let draft = String(data: FileHandle.standardInput.readDataToEndOfFile(), encoding: .utf8),
          !draft.isEmpty || !files.isEmpty, AXIsProcessTrusted() else { return 1 }
    let expected = draft.isEmpty ? files[0].lastPathComponent : draft
    let board = NSPasteboard.general
    let initialChange = board.changeCount
    func unchanged() -> Bool {
        board.changeCount == initialChange && board.string(forType: .string) == expected
    }
    guard unchanged() else { return 1 }
    // A successful paste only starts the upload. Confirm the complete set before sending.
    func pasteFiles(_ pid: pid_t, _ field: AXUIElement) -> Int32 {
        guard files.allSatisfy({ FileManager.default.isReadableFile(atPath: $0.path) }),
              NSWorkspace.shared.frontmostApplication?.processIdentifier == pid,
              let active = editable(pid), CFEqual(field, active), unchanged() else { return 1 }
        guard let prior = AttachmentControls.read(field, target: target), prior.names.isEmpty else { return 1 }
        var names = files.map(\.lastPathComponent)
        board.clearContents()
        if files.count == 1, files[0].pathExtension.lowercased() == "png",
           let data = try? Data(contentsOf: files[0], options: .mappedIfSafe) {
            names = ["image.png"]
            guard board.setData(data, forType: .png) else { return 1 }
        } else {
            guard board.writeObjects(files.map { $0 as NSURL }) else { return 1 }
        }
        let change = board.changeCount
        func focused() -> Bool {
            guard destinationSelected(), board.changeCount == change, let current = editable(pid) else { return false }
            return CFEqual(field, current)
        }
        guard focused(), chord(kVK_ANSI_V, pid) else { return 1 }
        let deadline = ProcessInfo.processInfo.systemUptime + 30
        var stableSince: TimeInterval?
        while ProcessInfo.processInfo.systemUptime < deadline {
            wait(0.08)
            guard focused() else { return 1 }
            guard let state = AttachmentControls.read(field, target: target),
                  !state.busy, let button = state.send,
                  let value = attribute(field, kAXValueAttribute) as? String,
                  AttachmentControls.matches(state.names, expected: names, draft: draft,
                                              value: value, target: target) else {
                stableSince = nil
                continue
            }
            let now = ProcessInfo.processInfo.systemUptime
            guard let start = stableSince else { stableSince = now; continue }
            if now - start < 0.25 { continue }
            guard focused(), attribute(field, kAXValueAttribute) as? String == value,
                  attribute(button, kAXEnabledAttribute) as? Bool == true,
                  AXUIElementPerformAction(button, kAXPressAction as CFString) == .success else { return 1 }
            // Never press twice, even if the destination is slow to acknowledge.
            for _ in 0..<60 {
                wait(0.05)
                guard let active = editable(pid),
                      let after = attribute(active, kAXValueAttribute) as? String,
                      after.trimmingCharacters(in: .whitespacesAndNewlines).isEmpty,
                      let controls = AttachmentControls.read(active, target: target),
                      controls.names.isEmpty else { continue }
                return 0
            }
            return 1
        }
        return 1
    }
    let bundle = bundles[target]
    let running = NSRunningApplication.runningApplications(withBundleIdentifier: bundle).first
    let cold = running == nil
    // Activate an existing window directly. Launch Services also reopens closed windows.
    func openApp() -> Bool {
        let opener = Process()
        opener.executableURL = URL(fileURLWithPath: "/usr/bin/open")
        opener.arguments = ["-b", bundle] + (cold ? ["--args", "--force-renderer-accessibility"] : [])
        do { try opener.run(); opener.waitUntilExit() } catch { return false }
        return opener.terminationStatus == 0
    }
    func activateWindow() -> Bool {
        guard target != 0, let running, !running.isHidden else { return false }
        let ax = AXUIElementCreateApplication(running.processIdentifier)
        guard let windows = attribute(ax, kAXWindowsAttribute) as? [AXUIElement],
              windows.contains(where: { attribute($0, kAXMinimizedAttribute) as? Bool == false })
        else { return false }
        return running.activate(options: [])
    }
    guard activateWindow() || openApp() else { return 1 }
    // Workspace notifications are delivered on the main run loop. Sleeping
    // here leaves frontmostApplication stale during cold starts and app switches.
    func wait(_ seconds: Double) { RunLoop.current.run(until: Date().addingTimeInterval(seconds)) }
    for attempt in 0..<480 {
        if NSWorkspace.shared.frontmostApplication?.bundleIdentifier == bundle { break }
        wait(attempt < 30 ? 0.01 : 0.05)
    }
    guard let app = NSWorkspace.shared.frontmostApplication, app.bundleIdentifier == bundle else { return 1 }
    let pid = app.processIdentifier
    let ax = AXUIElementCreateApplication(pid)
    var hermesChat: HermesChat?
    func destinationSelected() -> Bool {
        guard target == 3 else { return true }
        guard let window = attribute(ax, kAXFocusedWindowAttribute) else { return false }
        return hermesChat?.isSelected(in: window as! AXUIElement) == true
    }
    AXUIElementSetAttributeValue(ax, "AXManualAccessibility" as CFString, kCFBooleanTrue)
    for _ in 0..<300 {
        guard NSWorkspace.shared.frontmostApplication?.processIdentifier == pid else { return 1 }
        if attribute(ax, kAXFocusedWindowAttribute) != nil { break }
        wait(0.05)
    }
    guard attribute(ax, kAXFocusedWindowAttribute) != nil else { return 1 }
    // A running ChatGPT process can still be restoring its renderer. The window
    // exists before the accessibility tree does, so wait for the web content.
    if cold || target == 1 {
        for attempt in 0..<300 {
            guard NSWorkspace.shared.frontmostApplication?.processIdentifier == pid,
                  unchanged() else {return 1}
            if attempt % 10 == 0 {
                AXUIElementSetAttributeValue(ax, "AXManualAccessibility" as CFString, kCFBooleanTrue)
            }
            if target == 1 {
                _ = attribute(ax, "AXEnhancedUserInterface")
                if let focus = attribute(ax, kAXFocusedUIElementAttribute),
                   let role = attribute(focus as! AXUIElement, kAXRoleAttribute) as? String,
                   [kAXTextAreaRole, kAXTextFieldRole, "AXWebArea"].contains(role) { break }
            } else if target == 3 || editable(pid) != nil { break }
            if target == 1, attempt % 5 == 0, let window = attribute(ax, kAXFocusedWindowAttribute),
               chatComposer(window as! AXUIElement) != nil { break }
            wait(0.05)
        }
    }
    if cold || target == 0 { wait(0.2) }
    if target == 3 {
        let zone = ProcessInfo.processInfo.environment["CATCHER_HERMES_ZONE"]
        for _ in 0..<60 {
            guard NSWorkspace.shared.frontmostApplication?.processIdentifier == pid, unchanged() else { return 1 }
            if let window = attribute(ax, kAXFocusedWindowAttribute),
               let chat = HermesChat.current(in: window as! AXUIElement, zone: zone) {
                hermesChat = chat
                break
            }
            wait(0.1)
        }
        guard hermesChat != nil else { return 1 }
    } else if !chord(kVK_ANSI_N, pid, option: target == 0) { return 1 }
    // Let the New Chat event dispatch before probing. Both apps may reuse
    // the same accessibility node when already showing a blank chat.
    wait(target == 0 ? 0.3 : 0.12)
    for attempt in 0..<160 {
        guard NSWorkspace.shared.frontmostApplication?.processIdentifier == pid else { return 1 }
        defer { wait(attempt < 10 ? 0.015 : 0.05) }
        guard destinationSelected(), unchanged() else { return 1 }
        let focusedField = editable(pid)
        if target == 3, attempt % 10 == 0,
           focusedField.flatMap({ attribute($0, kAXDescriptionAttribute) as? String }) != "Message Hermes",
           let window = attribute(ax, kAXFocusedWindowAttribute) {
            focusHermesComposer(window as! AXUIElement)
            continue
        }
        if target == 1, attempt % 6 == 0,
           focusedField == nil,
           let window = attribute(ax, kAXFocusedWindowAttribute),
           let composer = chatComposer(window as! AXUIElement),
           NSWorkspace.shared.frontmostApplication?.processIdentifier == pid {
            AXUIElementSetAttributeValue(composer, kAXFocusedAttribute as CFString, kCFBooleanTrue)
        }
        guard let field = focusedField,
              let value = attribute(field, kAXValueAttribute) as? String,
              value.trimmingCharacters(in: .whitespacesAndNewlines).isEmpty else { continue }
        let label = attribute(field, kAXDescriptionAttribute) as? String ?? ""
        if target == 0 && !label.lowercased().contains("new thread") { continue }
        if target == 1 && label != "Ask ChatGPT" { continue }
        if target == 2 && !label.contains("Claude") { continue }
        if target == 3 && label != "Message Hermes" { continue }
        if attribute(field, kAXRoleAttribute) as? String != kAXTextAreaRole { continue }
        if target == 3 {
            guard let controls = AttachmentControls.read(field, target: target), controls.names.isEmpty,
                  !controls.busy, destinationSelected() else { return 1 }
        }
        if draft.isEmpty { return pasteFiles(pid, field) }
        guard unchanged(), destinationSelected(),
              let current = editable(pid), CFEqual(field, current),
              chord(kVK_ANSI_V, pid) else { return 1 }
        for attempt in 0..<36 {
            wait(attempt < 6 ? 0.015 : 0.05)
            guard NSWorkspace.shared.frontmostApplication?.processIdentifier == pid else { return 1 }
            // Allow a transient gap in accessibility focus, never a different field.
            guard let focused = editable(pid) else { continue }
            guard CFEqual(focused, current) else { return 1 }
            guard let result = attribute(current, kAXValueAttribute) as? String,
                  result == draft || result == draft + "\n" else { continue }
            guard unchanged(), destinationSelected() else { return 1 }
            if !files.isEmpty { return pasteFiles(pid, current) }
            if target == 1 || target == 3 {
                let controls = target == 3 ? AttachmentControls.read(current, target: target) : nil
                if let controls, controls.busy || !controls.names.isEmpty { return 1 }
                guard let button = target == 3 ? controls?.send : nearbySend(current) else { continue }
                guard destinationSelected(), let active = editable(pid), CFEqual(current, active),
                      attribute(active, kAXValueAttribute) as? String == result,
                      AXUIElementPerformAction(button, kAXPressAction as CFString) == .success else { return 1 }
            } else if !chord(kVK_Return, pid, command: false) { return 1 }
            // Never retry submission, even if acknowledgement is slow.
            for _ in 0..<40 {
                wait(0.05)
                if let value = attribute(current, kAXValueAttribute) as? String,
                   value.trimmingCharacters(in: .whitespacesAndNewlines).isEmpty { return 0 }
                if let next = editable(pid), !CFEqual(next, current),
                   let value = attribute(next, kAXValueAttribute) as? String,
                   value.trimmingCharacters(in: .whitespacesAndNewlines).isEmpty { return 0 }
            }
            return 1
        }
        return 1
    }
    return 1
}
