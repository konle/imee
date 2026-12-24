import AppKit

extension Notification.Name {
    static let imeeShowStatusPanel = Notification.Name("ImeeShowStatusPanel")
}

final class MenuBarController: NSObject {
    private let statusItem = NSStatusBar.system.statusItem(withLength: NSStatusItem.variableLength)
    private let engine = EngineClient()

    override init() {
        super.init()
        if let button = statusItem.button {
            button.title = "万"
            button.toolTip = "Imee 万象输入法"
        }
        rebuildMenu()
    }

    private func rebuildMenu() {
        let menu = NSMenu()
        let status = NSMenuItem(
            title: "显示万象状态面板",
            action: #selector(showStatusPanel),
            keyEquivalent: ""
        )
        status.target = self
        menu.addItem(status)
        menu.addItem(.separator())
        let settings = NSMenuItem(
            title: "打开 Imee 设置…",
            action: #selector(openSettings),
            keyEquivalent: ","
        )
        settings.target = self
        menu.addItem(settings)
        let restart = NSMenuItem(
            title: "重启 Rime 引擎",
            action: #selector(restartEngine),
            keyEquivalent: ""
        )
        restart.target = self
        menu.addItem(restart)
        menu.addItem(.separator())
        let quit = NSMenuItem(
            title: "退出菜单栏图标",
            action: #selector(quitMenuBar),
            keyEquivalent: ""
        )
        quit.target = self
        menu.addItem(quit)
        statusItem.menu = menu
    }

    @objc private func showStatusPanel() {
        NotificationCenter.default.post(name: .imeeShowStatusPanel, object: nil)
    }

    @objc private func openSettings() {
        let bundle = Bundle.main.bundleURL
        let candidates = [
            bundle.appendingPathComponent("Contents/MacOS/imee"),
            bundle.appendingPathComponent("Contents/Helpers/imee"),
        ]
        for url in candidates where FileManager.default.isExecutableFile(atPath: url.path) {
            let task = Process()
            task.executableURL = url
            task.standardInput = FileHandle.nullDevice
            task.standardOutput = FileHandle.nullDevice
            task.standardError = FileHandle.nullDevice
            try? task.run()
            return
        }
    }

    @objc private func restartEngine() {
        let bundle = Bundle.main.bundleURL
        let cli = bundle.appendingPathComponent("Contents/Helpers/imee-cli")
        guard FileManager.default.isExecutableFile(atPath: cli.path) else { return }
        let task = Process()
        task.executableURL = cli
        task.arguments = ["restart", "--home", engine.homePath]
        task.standardInput = FileHandle.nullDevice
        task.standardOutput = FileHandle.nullDevice
        task.standardError = FileHandle.nullDevice
        try? task.run()
    }

    @objc private func quitMenuBar() {
        NSApp.terminate(nil)
    }
}
