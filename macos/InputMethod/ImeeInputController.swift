import AppKit
import InputMethodKit

private let MASK_SHIFT = 1 << 0
private let MASK_LOCK = 1 << 1
private let MASK_CONTROL = 1 << 2
private let MASK_ALT = 1 << 3

@objc(ImeeInputController)
final class ImeeInputController: IMKInputController {
    private let engine = EngineClient()
    private let candidatePanel = CandidatePanelController()
    private let statusPanel = StatusPanelController()
    private var lastSnapshot: [String: Any]?
    private var menuModel: [String: Any]?
    private var statusVisible = false
    private var markedActive = false
    private var activeClient: IMKTextInput?

    override init!(server: IMKServer!, delegate: Any!, client inputClient: Any!) {
        super.init(server: server, delegate: delegate, client: inputClient)
        candidatePanel.onSelect = { [weak self] index in
            self?.selectCandidate(index)
        }
        NotificationCenter.default.addObserver(
            self,
            selector: #selector(handleMenuBarShowPanel),
            name: .imeeShowStatusPanel,
            object: nil
        )
    }

    @objc private func handleMenuBarShowPanel() {
        showStatusPanel(at: NSEvent.mouseLocation)
    }

    override func activateServer(_ sender: Any!) {
        super.activateServer(sender)
        activeClient = sender as? IMKTextInput
        statusVisible = false
        markedActive = false
        candidatePanel.hide()
        statusPanel.hide()
        refreshState()
        refreshMenuModel()
    }

    override func deactivateServer(_ sender: Any!) {
        candidatePanel.hide()
        statusPanel.hide()
        statusVisible = false
        markedActive = false
        activeClient = nil
        super.deactivateServer(sender)
    }

    override func inputControllerWillClose() {
        candidatePanel.hide()
        statusPanel.hide()
        engine.close()
        super.inputControllerWillClose()
    }

    override func menu() -> NSMenu! {
        let menu = NSMenu()
        let panelItem = NSMenuItem(
            title: "Imee 状态面板",
            action: #selector(showStatusPanelFromMenu),
            keyEquivalent: ""
        )
        panelItem.target = self
        menu.addItem(panelItem)
        let deployItem = NSMenuItem(
            title: "打开 Imee 设置…",
            action: #selector(openSettingsFromMenu),
            keyEquivalent: ""
        )
        deployItem.target = self
        menu.addItem(deployItem)
        return menu
    }

    @objc private func showStatusPanelFromMenu() {
        showStatusPanel(at: NSEvent.mouseLocation)
    }

    @objc private func openSettingsFromMenu() {
        let bundle = Bundle.main.bundleURL
        let settings = bundle.appendingPathComponent("Contents/MacOS/imee")
        if FileManager.default.isExecutableFile(atPath: settings.path) {
            let task = Process()
            task.executableURL = settings
            try? task.run()
        }
    }

    override func handle(_ event: NSEvent!, client: Any!) -> Bool {
        guard let event = event else { return false }
        let inputClient = (client as? IMKTextInput) ?? activeClient
        if let inputClient = inputClient {
            activeClient = inputClient
        }
        guard event.type == .keyDown || event.type == .keyUp else {
            return false
        }
        if event.type == .keyUp {
            return statusVisible
        }
        let key = rimeKey(from: event)
        if let key = key, matchesMenuHotkey(key) {
            if statusVisible {
                hideStatusPanel()
            } else {
                showStatusPanel(at: NSEvent.mouseLocation)
            }
            return true
        }
        if statusVisible {
            handleStatusKey(event)
            return true
        }
        // Let the host application handle command shortcuts.
        if event.modifierFlags.contains(.command) {
            return false
        }
        guard let mapped = key else { return false }
        guard let client = inputClient else { return false }
        return processEngineKey(mapped.0, mask: mapped.1, client: client)
    }

    private func handleStatusKey(_ event: NSEvent) {
        switch event.keyCode {
        case 53: // Escape
            hideStatusPanel()
        case 126: // Up
            statusPanel.moveSelection(-1)
        case 125: // Down
            statusPanel.moveSelection(1)
        case 36, 76: // Return / keypad Enter
            statusPanel.activateSelected()
        default:
            break
        }
    }

    private func processEngineKey(_ keycode: Int, mask: Int, client: IMKTextInput) -> Bool {
        guard let response = engine.request([
            "op": "process_key",
            "keycode": keycode,
            "mask": mask,
        ]) else {
            return false
        }
        return applyKeyOutcome(response, client: client)
    }

    private func applyKeyOutcome(_ response: [String: Any], client: IMKTextInput) -> Bool {
        guard (response["kind"] as? String) == "key" else { return false }
        let consumed = response["consumed"] as? Bool ?? false
        if let commit = response["commit"] as? String, !commit.isEmpty {
            commitText(commit, client: client)
            markedActive = false
        }
        if let snapshot = response["snapshot"] as? [String: Any] {
            applySnapshot(snapshot, client: client)
        }
        return consumed
    }

    private func commitText(_ text: String, client: IMKTextInput) {
        let marked = client.markedRange()
        let range = marked.length > 0 ? marked : NSRange(location: NSNotFound, length: 0)
        client.insertText(text, replacementRange: range)
        if markedActive {
            client.setMarkedText(
                "",
                selectionRange: NSRange(location: 0, length: 0),
                replacementRange: range
            )
        }
    }

    private func applySnapshot(_ snapshot: [String: Any], client: IMKTextInput, showCandidates: Bool = true) {
        lastSnapshot = snapshot
        let composition = snapshot["composition"] as? [String: Any]
        let preedit = composition?["preedit"] as? String ?? ""
        if preedit.isEmpty {
            if markedActive {
                let marked = client.markedRange()
                let range = marked.length > 0 ? marked : NSRange(location: NSNotFound, length: 0)
                client.setMarkedText(
                    "",
                    selectionRange: NSRange(location: 0, length: 0),
                    replacementRange: range
                )
                markedActive = false
            }
            candidatePanel.hide()
            return
        }
        let length = preedit.utf16.count
        let caret = min(max(0, (composition?["cursor_pos"] as? Int) ?? length), length)
        client.setMarkedText(
            preedit,
            selectionRange: NSRange(location: caret, length: 0),
            replacementRange: NSRange(location: NSNotFound, length: 0)
        )
        markedActive = true
        if !showCandidates {
            candidatePanel.hide()
            return
        }
        let menu = snapshot["menu"] as? [String: Any]
        let rawCandidates = menu?["candidates"] as? [[String: Any]] ?? []
        if rawCandidates.isEmpty {
            candidatePanel.hide()
            return
        }
        let items = rawCandidates.map { raw -> CandidateItem in
            CandidateItem(
                label: raw["label"] as? String ?? "",
                text: raw["text"] as? String ?? "",
                comment: raw["comment"] as? String ?? ""
            )
        }
        let caretRect = client.firstRect(
            forCharacterRange: NSRange(location: 0, length: 0),
            actualRange: nil
        )
        let rect = caretRect.width > 0 || caretRect.height > 0 ? caretRect : NSRect(x: NSEvent.mouseLocation.x, y: NSEvent.mouseLocation.y, width: 1, height: 18)
        candidatePanel.show(items: items, caretRect: rect)
    }

    private func refreshState() {
        guard let client = activeClient else { return }
        guard let snapshot = engine.request(["op": "get_state"]), (snapshot["kind"] as? String) == "state" else {
            return
        }
        applySnapshot(snapshot, client: client, showCandidates: false)
    }

    private func refreshMenuModel() {
        if let model = engine.request(["op": "get_menu"]), (model["kind"] as? String) == "menu" {
            menuModel = model
        }
    }

    private func selectCandidate(_ index: Int) {
        guard let client = activeClient else { return }
        guard let response = engine.request(["op": "select_candidate", "on_page": index]) else { return }
        _ = applyKeyOutcome(response, client: client)
    }

    private func showStatusPanel(at anchor: NSPoint) {
        refreshMenuModel()
        guard let model = menuModel else { return }
        let entries = buildStatusEntries(model)
                let title = model["title"] as? String ?? "「Imee 状态面板」"
        statusPanel.show(title: title, entries: entries, anchor: anchor)
        statusVisible = true
        candidatePanel.hide()
    }

    private func hideStatusPanel() {
        statusVisible = false
        statusPanel.hide()
        if let client = activeClient, let snapshot = lastSnapshot {
            applySnapshot(snapshot, client: client, showCandidates: false)
        }
    }

    private func buildStatusEntries(_ model: [String: Any]) -> [StatusEntry] {
        var entries: [StatusEntry] = []
        let schemas = model["schemas"] as? [[String: Any]] ?? []
        for schema in schemas {
            let id = schema["id"] as? String ?? ""
            let name = schema["name"] as? String ?? id
            let active = schema["active"] as? Bool ?? false
            let title = "\(name)  \(id)"
            entries.append(StatusEntry(title: title, active: active) { [weak self] in
                self?.selectSchema(id)
            })
        }
        let switches = model["switches"] as? [[String: Any]] ?? []
        for (index, sw) in switches.enumerated() {
            let labels = sw["labels"] as? [String] ?? []
            let activeIndex = sw["active"] as? Int ?? 0
            let activeLabel = labels.indices.contains(activeIndex) ? labels[activeIndex] : ""
            let name = sw["name"] as? String ?? (sw["options"] as? [String])?.joined(separator: "|") ?? ""
            let title = "\(name): \(labels.joined(separator: " / "))"
            _ = activeLabel
            entries.append(StatusEntry(title: title, active: activeIndex > 0) { [weak self] in
                self?.cycleSwitch(index)
            })
        }
        return entries
    }

    private func selectSchema(_ id: String) {
        _ = engine.request([
            "op": "menu_action",
            "action": ["kind": "select_schema", "id": id],
        ])
        refreshMenuModel()
        if let client = activeClient {
            refreshState()
            applySnapshot(lastSnapshot ?? [:], client: client, showCandidates: false)
        }
        let anchor = NSEvent.mouseLocation
        showStatusPanel(at: anchor)
    }

    private func cycleSwitch(_ index: Int) {
        _ = engine.request([
            "op": "menu_action",
            "action": ["kind": "cycle_switch", "index": index],
        ])
        refreshMenuModel()
        showStatusPanel(at: NSEvent.mouseLocation)
    }

    // MARK: - Key mapping

    private func rimeKey(from event: NSEvent) -> (Int, Int)? {
        let flags = event.modifierFlags.intersection(.deviceIndependentFlagsMask)
        var mask = 0
        if flags.contains(.shift) { mask |= MASK_SHIFT }
        if flags.contains(.capsLock) { mask |= MASK_LOCK }
        if flags.contains(.control) { mask |= MASK_CONTROL }
        if flags.contains(.option) { mask |= MASK_ALT }
        switch event.keyCode {
        case 0x33: return (0xFF08, mask) // Backspace
        case 0x30: return (0xFF09, mask) // Tab
        case 0x24, 0x4C: return (0xFF0D, mask) // Return / keypad enter
        case 0x35: return (0xFF1B, mask) // Escape
        case 0x31: return (0x20, mask) // Space
        case 0x7B: return (0xFF51, mask) // Left
        case 0x7C: return (0xFF53, mask) // Right
        case 0x7D: return (0xFF54, mask) // Down
        case 0x7E: return (0xFF52, mask) // Up
        case 0x73: return (0xFF50, mask) // Home
        case 0x77: return (0xFF57, mask) // End
        case 0x74: return (0xFF55, mask) // Page Up
        case 0x79: return (0xFF56, mask) // Page Down
        case 0x75: return (0xFFFF, mask) // Forward Delete
        case 0x39: return (0xFFE5, mask) // Caps Lock
        case 0x7A: return (0xFFBE, mask) // F1
        case 0x78: return (0xFFBF, mask) // F2
        case 0x63: return (0xFFC0, mask) // F3
        case 0x76: return (0xFFC1, mask) // F4
        case 0x60: return (0xFFC2, mask) // F5
        case 0x61: return (0xFFC3, mask) // F6
        case 0x62: return (0xFFC4, mask) // F7
        case 0x64: return (0xFFC5, mask) // F8
        case 0x65: return (0xFFC6, mask) // F9
        case 0x6D: return (0xFFC7, mask) // F10
        case 0x67: return (0xFFC8, mask) // F11
        case 0x6F: return (0xFFC9, mask) // F12
        default: break
        }
        guard let chars = event.charactersIgnoringModifiers, let scalar = chars.unicodeScalars.first else {
            return nil
        }
        // Keep letters ASCII and stable; Shift is represented by the modifier mask.
        if scalar.value >= 65 && scalar.value <= 90 {
            return (Int(scalar.value + 32), mask)
        }
        return (Int(scalar.value), mask)
    }

    private func matchesMenuHotkey(_ key: (Int, Int)) -> Bool {
        let raw = (menuModel?["hotkey"] as? String) ?? "Control+grave"
        let parsed = parseMenuHotkey(raw)
        let mask = key.1
        let ctrl = (mask & MASK_CONTROL) != 0
        let alt = (mask & MASK_ALT) != 0
        let shift = (mask & MASK_SHIFT) != 0
        if parsed.ctrl != ctrl || parsed.alt != alt || parsed.shift != shift {
            return false
        }
        return normalizeKey(parsed.keycode) == normalizeKey(key.0)
    }

    private func normalizeKey(_ code: Int) -> Int {
        if code >= 65 && code <= 90 { return code + 32 }
        return code
    }

    private func parseMenuHotkey(_ text: String) -> (keycode: Int, ctrl: Bool, alt: Bool, shift: Bool) {
        var ctrl = false, alt = false, shift = false
        var keycode: Int? = nil
        for part in text.split(separator: "+") {
            let token = part.trimmingCharacters(in: .whitespaces).lowercased()
            if token == "ctrl" || token == "control" { ctrl = true; continue }
            if token == "alt" { alt = true; continue }
            if token == "shift" { shift = true; continue }
            if token == "win" || token == "windows" || token == "meta" || token == "super" { return (0, false, false, false) }
            if keycode == nil {
                switch token {
                case "grave", "backtick", "`": keycode = 0x60
                case "space": keycode = 0x20
                case "minus": keycode = 0x2D
                case "equal": keycode = 0x3D
                default:
                    if token.count == 1, let scalar = token.unicodeScalars.first, scalar.isASCII {
                        keycode = Int(scalar.value)
                    } else if token.hasPrefix("f"), let n = Int(token.dropFirst()), (1...24).contains(n) {
                        keycode = 0xFFBE + n - 1
                    }
                }
            }
        }
        return (keycode ?? 0, ctrl, alt, shift)
    }
}
