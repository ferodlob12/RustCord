// Temporary: do notifications work for an application without Apple's certificate? Never merged.
import AppKit
import UserNotifications

final class App: NSObject, NSApplicationDelegate, UNUserNotificationCenterDelegate {
    func applicationDidFinishLaunching(_: Notification) {
        setbuf(stdout, nil)
        let center = UNUserNotificationCenter.current()
        center.delegate = self
        let reply = UNTextInputNotificationAction(identifier: "reply", title: "Reply", options: [], textInputButtonTitle: "Send", textInputPlaceholder: "Message")
        let read = UNNotificationAction(identifier: "read", title: "Mark As Read", options: [])
        center.setNotificationCategories([UNNotificationCategory(identifier: "message", actions: [reply, read], intentIdentifiers: [], options: [])])
        print("asking")
        center.requestAuthorization(options: [.alert, .badge, .sound]) { granted, error in
            print("granted \(granted), error \(String(describing: error))")
            center.getNotificationSettings { s in print("status \(s.authorizationStatus.rawValue), alert \(s.alertSetting.rawValue), style \(s.alertStyle.rawValue)") }
            let content = UNMutableNotificationContent()
            content.title = "Ferris"
            content.subtitle = "#general"
            content.body = "Hello from a test"
            content.categoryIdentifier = "message"
            content.threadIdentifier = "1"
            if CommandLine.arguments.count > 1, let picture = try? UNNotificationAttachment(identifier: "p", url: URL(fileURLWithPath: CommandLine.arguments[1])) { content.attachments = [picture] }
            center.add(UNNotificationRequest(identifier: "1", content: content, trigger: nil)) { error in print("added, error \(String(describing: error))") }
        }
        DispatchQueue.main.asyncAfter(deadline: .now() + 25) {
            center.getDeliveredNotifications { list in print("delivered: \(list.map { $0.request.content.body })"); exit(0) }
        }
    }
    func userNotificationCenter(_: UNUserNotificationCenter, willPresent n: UNNotification, withCompletionHandler done: @escaping (UNNotificationPresentationOptions) -> Void) {
        print("about to show \(n.request.content.body)")
        done([.banner, .list])
    }
    func userNotificationCenter(_: UNUserNotificationCenter, didReceive r: UNNotificationResponse, withCompletionHandler done: @escaping () -> Void) {
        print("answered: \(r.actionIdentifier) \((r as? UNTextInputNotificationResponse)?.userText ?? "")")
        done()
    }
}
let app = NSApplication.shared
let delegate = App()
app.delegate = delegate
app.setActivationPolicy(.regular)
app.run()
