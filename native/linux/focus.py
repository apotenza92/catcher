"""Return an opaque identity for the focused, editable AT-SPI control."""
import gi, json, sys
gi.require_version("Atspi", "2.0")
from gi.repository import Atspi as A

A.set_timeout(300, 500)
def focused(node, depth=0):
    if depth > 48:
        return
    states = node.get_state_set()
    if states.contains(A.StateType.FOCUSED) and states.contains(A.StateType.EDITABLE):
        if node.get_role() != A.Role.PASSWORD_TEXT:
            identity = f"{node.get_process_id()} {node.path}"
            if len(sys.argv) == 1:
                print(identity)
            elif sys.argv[1] == identity:
                # Observe only a short field that Rust verifies equals the dictation.
                for request in sys.stdin:
                    node.clear_cache()
                    window.clear_cache()
                    state = node.get_state_set()
                    if (not window.get_state_set().contains(A.StateType.ACTIVE)
                            or not state.contains(A.StateType.FOCUSED)
                            or not state.contains(A.StateType.EDITABLE)
                            or node.get_role() == A.Role.PASSWORD_TEXT
                            or not 0 < node.get_character_count() <= 1064):
                        break
                    print(json.dumps(node.get_text(0, -1)), flush=True)
        raise SystemExit
    for i in range(node.get_child_count()):
        child = node.get_child_at_index(i)
        if child and child.get_role() not in (A.Role.LIST_ITEM, A.Role.TABLE_CELL):
            focused(child, depth + 1)

desktop = A.get_desktop(0)
for i in range(desktop.get_child_count()):
    app = desktop.get_child_at_index(i)
    for j in range(app.get_child_count()):
        window = app.get_child_at_index(j)
        if window and window.get_state_set().contains(A.StateType.ACTIVE):
            focused(window)
