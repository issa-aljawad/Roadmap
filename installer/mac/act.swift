// Mouse and keys for try.sh.
//   act place <pid>           where its window is
//   act click <pid> <x> <y>   clicks there, as parts of the window
//   act point <pid> <x> <y>   clicks there, in points (from the right when negative)
//   act read <pid>            what a screen reader is told is in the window
//   act key <code>            act cmd <code> [shift]            act type <text>
import AppKit

let a = CommandLine.arguments
func window(_ pid: String) -> CGRect {
    let all = CGWindowListCopyWindowInfo([.optionOnScreenOnly], kCGNullWindowID) as? [[String: Any]] ?? []
    for w in all where "\(w[kCGWindowOwnerPID as String] ?? "")" == pid {
        if let b = w[kCGWindowBounds as String] as? NSDictionary,
            let r = CGRect(dictionaryRepresentation: b), r.height > 100 { return r }
    }
    print("no window"); exit(1)
}
func wait() { usleep(120_000) }
func click(_ p: CGPoint) {
    for t in [CGEventType.mouseMoved, .leftMouseDown, .leftMouseUp] {
        CGEvent(mouseEventSource: nil, mouseType: t, mouseCursorPosition: p, mouseButton: .left)?.post(tap: .cghidEventTap)
        wait()
    }
}
func key(_ code: CGKeyCode, _ flags: CGEventFlags = []) {
    for down in [true, false] {
        let e = CGEvent(keyboardEventSource: nil, virtualKey: code, keyDown: down)
        e?.flags = flags
        e?.post(tap: .cghidEventTap)
        wait()
    }
}
func read(_ e: AXUIElement, _ deep: Int) {
    func get(_ what: String) -> AnyObject? {
        var v: CFTypeRef?
        AXUIElementCopyAttributeValue(e, what as CFString, &v)
        return v
    }
    let name = ["AXTitle", "AXDescription", "AXValue"].compactMap { get($0) as? String }.first { !$0.isEmpty }
    let on = (get("AXFocused") as? Bool) == true ? " <- the keys are here" : ""
    print(String(repeating: "  ", count: deep) + "\(get("AXRole") as? String ?? "?"): \(name ?? "")\(on)")
    if deep < 8 { for c in get("AXChildren") as? [AXUIElement] ?? [] { read(c, deep + 1) } }
}
switch a[1] {
case "read":
    print(AXIsProcessTrusted() ? "May read" : "May not read")
    let app = AXUIElementCreateApplication(pid_t(a[2])!)
    var windows: CFTypeRef?
    // The first look only tells the app that somebody's reading.
    for last in [false, true] {
        let e = AXUIElementCopyAttributeValue(app, "AXWindows" as CFString, &windows)
        if last, e != .success { print("error \(e.rawValue)") }
        for w in windows as? [AXUIElement] ?? [] {
            if last { read(w, 0) } else {
                var c: CFTypeRef?
                AXUIElementCopyAttributeValue(w, "AXChildren" as CFString, &c)
                for v in c as? [AXUIElement] ?? [] { AXUIElementCopyAttributeValue(v, "AXChildren" as CFString, &c) }
                usleep(700_000)
            }
        }
    }
case "place": print(window(a[2]))
case "click":
    let r = window(a[2])
    click(CGPoint(x: r.minX + r.width * Double(a[3])!, y: r.minY + r.height * Double(a[4])!))
case "point":
    let r = window(a[2]); let x = Double(a[3])!
    click(CGPoint(x: x < 0 ? r.maxX + x : r.minX + x, y: r.minY + Double(a[4])!))
case "key": key(CGKeyCode(a[2])!)
case "cmd": key(CGKeyCode(a[2])!, a.count > 3 ? [.maskCommand, .maskShift] : .maskCommand)
case "type":
    for c in a[2].utf16 {
        for down in [true, false] {
            let e = CGEvent(keyboardEventSource: nil, virtualKey: 0, keyDown: down)
            var u = c
            e?.keyboardSetUnicodeString(stringLength: 1, unicodeString: &u)
            e?.post(tap: .cghidEventTap)
            usleep(40_000)
        }
    }
default: print("?"); exit(1)
}
