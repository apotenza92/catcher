import AppKit
import ApplicationServices

// A normal chat tab is named after the conversation. The active device in
// the Agents sidebar identifies the zone, even when the chat is renamed.
struct HermesChat {
    private let window: AXUIElement
    private let tab: AXUIElement
    private let title: String
    private let zone: String?
    private let device: AXUIElement?

    private static func children(_ node: AXUIElement) -> [AXUIElement] {
        attribute(node, kAXChildrenAttribute) as? [AXUIElement] ?? []
    }

    private static func isCurrentDevice(_ node: AXUIElement) -> Bool {
        guard attribute(node, "AXARIACurrent") as? String == "true",
              let name = attribute(node, kAXDescriptionAttribute) as? String else { return false }
        // The current agent also has aria-current. Only its device heading
        // owns the device menu.
        return children(node).contains {
            attribute($0, kAXRoleAttribute) as? String == kAXPopUpButtonRole &&
            attribute($0, kAXDescriptionAttribute) as? String == "Device details and actions: \(name)"
        }
    }

    func isSelected(in focusedWindow: AXUIElement) -> Bool {
        guard CFEqual(window, focusedWindow),
              attribute(tab, kAXSelectedAttribute) as? Bool == true,
              attribute(tab, kAXDescriptionAttribute) as? String == title else { return false }
        guard let zone else { return true }
        if let device {
            return Self.isCurrentDevice(device) && attribute(device, kAXDescriptionAttribute) as? String == zone
        }
        // With the sidebar hidden, only the main chat has a zone button.
        // A conversation with the same title as the zone is insufficient.
        return title == zone && title != "Close" && Self.children(tab).contains {
            attribute($0, kAXRoleAttribute) as? String == kAXButtonRole &&
            attribute($0, kAXDescriptionAttribute) as? String == zone
        }
    }

    static func current(in window: AXUIElement, zone: String?) -> Self? {
        var tabs: [AXUIElement] = []
        var devices: [AXUIElement] = []
        var budget = 1800
        func scan(_ node: AXUIElement, _ depth: Int, inAgents: Bool) {
            guard depth < 24, budget > 0 else { return }
            budget -= 1
            let role = attribute(node, kAXRoleAttribute) as? String
            if role == kAXTabGroupRole {
                tabs += children(node).filter {
                    attribute($0, kAXRoleAttribute) as? String == kAXRadioButtonRole &&
                    attribute($0, kAXSelectedAttribute) as? Bool == true
                }
                return
            }
            if role == kAXTextAreaRole || role == kAXButtonRole || role == kAXStaticTextRole { return }
            let name = attribute(node, kAXDescriptionAttribute) as? String ?? ""
            // Skip the transcript, which can be thousands of nodes long.
            if name.hasPrefix("Zone options for ") && name != "Zone options for Chats" { return }
            if inAgents && role == kAXGroupRole && isCurrentDevice(node) {
                devices.append(node)
                return
            }
            let agents = inAgents || (name == "Agents" && attribute(node, kAXSubroleAttribute) as? String == "AXLandmarkRegion")
            for child in children(node) { scan(child, depth + 1, inAgents: agents) }
        }
        scan(window, 0, inAgents: false)
        guard budget > 0, tabs.count == 1, devices.count <= 1,
              let title = attribute(tabs[0], kAXDescriptionAttribute) as? String else { return nil }
        let chat = Self(window: window, tab: tabs[0], title: title, zone: zone, device: devices.first)
        return chat.isSelected(in: window) ? chat : nil
    }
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
