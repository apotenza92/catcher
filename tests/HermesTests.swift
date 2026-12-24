import AppKit

// Use inert handles so the real tree walk can run without Accessibility or a live chat.
private var attributes: [ObjectIdentifier: [String: AnyObject]] = [:]

func attribute(_ element: AXUIElement, _ name: String) -> CFTypeRef? {
    attributes[ObjectIdentifier(element)]?[name]
}

private func node(_ role: String, _ label: String = "", _ children: [AXUIElement] = []) -> AXUIElement {
    let element = AXUIElementCreateApplication(pid_t(100_000 + attributes.count))
    attributes[ObjectIdentifier(element)] = [
        kAXRoleAttribute: role as NSString,
        kAXDescriptionAttribute: label as NSString,
        kAXChildrenAttribute: children as NSArray
    ]
    return element
}

private func set(_ element: AXUIElement, _ name: String, _ value: Any) {
    attributes[ObjectIdentifier(element)]![name] = value as AnyObject
}

@main struct HermesTests {
    static func main() {
        let device = node("AXGroup", "Test machine", [
            node("AXPopUpButton", "Device details and actions: Test machine")
        ])
        let agent = node("AXGroup", "Hermes · Test machine")
        let agents = node("AXGroup", "Agents", [device, agent])
        set(agents, kAXSubroleAttribute, "AXLandmarkRegion")
        set(device, "AXARIACurrent", "true")
        set(agent, "AXARIACurrent", "true")
        let tab = node("AXRadioButton", "An ordinary conversation", [node("AXButton", "Close")])
        set(tab, kAXSelectedAttribute, true)
        let tabs = node("AXTabGroup", "", [tab])
        let transcript = node("AXGroup", "Zone options for An ordinary conversation",
                              Array(repeating: node("AXStaticText"), count: 2500))
        let window = node("AXWindow", "", [agents, tabs, transcript])
        func current(_ zone: String? = "Test machine") -> HermesChat? {
            HermesChat.current(in: window, zone: zone)
        }
        let chat = current()
        precondition(chat?.isSelected(in: window) == true)
        precondition(chat?.isSelected(in: node("AXWindow")) == false)
        precondition(current("Other machine") == nil)
        precondition(current("Hermes · Test machine") == nil)
        precondition(current(nil) != nil)
        set(device, "AXARIACurrent", "false")
        precondition(chat?.isSelected(in: window) == false && current() == nil)
        set(device, "AXARIACurrent", "true")
        set(tab, kAXSelectedAttribute, false)
        precondition(chat?.isSelected(in: window) == false && current() == nil)
        set(tab, kAXSelectedAttribute, true)
        set(tab, kAXDescriptionAttribute, "Changed chat")
        precondition(chat?.isSelected(in: window) == false)
        let second = node("AXRadioButton", "Another chat")
        set(second, kAXSelectedAttribute, true)
        set(tabs, kAXChildrenAttribute, [tab, second])
        precondition(current() == nil)

        // Hidden sidebar. A tab title alone cannot establish the device.
        set(window, kAXChildrenAttribute, [tabs])
        set(tabs, kAXChildrenAttribute, [tab])
        set(tab, kAXDescriptionAttribute, "Close")
        precondition(current("Close") == nil)
        set(tab, kAXDescriptionAttribute, "Test machine")
        precondition(current() == nil)
        set(tab, kAXChildrenAttribute, [node("AXButton", "Test machine")])
        precondition(current()?.isSelected(in: window) == true)
        precondition(current("Other machine") == nil)
        set(window, kAXChildrenAttribute, [agents, tabs])
        set(device, kAXDescriptionAttribute, "Other machine")
        set(device, kAXChildrenAttribute, [node("AXPopUpButton", "Device details and actions: Other machine")])
        precondition(current() == nil)
    }
}
