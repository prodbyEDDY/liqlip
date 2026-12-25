// Hands and eyes of the Mac end-to-end test (run.py): real key and mouse events, the
// Accessibility tree of any app, the default audio devices. Built with swiftc on the runner.
import AppKit
import ApplicationServices
import CoreAudio

let args = Array(CommandLine.arguments.dropFirst())
func die(_ s: String) -> Never { FileHandle.standardError.write((s + "\n").data(using: .utf8)!); exit(1) }
func num(_ i: Int) -> Double { guard i < args.count, let v = Double(args[i]) else { die("argument \(i): a number") }; return v }
let source = CGEventSource(stateID: .hidSystemState)
func nap(_ ms: UInt32) { usleep(ms * 1000) }

// ── Keys ────────────────────────────────────────────────────────────────────

/// Name → key code, general flag, device bit (IOLLEvent.h).
let modifiers: [String: (CGKeyCode, CGEventFlags, UInt64)] = [
  "cmd": (55, .maskCommand, 0x8), "shift": (56, .maskShift, 0x2), "opt": (58, .maskAlternate, 0x20),
  "ctrl": (59, .maskControl, 0x1), "ropt": (61, .maskAlternate, 0x40), "rcmd": (54, .maskCommand, 0x10),
]

func modifier(_ name: String, _ down: Bool, _ held: CGEventFlags) -> CGEventFlags {
  guard let (code, flag, bit) = modifiers[name] else { die("no modifier \(name)") }
  var flags = held
  let own = CGEventFlags(rawValue: flag.rawValue | bit)
  if down { flags.insert(own) } else { flags.remove(own) }
  let e = CGEvent(keyboardEventSource: source, virtualKey: code, keyDown: down)!
  e.type = .flagsChanged
  e.flags = flags
  e.post(tap: .cghidEventTap)
  nap(15)
  return flags
}

/// A chord the way a person presses it: modifiers down, key, modifiers up.
func chord(_ code: CGKeyCode, _ mods: [String]) {
  var flags: CGEventFlags = []
  for m in mods { flags = modifier(m, true, flags) }
  for down in [true, false] {
    let e = CGEvent(keyboardEventSource: source, virtualKey: code, keyDown: down)!
    e.flags = flags
    e.post(tap: .cghidEventTap)
    nap(30)
  }
  for m in mods.reversed() { flags = modifier(m, false, flags) }
}

// ── Mouse ───────────────────────────────────────────────────────────────────

func mouse(_ type: CGEventType, _ p: CGPoint, _ button: CGMouseButton = .left) {
  let e = CGEvent(mouseEventSource: source, mouseType: type, mouseCursorPosition: p, mouseButton: button)!
  e.setIntegerValueField(.mouseEventClickState, value: 1)
  e.post(tap: .cghidEventTap)
  nap(20)
}

// ── Accessibility ───────────────────────────────────────────────────────────

func get(_ e: AXUIElement, _ name: String) -> AnyObject? {
  var v: AnyObject?
  return AXUIElementCopyAttributeValue(e, name as CFString, &v) == .success ? v : nil
}
func text(_ e: AXUIElement, _ name: String) -> String { (get(e, name) as? String) ?? "" }
func label(_ e: AXUIElement) -> String {
  for a in ["AXTitle", "AXDescription", "AXValue"] { let t = text(e, a); if !t.isEmpty { return t } }
  return ""
}
func frame(_ e: AXUIElement) -> CGRect? {
  guard let p = get(e, "AXPosition"), let s = get(e, "AXSize") else { return nil }
  var o = CGPoint.zero, z = CGSize.zero
  AXValueGetValue(p as! AXValue, .cgPoint, &o)
  AXValueGetValue(s as! AXValue, .cgSize, &z)
  return CGRect(origin: o, size: z)
}
func walk(_ e: AXUIElement, _ depth: Int = 0, _ visit: (AXUIElement, Int) -> Bool) -> Bool {
  if depth > 60 { return false }
  if visit(e, depth) { return true }
  for c in (get(e, "AXChildren") as? [AXUIElement]) ?? [] where walk(c, depth + 1, visit) { return true }
  return false
}
func app(_ pid: String) -> AXUIElement {
  guard let p = pid_t(pid) else { die("pid") }
  let a = AXUIElementCreateApplication(p)
  AXUIElementSetMessagingTimeout(a, 3)
  // A webview builds its tree only for somebody who asks.
  AXUIElementSetAttributeValue(a, "AXEnhancedUserInterface" as CFString, kCFBooleanTrue)
  AXUIElementSetAttributeValue(a, "AXManualAccessibility" as CFString, kCFBooleanTrue)
  return a
}
func find(_ root: AXUIElement, _ role: String, _ want: String) -> AXUIElement? {
  var hit: AXUIElement?
  for exact in [true, false] {
    _ = walk(root) { e, _ in
      guard role == "*" || text(e, "AXRole") == role else { return false }
      let l = label(e)
      guard exact ? l == want : l.localizedCaseInsensitiveContains(want) else { return false }
      hit = e
      return true
    }
    if hit != nil { return hit }
  }
  return nil
}

// ── Audio ───────────────────────────────────────────────────────────────────

func address(_ s: AudioObjectPropertySelector) -> AudioObjectPropertyAddress {
  AudioObjectPropertyAddress(mSelector: s, mScope: kAudioObjectPropertyScopeGlobal, mElement: kAudioObjectPropertyElementMain)
}
func devices() -> [(AudioObjectID, String)] {
  var a = address(kAudioHardwarePropertyDevices), size = UInt32(0)
  let system = AudioObjectID(kAudioObjectSystemObject)
  AudioObjectGetPropertyDataSize(system, &a, 0, nil, &size)
  var ids = [AudioObjectID](repeating: 0, count: Int(size) / MemoryLayout<AudioObjectID>.size)
  AudioObjectGetPropertyData(system, &a, 0, nil, &size, &ids)
  return ids.map { id in
    var n = address(kAudioObjectPropertyName), s = UInt32(MemoryLayout<CFString?>.size)
    var name: Unmanaged<CFString>?
    AudioObjectGetPropertyData(id, &n, 0, nil, &s, &name)
    return (id, name?.takeRetainedValue() as String? ?? "?")
  }
}

switch args.first ?? "" {
case "key": // key <code> [mod…]
  chord(CGKeyCode(num(1)), Array(args.dropFirst(2)))
case "hold": // hold <modifier> <seconds>
  let f = modifier(args[1], true, [])
  nap(UInt32(num(2) * 1000))
  _ = modifier(args[1], false, f)
case "down": _ = modifier(args[1], true, [])
case "up": _ = modifier(args[1], false, CGEventFlags(rawValue: modifiers[args[1]]!.1.rawValue | modifiers[args[1]]!.2))
case "move": mouse(.mouseMoved, CGPoint(x: num(1), y: num(2)))
case "click", "rclick":
  let p = CGPoint(x: num(1), y: num(2)), right = args[0] == "rclick"
  mouse(.mouseMoved, p)
  mouse(right ? .rightMouseDown : .leftMouseDown, p, right ? .right : .left)
  mouse(right ? .rightMouseUp : .leftMouseUp, p, right ? .right : .left)
case "drag": // drag <x1> <y1> <x2> <y2>
  let a = CGPoint(x: num(1), y: num(2)), b = CGPoint(x: num(3), y: num(4))
  mouse(.mouseMoved, a)
  nap(100)
  mouse(.leftMouseDown, a)
  for i in 1...20 {
    let t = Double(i) / 20
    mouse(.leftMouseDragged, CGPoint(x: a.x + (b.x - a.x) * t, y: a.y + (b.y - a.y) * t))
  }
  nap(200)
  mouse(.leftMouseUp, b)
case "front":
  // CGWindowList, not NSWorkspace: a tool without a run loop would see a stale answer there.
  var pid: pid_t = 0
  var focused: AnyObject?
  let system = AXUIElementCreateSystemWide()
  if AXUIElementCopyAttributeValue(system, "AXFocusedApplication" as CFString, &focused) == .success { AXUIElementGetPid(focused as! AXUIElement, &pid) }
  print(pid, NSWorkspace.shared.frontmostApplication?.localizedName ?? "?")
case "taps": // the event taps of every process, and who hides the keys from them
  var n: UInt32 = 0
  CGGetEventTapList(0, nil, &n)
  var taps = [CGEventTapInformation](repeating: CGEventTapInformation(), count: Int(n))
  CGGetEventTapList(n, &taps, &n)
  for t in taps.prefix(Int(n)) { print("pid", t.tappingProcess, "enabled", t.enabled, "events", String(t.eventsOfInterest, radix: 16), "µs", t.avgUsecLatency, t.maxUsecLatency) }
  let session = CGSessionCopyCurrentDictionary() as? [String: Any] ?? [:]
  print("secure input:", session["kCGSSessionSecureInputPID"] ?? "none")
  print("flags:", String(CGEventSource.flagsState(.hidSystemState).rawValue, radix: 16), "right option:", CGEventSource.keyState(.hidSystemState, key: 61))
  print("pasteboard:", NSPasteboard.general.changeCount, (NSPasteboard.general.types ?? []).map(\.rawValue))
case "windows": // windows [pid]
  let all = CGWindowListCopyWindowInfo([.optionOnScreenOnly], kCGNullWindowID) as? [[String: Any]] ?? []
  for w in all where args.count < 2 || "\(w[kCGWindowOwnerPID as String] ?? 0)" == args[1] {
    let b = w[kCGWindowBounds as String] as? [String: Double] ?? [:]
    print(w[kCGWindowOwnerPID as String] ?? 0, w[kCGWindowLayer as String] ?? 0, Int(b["X"] ?? 0), Int(b["Y"] ?? 0), Int(b["Width"] ?? 0), Int(b["Height"] ?? 0),
          w[kCGWindowOwnerName as String] ?? "", "|", w[kCGWindowName as String] ?? "")
  }
case "tree": // tree <pid>: everything with a name
  _ = walk(app(args[1])) { e, d in
    let l = label(e).prefix(90)
    if !l.isEmpty { print(String(repeating: " ", count: min(d, 20)) + text(e, "AXRole"), "“\(l)”", frame(e).map { "\(Int($0.minX)),\(Int($0.minY)) \(Int($0.width))×\(Int($0.height))" } ?? "") }
    return false
  }
case "press": // press <pid> <role|*> <label>
  guard let e = find(app(args[1]), args[2], args[3]) else { die("not found: \(args[2]) “\(args[3])”") }
  AXUIElementPerformAction(e, "AXScrollToVisible" as CFString)
  if AXUIElementPerformAction(e, "AXPress" as CFString) != .success {
    guard let f = frame(e) else { die("cannot press") }
    mouse(.mouseMoved, CGPoint(x: f.midX, y: f.midY))
    mouse(.leftMouseDown, CGPoint(x: f.midX, y: f.midY))
    mouse(.leftMouseUp, CGPoint(x: f.midX, y: f.midY))
  }
case "where": // where <pid> <role|*> <label> → the middle of it
  guard let e = find(app(args[1]), args[2], args[3]), let f = frame(e) else { die("not found: \(args[2]) “\(args[3])”") }
  print(Int(f.midX), Int(f.midY))
case "trayclick", "trayrclick": // the status item of an app
  guard let bar = get(app(args[1]), "AXExtrasMenuBar"), let item = (get(bar as! AXUIElement, "AXChildren") as? [AXUIElement])?.first, let f = frame(item) else { die("no status item") }
  print(Int(f.midX), Int(f.midY))
  let right = args[0] == "trayrclick", p = CGPoint(x: f.midX, y: f.midY)
  mouse(.mouseMoved, p)
  mouse(right ? .rightMouseDown : .leftMouseDown, p, right ? .right : .left)
  mouse(right ? .rightMouseUp : .leftMouseUp, p, right ? .right : .left)
case "value": // value <pid>: the text of the first text area or field
  var out: String?
  _ = walk(app(args[1])) { e, _ in
    guard ["AXTextArea", "AXTextField"].contains(text(e, "AXRole")) else { return false }
    out = text(e, "AXValue")
    return true
  }
  guard let out else { die("no text field") }
  print(out)
case "audio": // audio [part of a name]: list, or make it the default input and output
  let all = devices()
  guard args.count > 1 else { all.forEach { print($0.0, $0.1) }; break }
  guard var d = all.first(where: { $0.1.localizedCaseInsensitiveContains(args[1]) }) else { die("no device: \(all.map(\.1))") }
  for s in [kAudioHardwarePropertyDefaultInputDevice, kAudioHardwarePropertyDefaultOutputDevice] {
    var a = address(s)
    let r = AudioObjectSetPropertyData(AudioObjectID(kAudioObjectSystemObject), &a, 0, nil, 4, &d.0)
    if r != 0 { die("set default: \(r)") }
  }
  print(d.1)
default: die("unknown command")
}
