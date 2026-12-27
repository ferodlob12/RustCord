import Cocoa
// click X Y [click]: moves the pointer there (from the top left), and clicks.
let a = CommandLine.arguments
let p = CGPoint(x: Double(a[1])!, y: Double(a[2])!)
func post(_ t: CGEventType) {
  CGEvent(mouseEventSource: nil, mouseType: t, mouseCursorPosition: p, mouseButton: .left)?.post(tap: .cghidEventTap)
  usleep(150_000)
}
print("may post events: \(CGPreflightPostEventAccess()), trusted: \(AXIsProcessTrusted())")
post(.mouseMoved)
if a.count > 3 { post(.leftMouseDown); post(.leftMouseUp) }
