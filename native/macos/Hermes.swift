import AppKit
import ApplicationServices

// Only the current zone is eligible. Do not select tabs, create chats or fall
// back to the most recently used chat when the requested zone isn't active.
func hermesCurrentTab(_ window: AXUIElement) -> AXUIElement? {
    var matches: [AXUIElement] = []
    var budget = 1800
    func scan(_ node: AXUIElement, _ depth: Int) {
        guard depth < 24, budget > 0 else { return }
        budget -= 1
        let role = attribute(node, kAXRoleAttribute) as? String
        if role == "AXRadioButton" {
            if let parent = attribute(node, kAXParentAttribute),
               attribute(parent as! AXUIElement, kAXRoleAttribute) as? String == "AXTabGroup",
               hermesSelected(node) { matches.append(node) }
            return
        }
        if role == kAXTextAreaRole || role == kAXButtonRole { return }
        for child in attribute(node, kAXChildrenAttribute) as? [AXUIElement] ?? [] {
            scan(child, depth + 1)
        }
    }
    scan(window, 0)
    return budget > 0 && matches.count == 1 ? matches[0] : nil
}

func hermesSelected(_ tab: AXUIElement) -> Bool {
    guard attribute(tab, kAXSelectedAttribute) as? Bool == true else {return false}
    guard let zone = ProcessInfo.processInfo.environment["CATCHER_HERMES_ZONE"] else {return true}
    return attribute(tab,kAXDescriptionAttribute) as? String == zone
}

// Selecting an agent tab can leave keyboard focus on the tab itself.
func focusHermesComposer(_ window: AXUIElement) {
    var remaining = 1500
    func find(_ node: AXUIElement, _ depth: Int) -> AXUIElement? {
        guard remaining > 0, depth < 45 else { return nil }
        remaining -= 1
        if attribute(node, kAXRoleAttribute) as? String == kAXTextAreaRole,
           attribute(node, kAXDescriptionAttribute) as? String == "Message Hermes" { return node }
        for child in (attribute(node, kAXChildrenAttribute) as? [AXUIElement] ?? []).reversed() {
            if let field = find(child, depth + 1) { return field }
        }
        return nil
    }
    if let field = find(window, 0) {
        AXUIElementSetAttributeValue(field, kAXFocusedAttribute as CFString, kCFBooleanTrue)
    }
}
