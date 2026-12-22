import AppKit
import ApplicationServices

// Inspect only the current composer. The surrounding chat can also contain
// "Remove" and "Send" buttons belonging to previous messages.
struct AttachmentControls {
    var names: [String] = []
    var send: AXUIElement?
    var busy = false

    static func read(_ field: AXUIElement, target: Int) -> Self? {
        var root = field
        for _ in 0..<[4, 1, 4, 3][target] {
            guard let parent = attribute(root, kAXParentAttribute) else { return nil }
            root = parent as! AXUIElement
        }
        var result = Self()
        var remaining = 220
        func inspect(_ node: AXUIElement, _ depth: Int) {
            remaining -= 1
            guard remaining >= 0, depth < 13 else { result.busy = true; return }
            if CFEqual(node, field) { return }
            let role = attribute(node, kAXRoleAttribute) as? String
            if role == kAXProgressIndicatorRole || role == "AXAlert" ||
               attribute(node, "AXElementBusy") as? Bool == true { result.busy = true }
            if role == kAXButtonRole {
                let name = attribute(node, kAXDescriptionAttribute) as? String ?? ""
                if name.hasPrefix("Remove ") { result.names.append(String(name.dropFirst(7))) }
                if name == ["Submit message", "Send", "Send message", "Send"][target],
                   attribute(node, kAXEnabledAttribute) as? Bool == true {
                    if result.send != nil { result.busy = true }
                    result.send = node
                }
            }
            for child in attribute(node, kAXChildrenAttribute) as? [AXUIElement] ?? [] {
                inspect(child, depth + 1)
            }
        }
        inspect(root, 0)
        return result
    }

    // Electron can prefix pasted images with a timestamp or convert them to WebP.
    static func matches(_ names: [String], expected: [String], draft: String,
                        value: String, target: Int) -> Bool {
        guard !expected.isEmpty, names.count == expected.count else { return false }
        var pending = expected
        for name in names {
            let plain = target == 2 ? name.replacingOccurrences(of: #"^\d{10,}_"#, with: "", options: .regularExpression) : name
            guard let index = pending.firstIndex(where: { file in
                if name == file || plain == file { return true }
                let stem = (file as NSString).deletingPathExtension
                if target == 3 && file == "image.png" {
                    return name.range(of: #"^image_[a-f0-9]{6}\.png$"#, options: .regularExpression) != nil
                }
                return target == 1 && ["png","jpg","jpeg"].contains((file as NSString).pathExtension.lowercased())
                    && plain == stem + ".webp"
            }) else { return false }
            pending.remove(at: index)
        }
        if value == draft || value == draft + "\n" { return true }
        guard target == 0 else { return false }
        // T3 exposes each image token as another line of the text area's value.
        let annotated = draft + names.map { " \n\n" + $0 }.joined() + " "
        return value == annotated || (draft.isEmpty && value == annotated.trimmingCharacters(in: .whitespacesAndNewlines) + " ")
    }
}
