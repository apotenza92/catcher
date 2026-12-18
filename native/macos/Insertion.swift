import AppKit
import ApplicationServices

private func attribute(_ element: AXUIElement, _ name: String) -> CFTypeRef? {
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

// Retain the actual focused element, never a window title or its contents.
// If the user moves focus during inference, leave the result in Quick Capture.
func insertDictation() -> Bool {
    guard let pid=NSWorkspace.shared.frontmostApplication?.processIdentifier,
          let original=editable(pid) else {return false}
    let data=FileHandle.standardInput.readDataToEndOfFile()
    guard let text=String(data:data,encoding:.utf8), !text.isEmpty,
          let current=editable(pid), CFEqual(original,current) else {return false}
    return AXUIElementSetAttributeValue(current,kAXSelectedTextAttribute as CFString,text as CFString) == .success
}
