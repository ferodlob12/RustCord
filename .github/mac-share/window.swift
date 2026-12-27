import Cocoa
// window TALL_AFTER CLOSE_AFTER [sound] [minimise]: a window with four colours; 0 = never.
final class Colours: NSView {
  var step: CGFloat = 0
  override var isOpaque: Bool { true }
  override func draw(_ dirty: NSRect) {
    let (w, h) = (bounds.width / 2, bounds.height / 2)
    let c = [NSColor(srgbRed: 1, green: 0, blue: 0, alpha: 1), NSColor(srgbRed: 0, green: 1, blue: 0, alpha: 1),
             NSColor(srgbRed: 0, green: 0, blue: 1, alpha: 1), NSColor(srgbRed: 0.5, green: 0.5, blue: 0.5, alpha: 1)]
    for i in 0..<4 { c[i].setFill(); NSRect(x: CGFloat(i % 2) * w, y: CGFloat(i / 2) * h, width: w, height: h).fill() }
    NSColor.white.setFill()
    NSRect(x: step.truncatingRemainder(dividingBy: max(bounds.width, 1)), y: h - 6, width: 24, height: 12).fill()
  }
}
let args = CommandLine.arguments
let app = NSApplication.shared
app.setActivationPolicy(.regular)
let win = NSWindow(contentRect: NSRect(x: 200, y: 200, width: 640, height: 360), styleMask: [.titled, .closable, .resizable, .miniaturizable], backing: .buffered, defer: false)
win.title = "RustCord test window"
win.isReleasedWhenClosed = false
let view = Colours()
win.contentView = view
win.makeKeyAndOrderFront(nil)
app.activate(ignoringOtherApps: true)
Timer.scheduledTimer(withTimeInterval: 1.0 / 60, repeats: true) { _ in view.step += 4; view.needsDisplay = true }
let tall = Double(args.count > 1 ? args[1] : "0")!, close = Double(args.count > 2 ? args[2] : "0")!
if tall > 0 { Timer.scheduledTimer(withTimeInterval: tall, repeats: false) { _ in print("window: tall now"); fflush(stdout); win.setContentSize(NSSize(width: 300, height: 600)) } }
if close > 0 { Timer.scheduledTimer(withTimeInterval: close, repeats: false) { _ in print("window: closed now"); fflush(stdout); win.close() } }
var sound: NSSound?
if args.count > 3 {
  sound = NSSound(contentsOfFile: "/System/Library/Sounds/Submarine.aiff", byReference: true)
  sound?.loops = true
  print("window: plays \(sound?.play() ?? false)")
}
if args.count > 4 {
  Timer.scheduledTimer(withTimeInterval: 7, repeats: false) { _ in print("window: minimised now"); fflush(stdout); win.miniaturize(nil) }
  Timer.scheduledTimer(withTimeInterval: 20, repeats: false) { _ in print("window: back now"); fflush(stdout); win.deminiaturize(nil) }
}
let screen = NSScreen.main!.frame
print("window: screen \(screen.width)x\(screen.height) scale \(NSScreen.main!.backingScaleFactor), centre \(win.frame.midX) \(screen.height - win.frame.midY)")
fflush(stdout)
app.run()
