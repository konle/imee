import AppKit

struct CandidateItem {
    let label: String
    let text: String
    let comment: String
}

struct StatusEntry {
    let title: String
    let active: Bool
    let action: () -> Void
}

private final class ActionButton: NSButton {
    var onPress: (() -> Void)?
    init(title: String, onPress: @escaping () -> Void) {
        self.onPress = onPress
        super.init(frame: NSRect(x: 0, y: 0, width: 280, height: 26))
        self.title = title
        self.wantsLayer = true
        self.isBordered = false
        self.alignment = .left
        self.font = NSFont.systemFont(ofSize: 14)
        self.target = self
        self.action = #selector(fire)
    }
    required init?(coder: NSCoder) { fatalError("init(coder:) has not been implemented") }
    @objc private func fire() { onPress?() }
}

private class OverlayPanel: NSPanel {
    override var canBecomeKey: Bool { false }
    override var canBecomeMain: Bool { false }
}

final class CandidatePanelController {
    private let panel = OverlayPanel(
        contentRect: NSRect(x: 0, y: 0, width: 320, height: 40),
        styleMask: [.borderless, .nonactivatingPanel],
        backing: .buffered,
        defer: false
    )
    private let stack = NSStackView()
    var onSelect: ((Int) -> Void)?
    private var items: [CandidateItem] = []

    init() {
        panel.isFloatingPanel = true
        panel.level = .floating
        panel.hidesOnDeactivate = false
        panel.collectionBehavior = [.canJoinAllSpaces, .fullScreenAuxiliary, .ignoresCycle]
        panel.hasShadow = true
        panel.isOpaque = false
        panel.backgroundColor = .clear
        let container = NSView()
        container.wantsLayer = true
        container.layer?.backgroundColor = NSColor.windowBackgroundColor.withAlphaComponent(0.97).cgColor
        container.layer?.cornerRadius = 9
        container.layer?.borderWidth = 1
        container.layer?.borderColor = NSColor.separatorColor.cgColor
        stack.orientation = .vertical
        stack.alignment = .leading
        stack.spacing = 4
        stack.edgeInsets = NSEdgeInsets(top: 8, left: 10, bottom: 8, right: 10)
        stack.translatesAutoresizingMaskIntoConstraints = false
        container.addSubview(stack)
        NSLayoutConstraint.activate([
            stack.leadingAnchor.constraint(equalTo: container.leadingAnchor),
            stack.trailingAnchor.constraint(equalTo: container.trailingAnchor),
            stack.topAnchor.constraint(equalTo: container.topAnchor),
            stack.bottomAnchor.constraint(equalTo: container.bottomAnchor),
        ])
        panel.contentView = container
    }

    var isVisible: Bool { panel.isVisible }

    func hide() {
        panel.orderOut(nil)
    }

    func show(items: [CandidateItem], caretRect: NSRect) {
        self.items = items
        guard !items.isEmpty else {
            hide()
            return
        }
        for view in stack.arrangedSubviews {
            stack.removeArrangedSubview(view)
            view.removeFromSuperview()
        }
        for (index, item) in items.enumerated() {
            var title = "\(item.label)  \(item.text)"
            if !item.comment.isEmpty {
                title += "   \(item.comment)"
            }
            let button = ActionButton(title: title) { [weak self] in
                self?.onSelect?(index)
            }
            button.toolTip = item.text
            stack.addArrangedSubview(button)
            button.widthAnchor.constraint(equalToConstant: 300).isActive = true
            button.heightAnchor.constraint(equalToConstant: 26).isActive = true
        }
        let width: CGFloat = 320
        let height = CGFloat(items.count) * 30 + 16
        panel.setContentSize(NSSize(width: width, height: height))
        let screen = NSScreen.screens.first(where: { $0.frame.contains(NSPoint(x: caretRect.minX, y: caretRect.minY)) }) ?? NSScreen.main
        var x = caretRect.minX
        var y = caretRect.minY - height - 4
        if let visible = screen?.visibleFrame {
            if y < visible.minY + 4 {
                y = caretRect.maxY + 4
            }
            if x + width > visible.maxX - 4 {
                x = visible.maxX - width - 4
            }
            if x < visible.minX + 4 { x = visible.minX + 4 }
        }
        panel.setFrameOrigin(NSPoint(x: x, y: y))
        panel.orderFrontRegardless()
    }
}

final class StatusPanelController {
    private let panel = OverlayPanel(
        contentRect: NSRect(x: 0, y: 0, width: 460, height: 200),
        styleMask: [.borderless, .nonactivatingPanel],
        backing: .buffered,
        defer: false
    )
    private let stack = NSStackView()
    private(set) var entries: [StatusEntry] = []
    private var selected = 0
    private var buttonViews: [NSButton] = []
    var onClose: (() -> Void)?

    init() {
        panel.isFloatingPanel = true
        panel.level = .floating
        panel.hidesOnDeactivate = false
        panel.collectionBehavior = [.canJoinAllSpaces, .fullScreenAuxiliary, .ignoresCycle]
        panel.hasShadow = true
        panel.isOpaque = false
        panel.backgroundColor = .clear
        let container = NSView()
        container.wantsLayer = true
        container.layer?.backgroundColor = NSColor.windowBackgroundColor.withAlphaComponent(0.98).cgColor
        container.layer?.cornerRadius = 10
        container.layer?.borderWidth = 1
        container.layer?.borderColor = NSColor.separatorColor.cgColor
        stack.orientation = .vertical
        stack.alignment = .leading
        stack.spacing = 5
        stack.edgeInsets = NSEdgeInsets(top: 10, left: 12, bottom: 10, right: 12)
        stack.translatesAutoresizingMaskIntoConstraints = false
        container.addSubview(stack)
        NSLayoutConstraint.activate([
            stack.leadingAnchor.constraint(equalTo: container.leadingAnchor),
            stack.trailingAnchor.constraint(equalTo: container.trailingAnchor),
            stack.topAnchor.constraint(equalTo: container.topAnchor),
            stack.bottomAnchor.constraint(equalTo: container.bottomAnchor),
        ])
        panel.contentView = container
    }

    var isVisible: Bool { panel.isVisible }

    func hide() {
        panel.orderOut(nil)
    }

    func show(title: String, entries: [StatusEntry], anchor: NSPoint) {
        self.entries = entries
        self.selected = 0
        for view in stack.arrangedSubviews {
            stack.removeArrangedSubview(view)
            view.removeFromSuperview()
        }
        buttonViews.removeAll()
        let header = NSTextField(labelWithString: title)
        header.font = NSFont.boldSystemFont(ofSize: 16)
        stack.addArrangedSubview(header)
        let hint = NSTextField(labelWithString: "↑↓ 选择   Enter 切换   Esc 关闭")
        hint.font = NSFont.systemFont(ofSize: 11)
        hint.textColor = .secondaryLabelColor
        stack.addArrangedSubview(hint)
        for entry in entries {
            let button = ActionButton(title: (entry.active ? "◉  " : "○  ") + entry.title, onPress: entry.action)
            stack.addArrangedSubview(button)
            button.widthAnchor.constraint(equalToConstant: 430).isActive = true
            buttonViews.append(button)
        }
        panel.setContentSize(NSSize(width: 460, height: CGFloat(entries.count) * 30 + 64))
        let screen = NSScreen.main?.visibleFrame ?? NSRect(x: 0, y: 0, width: 1440, height: 900)
        var x = anchor.x
        var y = anchor.y - panel.frame.height
        if y < screen.minY + 8 { y = screen.minY + 8 }
        if x + panel.frame.width > screen.maxX - 8 { x = screen.maxX - panel.frame.width - 8 }
        if x < screen.minX + 8 { x = screen.minX + 8 }
        panel.setFrameOrigin(NSPoint(x: x, y: y))
        panel.orderFrontRegardless()
        highlight(0)
    }

    func highlight(_ index: Int) {
        guard !buttonViews.isEmpty else { return }
        selected = max(0, min(index, buttonViews.count - 1))
        for (i, button) in buttonViews.enumerated() {
            button.layer?.backgroundColor = i == selected ? NSColor.selectedContentBackgroundColor.withAlphaComponent(0.22).cgColor : NSColor.clear.cgColor
            button.layer?.cornerRadius = 5
        }
    }

    func moveSelection(_ delta: Int) {
        guard !buttonViews.isEmpty else { return }
        highlight((selected + delta + buttonViews.count) % buttonViews.count)
    }

    func activateSelected() {
        guard selected >= 0 && selected < entries.count else { return }
        entries[selected].action()
    }
}
