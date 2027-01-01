import AppKit
import Carbon.HIToolbox
import ApplicationServices

func attribute(_ element: AXUIElement, _ name: String) -> CFTypeRef? {
    var value: CFTypeRef?
    guard AXUIElementCopyAttributeValue(element, name as CFString, &value) == .success else {return nil}
    return value
}

func element(_ node: AXUIElement, _ name: String) -> AXUIElement? {
    guard let value = attribute(node, name), CFGetTypeID(value) == AXUIElementGetTypeID() else { return nil }
    return (value as! AXUIElement)
}

func pause(_ seconds: Double) { RunLoop.current.run(until: Date().addingTimeInterval(seconds)) }

// Electron builds its accessibility tree when this attribute is set. ChatGPT
// rejects that and waits for a client to read the application's role.
func requestAccessibility(_ app: AXUIElement) {
    AXUIElementSetAttributeValue(app, "AXManualAccessibility" as CFString, kCFBooleanTrue)
    _ = attribute(app, kAXRoleAttribute)
}

// Depth-first from the end, where composers live. Bounded because a transcript can hold thousands of nodes.
func search(_ root: AXUIElement, limit: Int = 4000, _ match: (AXUIElement, String) -> Bool) -> AXUIElement? {
    var todo = [(root, 0)]
    var remaining = limit
    while let (node, depth) = todo.popLast(), remaining > 0 {
        remaining -= 1
        if match(node, attribute(node, kAXRoleAttribute) as? String ?? "") { return node }
        if depth < 60 {
            todo += (attribute(node, kAXChildrenAttribute) as? [AXUIElement] ?? []).map { ($0, depth + 1) }
        }
    }
    return nil
}

let editableRoles = [kAXTextAreaRole, kAXTextFieldRole, kAXComboBoxRole]

// Chromium can leave the app's focused element empty while the page itself
// marks a field as focused. Ask the page before concluding there is no field.
func focusedElement(_ pid: pid_t) -> AXUIElement? {
    let app = AXUIElementCreateApplication(pid)
    AXUIElementSetMessagingTimeout(app, 0.5)
    if let field = element(app, kAXFocusedUIElementAttribute) { return field }
    guard let window = element(app, kAXFocusedWindowAttribute) else { return nil }
    return search(window, limit: 1500) { node, role in
        editableRoles.contains(role) && attribute(node, kAXFocusedAttribute) as? Bool == true
    }
}

private func editable(_ pid: pid_t) -> AXUIElement? {
    guard let field = focusedElement(pid),
          let role = attribute(field, kAXRoleAttribute) as? String, editableRoles.contains(role),
          !protected(field) else { return nil }
    return field
}

private func protected(_ field: AXUIElement) -> Bool {
    attribute(field, kAXSubroleAttribute) as? String == kAXSecureTextFieldSubrole ||
        attribute(field, "AXProtectedContent") as? Bool == true
}

// Apps without accessibility still report secure entry while a password field has focus.
private func secureEntry(_ pid: pid_t) -> Bool {
    guard IsSecureEventInputEnabled(),
          let session = CGSessionCopyCurrentDictionary() as? [String: Any] else { return false }
    return (session["kCGSSessionSecureInputPID"] as? NSNumber)?.int32Value == pid
}

// Command-V only reaches native fields through a menu item.
private func hasPasteMenu(_ pid: pid_t) -> Bool {
    guard let bar = element(AXUIElementCreateApplication(pid), kAXMenuBarAttribute) else { return false }
    return search(bar, limit: 600) { node, role in
        role == kAXMenuItemRole && attribute(node, kAXMenuItemCmdCharAttribute) as? String == "V" &&
            (attribute(node, kAXMenuItemCmdModifiersAttribute) as? Int ?? 0) == 0
    } != nil
}

// Insert at the cursor in use when the transcript is ready.
// 0 inserted and confirmed, 1 not inserted, 2 Catcher's own editor, 3 pasted without confirmation.
func insertDictation() -> Int32 {
    // Accessibility starts asynchronously in Electron apps. Request it while the user speaks.
    var pasteMenuPID: pid_t?
    if let app = NSWorkspace.shared.frontmostApplication, app.processIdentifier != getppid() {
        requestAccessibility(AXUIElementCreateApplication(app.processIdentifier))
        // Only preflight the menu. Resolve the actual field and caret at delivery.
        if hasPasteMenu(app.processIdentifier) { pasteMenuPID = app.processIdentifier }
    }
    let observe = CommandLine.arguments.contains("--observe")
    let data: Data
    if observe {
        guard let line = readLine(), let value = try? JSONDecoder().decode(String.self, from: Data(line.utf8)) else { return 1 }
        data = Data(value.utf8)
    } else {
        data = FileHandle.standardInput.readDataToEndOfFile()
    }
    // Refresh Workspace after the synchronous wait for the Rust speech worker.
    pause(0.005)
    guard let text = String(data: data, encoding: .utf8), !text.isEmpty, AXIsProcessTrusted(),
          let pid = NSWorkspace.shared.frontmostApplication?.processIdentifier else { return 1 }
    if pid == getppid() { return 2 }
    let focus = focusedElement(pid)
    guard !secureEntry(pid), focus.map(protected) != true,
          NSPasteboard.general.string(forType: .string) == text else { return 1 }
    let field = focus.flatMap { node -> AXUIElement? in
        guard let role = attribute(node, kAXRoleAttribute) as? String, editableRoles.contains(role) else { return nil }
        return node
    }
    let initial = field.flatMap { attribute($0, kAXValueAttribute) as? String }
    let selected = field.flatMap(selection)

    func stillFocused(_ field: AXUIElement) -> Bool {
        guard NSWorkspace.shared.frontmostApplication?.processIdentifier == pid,
              let now = editable(pid) else { return false }
        return CFEqual(field, now)
    }

    func inserted(_ current: AXUIElement) -> Int32 {
        guard observe, let before = initial, let range = selected,
              before.utf16.count <= 4096, text.utf16.count <= 1024,
              range.location >= 0, range.location <= before.utf16.count,
              range.length >= 0, range.length <= before.utf16.count - range.location,
              stillFocused(current) else { return 0 }
        let prefix = (before as NSString).substring(to: range.location)
        let suffix = (before as NSString).substring(from: NSMaxRange(range))
        guard let verified = attribute(current, kAXValueAttribute) as? String,
              verified == prefix + text + suffix else { return 0 }
        reply("verified")
        AXUIElementSetMessagingTimeout(current, 0.2)
        let deadline = Date().addingTimeInterval(14)
        while readLine() == "sample" && Date() < deadline {
            pause(0.005)
            guard stillFocused(current), !protected(current),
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

    // Replace the selection directly only where a paste shortcut can't work.
    if let field, let before = initial, let range = selected, pasteMenuPID != pid, !hasPasteMenu(pid),
       range.location >= 0, range.length >= 0, range.location <= before.utf16.count,
       range.length <= before.utf16.count - range.location, stillFocused(field) {
        let expected = (before as NSString).replacingCharacters(in: range, with: text)
        if AXUIElementSetAttributeValue(field, kAXSelectedTextAttribute as CFString, text as CFString) == .success {
            for _ in 0..<6 {
                pause(0.02)
                guard let after = attribute(field, kAXValueAttribute) as? String else { return 1 }
                if after == expected { return inserted(field) }
                // A formatter or user edit may have changed the field. Never insert twice.
                if after != before { return 3 }
            }
        }
    }
    guard NSWorkspace.shared.frontmostApplication?.processIdentifier == pid,
          NSPasteboard.general.string(forType: .string) == text,
          chord(kVK_ANSI_V, pid) else { return 1 }
    guard let field, let before = initial else { pause(0.08); return 3 }
    // Let the destination consume the events before the helper exits.
    for attempt in 0..<21 {
        pause(attempt == 0 ? 0.005 : 0.03)
        if let after = attribute(field, kAXValueAttribute) as? String, after != before { return inserted(field) }
    }
    return 3
}

private func selection(_ field: AXUIElement) -> NSRange? {
    guard let raw = attribute(field, kAXSelectedTextRangeAttribute),
          CFGetTypeID(raw) == AXValueGetTypeID() else { return nil }
    var range = CFRange()
    guard AXValueGetValue(raw as! AXValue, .cfRange, &range) else { return nil }
    return NSRange(location: range.location, length: range.length)
}

func chord(_ key: Int, _ pid: pid_t) -> Bool {
    guard NSWorkspace.shared.frontmostApplication?.processIdentifier == pid,
          let source = CGEventSource(stateID: .privateState),
          let down = CGEvent(keyboardEventSource: source, virtualKey: CGKeyCode(key), keyDown: true),
          let up = CGEvent(keyboardEventSource: source, virtualKey: CGKeyCode(key), keyDown: false)
    else { return false }
    for event in [down, up] {
        event.flags = .maskCommand
        event.setIntegerValueField(.eventSourceUserData, value: HyperKeyFeature.ownEvent)
        event.postToPid(pid)
    }
    return true
}
