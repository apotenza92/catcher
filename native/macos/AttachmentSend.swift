import AppKit
import ApplicationServices

// Inspect only the current composer. The surrounding chat can also contain
// "Remove" and "Send" buttons belonging to previous messages.
struct AttachmentControls {
    var names: [String] = []
    var send: AXUIElement?
    var busy = false

    // Layouts nest Send at different depths as a composer grows. Climb until
    // its button and every expected attachment are in view.
    static func read(_ field: AXUIElement, target: Int, files: Int = 0) -> Self? {
        var root = field
        var result: Self?
        for _ in 0..<9 {
            guard let parent = element(root, kAXParentAttribute),
                  attribute(parent, kAXRoleAttribute) as? String != "AXWebArea" else { break }
            root = parent
            let (controls, found) = inspect(root, field: field, target: target)
            result = controls
            if found && controls.names.count >= files { break }
        }
        return result
    }

    private static func inspect(_ root: AXUIElement, field: AXUIElement, target: Int) -> (Self, Bool) {
        var result = Self()
        var found = false
        var remaining = 260
        func visit(_ node: AXUIElement, _ depth: Int) {
            remaining -= 1
            guard remaining >= 0, depth < 14 else { result.busy = true; return }
            if CFEqual(node, field) { return }
            let role = attribute(node, kAXRoleAttribute) as? String
            if role == kAXProgressIndicatorRole || role == "AXAlert" ||
               attribute(node, "AXElementBusy") as? Bool == true { result.busy = true }
            if role == kAXButtonRole {
                let name = attribute(node, kAXDescriptionAttribute) as? String ?? ""
                if name.hasPrefix("Remove ") { result.names.append(String(name.dropFirst(7))) }
                if name == ["Submit message", "Send", "Send message", "Send"][target] {
                    if found { result.busy = true }
                    found = true
                    if attribute(node, kAXEnabledAttribute) as? Bool == true { result.send = node }
                }
            }
            for child in attribute(node, kAXChildrenAttribute) as? [AXUIElement] ?? [] {
                visit(child, depth + 1)
            }
        }
        visit(root, 0)
        return (result, found)
    }

    // T3 Code only gives images a Remove button. Other files are inline tokens.
    static func buttons(_ files: [String], target: Int) -> Int {
        guard target == 0 else { return files.count }
        return files.count { ["png", "jpg", "jpeg", "gif", "webp"].contains(($0 as NSString).pathExtension.lowercased()) }
    }

    // Electron can prefix pasted images with a timestamp or convert them to WebP.
    static func matches(_ names: [String], expected: [String], draft: String,
                        value: String, target: Int) -> Bool {
        guard !expected.isEmpty else { return false }
        if target == 0, value.hasPrefix(draft) {
            // T3 lists every file on its own line after the prompt, in any order.
            let tokens = value.dropFirst(draft.count).split(separator: "\n")
                .map { $0.trimmingCharacters(in: .whitespaces) }.filter { !$0.isEmpty }
            if tokens.sorted() == expected.sorted() {
                return names.count == buttons(expected, target: 0) && names.allSatisfy(expected.contains)
            }
        }
        guard names.count == expected.count else { return false }
        var pending = expected
        for name in names {
            let plain = target == 2 ? name.replacingOccurrences(of: #"^\d{10,}_"#, with: "", options: .regularExpression) : name
            guard let index = pending.firstIndex(where: { file in
                if name == file || plain == file { return true }
                let stem = (file as NSString).deletingPathExtension
                // ChatGPT numbers a name it has already received, as in "notes(1).txt".
                let name = target == 1 ? name.replacingOccurrences(of: #"\(\d+\)(\.[^.]*)?$"#, with: "$1", options: .regularExpression) : name
                if name == file { return true }
                if target == 3 && file == "image.png" {
                    return name.range(of: #"^image_[a-f0-9]{6}\.png$"#, options: .regularExpression) != nil
                }
                return target == 1 && ["png","jpg","jpeg"].contains((file as NSString).pathExtension.lowercased())
                    && name == stem + ".webp"
            }) else { return false }
            pending.remove(at: index)
        }
        return samePrompt(value, draft)
    }
}
