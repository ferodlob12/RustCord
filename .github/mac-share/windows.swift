import Cocoa
// windows: what is on the screen, front to back.
let list = CGWindowListCopyWindowInfo([.optionOnScreenOnly], kCGNullWindowID) as! [[String: Any]]
for w in list {
  let b = w[kCGWindowBounds as String] as! [String: Any]
  print("  \(w[kCGWindowNumber as String]!) layer \(w[kCGWindowLayer as String]!) \(w[kCGWindowOwnerName as String] ?? "?") \"\(w[kCGWindowName as String] ?? "")\" x \(b["X"]!) y \(b["Y"]!) \(b["Width"]!)x\(b["Height"]!) alpha \(w[kCGWindowAlpha as String] ?? 1)")
}
