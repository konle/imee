import AppKit
import InputMethodKit

// InputMethodKit loads this bundle as an input method server. The connection
// name and controller class are declared in Info.plist.
let bundle = Bundle.main
let connectionName = bundle.object(forInfoDictionaryKey: "InputMethodConnectionName") as? String
    ?? "Imee_Connection"
let bundleIdentifier = bundle.bundleIdentifier ?? "com.konle.imee.inputmethod"

let application = NSApplication.shared
application.setActivationPolicy(.accessory)
let server = IMKServer(name: connectionName, bundleIdentifier: bundleIdentifier)
let menuBar = MenuBarController()

// Keep the server, menu bar item and application alive for the lifetime of the input method.
withExtendedLifetime((server, menuBar)) {
    application.run()
}
