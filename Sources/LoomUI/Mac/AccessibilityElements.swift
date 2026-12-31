import AppKit
import CLoomBridge
import LoomBridge
import LoomCore

private extension LoomSpokenItem {
    func perform(in session: LoomRustSession, _ index: Int, named: Bool = false, part: UInt32 = 0) -> Bool {
        session.access(page, revision: revision, part: part, command: named ? 15 : 16,
                       arguments: [.int(Int(truncatingIfNeeded: identity)), .bool(sensitive), .int(index)])
    }

    func perform(in view: LoomView, _ index: Int, named: Bool = false, part: UInt32 = 0) -> Bool {
        guard view.ownsSpoken(self), let session = view.runtime.pageSession, perform(in: session, index, named: named, part: part) else { return false }
        view.updateNow(); view.refreshAccessibilityGroupsIfNeeded()
        return true
    }
}

extension LoomMacPageView {
    fileprivate var spokenSurface: LoomSpokenSurface { .init(bounds: .init(visibleRect), shown: 0, slide: .max) }

    private func spoken(at point: CGPoint?) -> [LoomAccessibilityElement] {
        guard !isHiddenOrHasHiddenAncestor, let page = session.handle?.id else { return [] }
        let shown = LoomRustPacket(.list([])).bytes
        guard let data = try? loom_access_tree(page, false, spokenSurface, Double(point?.x ?? .nan), Double(point?.y ?? .nan), .max, [], 0, shown, shown.count).bytes() else { return [] }
        var reader = LoomRustReader(data)
        guard let count = reader.count(), let hit = reader.count(), let revision = reader.integer(8) else { return [] }
        let recital = LoomRecital()
        var nodes: [LoomAccessibilityElement] = [], roots: [LoomAccessibilityElement] = []
        for _ in 0..<count {
            guard let (_, parent, info, item, _, links) = LoomSpokenItem.read(&reader, page, revision, false, recital) else { return [] }
            let child = LoomAccessibilityElement()
            (child.direct, child.rustInfo, child.rustItem) = (self, info, item)
            if !links.isEmpty {
                child.groupChildren = links.enumerated().map { index, link in
                    let part = LoomAccessibilityElement()
                    part.direct = self
                    part.link = link
                    part.rustItem = item
                    part.rustInfo = LoomAccessibilityInfo(role: .link, label: link.text, enabled: info.enabled)
                    part.spokenLink = (item, UInt32(index + 1))
                    part.setAccessibilityParent(child)
                    return part
                }
            }
            if nodes.indices.contains(parent) {
                child.setAccessibilityParent(nodes[parent])
                if nodes[parent].groupChildren == nil { nodes[parent].groupChildren = [] }
                nodes[parent].groupChildren?.append(child)
            } else {
                child.setAccessibilityParent(self)
                roots.append(child)
            }
            nodes.append(child)
        }
        guard reader.isAtEnd else { return [] }
        if point != nil { return nodes.indices.contains(hit) ? [nodes[hit]] : [] }
        return roots
    }

    package override func isAccessibilityElement() -> Bool { false }
    private func withHostFields(_ nodes: [Any]) -> [Any] {
        nodes.flatMap { node -> [Any] in
            guard let element = node as? LoomAccessibilityElement else { return [node] }
            if let item = element.rustItem, element.link == nil, let field = hostField(item.identity) { return NSAccessibility.unignoredChildren(from: [field.view]) }
            element.groupChildren = element.groupChildren.map(withHostFields)
            return [element]
        }
    }

    package override func accessibilityChildren() -> [Any]? { withHostFields(spoken(at: nil)) }
    package override func accessibilityHitTest(_ point: NSPoint) -> Any? {
        guard let window, let node = spoken(at: convert(window.convertPoint(fromScreen: point), from: nil)).first else { return nil }
        if let item = node.rustItem, let field = hostField(item.identity) { return field.view.accessibilityHitTest(point) }
        return (node.groupChildren as? [LoomAccessibilityElement])?.first { $0.spokenLink != nil && $0.hitTestFrame().contains(point) } ?? node
    }
}

final class LoomSegmentAccessibilityItem: NSAccessibilityElement {
    let id: String
    weak var view: LoomView?, element: Element?

    init(id: String) { self.id = id; super.init() }

    var rust: (item: LoomSpokenItem, slot: Int, segment: LoomSpokenSegment)?
    private var tab: LoomSpokenSegment {
        guard let rust, let view, view.rustPage?.ownsSpoken(rust.item) == true, view.isCurrent(rust.item) else { return .init() }
        return rust.segment
    }
    override func isAccessibilityElement() -> Bool { tab.present }
    override func accessibilityRole() -> NSAccessibility.Role? { .radioButton }
    override func accessibilityLabel() -> String? { rust == nil ? nil : id }
    override func isAccessibilityEnabled() -> Bool { tab.press }
    override func isAccessibilitySelected() -> Bool { tab.selected }
    override func accessibilityValue() -> Any? { rust == nil ? nil : NSNumber(value: isAccessibilitySelected()) }
    override func accessibilityFrame() -> NSRect {
        guard rust != nil, let view, let window = view.window else { return .zero }
        view.refreshAccessibilityGroupsIfNeeded()
        let r = tab.frame
        guard let rust, r.width > 0 && r.height > 0, let base = view.rustPage?.spokenRect(rust.item, clipped: false) else { return .zero }
        return window.convertToScreen(view.convert(r.offsetBy(dx: base.minX, dy: base.minY), to: nil))
    }
    override func accessibilityPerformPress() -> Bool {
        view?.refreshAccessibilityGroupsIfNeeded()
        guard let view, element != nil, let rust, tab.press else { return false }
        return rust.item.perform(in: view, 0, part: UInt32(rust.slot))
    }
    override func accessibilityPerformShowMenu() -> Bool {
        view?.refreshAccessibilityGroupsIfNeeded()
        let rights = tab
        guard let view, let element, let rust, rights.press && rights.menu else { return false }
        return view.openSegmentMenu(element, index: rust.slot)
    }
}

final class LoomAccessibilityElement: NSAccessibilityElement {
    weak var direct: LoomMacPageView?
    weak var view: LoomView?, element: Element?
    var rustInfo: LoomAccessibilityInfo?, rustItem: LoomSpokenItem?
    typealias Link = (text: String, target: String, range: NSRange)
    var link: Link?, spokenLink: (item: LoomSpokenItem, part: UInt32)?
    var textAction: (index: Int, id: String, label: String)? {
        didSet { if let textAction { link = (textAction.label, "", NSRange(location: NSNotFound, length: 0)) } }
    }
    var hostLink: HostTextIdentity?, groupChildren: [Any]?, spokenFocus = false
    var scrollArea = false
    private var rowProxyPolicyID: String?
    private weak var rowProxyModel: AnyObject?
    var hasRowProxyModel: Bool { rowProxyPolicyID != nil }
    private(set) var isVirtualRowProxy = false

    func adopted(by view: LoomView, _ element: Element, parent: AnyObject, link: Link? = nil, host: HostTextIdentity? = nil) -> LoomAccessibilityElement {
        (self.view, self.element, self.link, hostLink) = (view, element, link, host)
        if (accessibilityParent() as AnyObject?) !== parent { setAccessibilityParent(parent) }
        return self
    }

    func silence() { (view, element, rustInfo, rustItem, groupChildren, scrollArea) = (nil, nil, nil, nil, nil, false) }

    func bindRowProxyModel(_ model: AnyObject, id: String, virtual: Bool) { (rowProxyPolicyID, rowProxyModel, isVirtualRowProxy) = (id, model, virtual) }

    func matchesRowProxyModel(_ model: AnyObject, id: String) -> Bool { rowProxyPolicyID == id && rowProxyModel === model }

    private var isCurrentRowProxyModel: Bool {
        guard let id = rowProxyPolicyID else { return true }
        guard let view, view.trust == .app, let policy = view.accessibilityRowProxyPolicy?(), let model = policy.model else { return false }
        return policy.id == id && matchesRowProxyModel(model, id: id)
    }

    private func isCurrentLink(_ element: Element) -> Bool {
        if let item = spokenLink?.item { return view?.rustPage?.ownsSpoken(item) == true && (accessibilityParent() as? LoomAccessibilityElement)?.rustItem?.revision == item.revision }
        return hostLink.map { (element.textLayout as? TextBox)?.key.host == $0 } ?? true
    }

    private var info: LoomAccessibilityInfo? {
        if let direct { return direct.session.handle?.id == rustItem?.page ? rustInfo : nil }
        guard isCurrentRowProxyModel, let view = view, let element = element, isCurrentLink(element) else { return nil }
        if rustInfo != nil {
            view.refreshAccessibilityGroupsIfNeeded()
            return view.accessibilityElements[ObjectIdentifier(element)] === self ? rustInfo : nil
        }
        if let label = textAction?.label ?? link?.text { return LoomAccessibilityInfo(role: .link, label: label, enabled: !element.style.disabled) }
        return nil
    }

    override func accessibilityRole() -> NSAccessibility.Role? {
        if scrollArea { return .scrollArea }
        guard let info else { return .unknown }
        return element?.style.accessibilityRole == "menu" ? .menu : info.role.native
    }
    override func accessibilityLabel() -> String? {
        if scrollArea { return (rustInfo?.label ?? element?.style.accessibilityLabel).flatMap { $0.isEmpty ? nil : $0 } }
        let label = info?.label
        if element?.style.accessibilityRole == "staticTextValue", label?.isEmpty == true { return nil }
        return label
    }
    override func accessibilityValue() -> Any? {
        if scrollArea, let element { return NSNumber(value: element.scrolledFraction) }
        let value = info?.value
        guard let view, let element else { return value?.native }
        return view.valueWhileBusy(value, of: element, loading: LoomView.busyLoadingText)?.native
    }
    override func accessibilitySubrole() -> NSAccessibility.Subrole? { element?.kind == .searchField ? .searchField : super.accessibilitySubrole() }
    override func accessibilityHelp() -> String? { info?.help }
    override func isAccessibilityEnabled() -> Bool { info?.enabled ?? false }

    private var spokenRights: LoomSpokenRights? {
        rustItem.map { direct?.session.handle?.id == $0.page || view?.isCurrent($0) == true ? $0.rights : .init() }
    }

    override func isAccessibilitySelected() -> Bool {
        if let spokenRights { return spokenRights.selected ?? super.isAccessibilitySelected() }
        return isCurrentRowProxyModel && (element?.style.accessibilitySelected ?? super.isAccessibilitySelected())
    }

    private var mountedRowProxy: Bool? {
        guard isCurrentRowProxyModel else { return false }
        guard link == nil, let view, let element, view.wantsAccessibilityRowProxy(element) else { return nil }
        guard let rustItem, view.rustPage?.isLive == true else { return view.isMountedAccessibilityRowProxy(element) }
        return view.window != nil && !view.isHiddenOrHasHiddenAncestor && (hasRowProxyModel || view.accessibilityElements[ObjectIdentifier(element)] === self)
            && view.rustPage?.spokenRect(rustItem, clipped: false) != nil
    }

    private var isDetachedVisibleRowProxy: Bool {
        guard hasRowProxyModel, !isVirtualRowProxy, mountedRowProxy == true, let view, let element else { return false }
        return view.isOffscreenAccessibilityRowProxy(element)
    }

    override func accessibilityFrame() -> NSRect { frame(forHit: false) }
    func hitTestFrame() -> NSRect { frame(forHit: true) }

    private func frame(forHit hit: Bool) -> NSRect {
        if let direct, let item = rustItem, let window = direct.window, direct.session.handle?.id == item.page {
            var part: CGRect?
            if let link {
                guard var reply = direct.session.handle?.observe([.string("linkFrame"), .int(Int(truncatingIfNeeded: item.revision)),
                    .int(Int(item.instance)), .int(link.range.location), .int(NSMaxRange(link.range))]),
                      let box = reply.rect(), !box.isEmpty else { return .zero }
                part = box
            } else {
                guard var reply = direct.session.handle?.observe([.string("revision")]), reply.integer(8) == item.revision else { return .zero }
            }
            guard let r = item.rect(clipped: hit || !item.rights.unclipped, in: direct.visibleRect, part: part) else { return .zero }
            return window.convertToScreen(direct.convert(r, to: nil))
        }
        let proxy = mountedRowProxy
        guard proxy != false, let view, let element, isCurrentLink(element) else { return .zero }
        let parent = accessibilityParent() as? LoomAccessibilityElement
        if !hit && (isDetachedVisibleRowProxy || parent?.isDetachedVisibleRowProxy == true) { return CGRect(origin: .zero, size: view.rect(of: element).size) }
        if !hit && (rustItem != nil || parent?.rustItem != nil) { view.refreshAccessibilityGroupsIfNeeded() }
        guard self.view != nil, let page = view.rustPage, page.isLive, let item = rustItem ?? spokenLink?.item ?? parent?.rustItem else { return .zero }
        let isPart = rustItem == nil && (spokenLink == nil || view.usesAccessibilityLinkFrames)
        let part = isPart ? linkRect(in: view, element: element) : nil
        if part?.isEmpty == true { return .zero }
        let unclipped = isPart ? element.style.accessibilityUnclippedFrame : spokenRights?.unclipped == true
        return page.spokenBounds(item, clipped: hit || proxy != true && (view.trust != .app || !unclipped), part: part)
    }

    private func linkRect(in view: LoomView, element: Element) -> CGRect? {
        if let textAction { return view.textActionRect(element, index: textAction.index) }
        guard view.usesAccessibilityLinkFrames, let box = view.textBox(element),
              let range = link?.range ?? (rustItem?.rights.link == true ? box.links.first?.range : nil) else { return nil }
        return view.elementRect(box.rects(for: [range]).reduce(CGRect.null) { $0.union($1) }, box: box, in: element)
    }

    override func accessibilityChildren() -> [Any]? {
        if direct != nil || scrollArea || isDetachedVisibleRowProxy { return groupChildren }
        guard !isVirtualRowProxy, mountedRowProxy != false, link == nil, let view, let element else { return nil }
        view.refreshAccessibilityGroupsIfNeeded()
        return view.accessibilityElements[ObjectIdentifier(element)] === self ? groupChildren : []
    }

    override func setAccessibilityFocused(_ focused: Bool) {
        let rowProxy = mountedRowProxy
        guard rowProxy != false else { return }
        super.setAccessibilityFocused(focused)
        guard focused, !isDetachedVisibleRowProxy, let view = view, let element = element else { return }
        let rights = spokenRights
        if rights?.focus ?? (element.kind == .textField || element.kind.isFieldInput), view.materialize(element) != nil || view.textField(for: element)?.isEnabled == true { return view.focus(element) }
        if rowProxy == true { _ = view.prepareAccessibilityRowAction(element) }
        else if rights?.reveal != false { view.reveal(element) }
    }

    override func setAccessibilityValue(_ value: Any?) {
        guard isAccessibilitySelectorAllowed(#selector(setAccessibilityValue(_:))), let view, let element else { return super.setAccessibilityValue(value) }
        view.focus(element)
        (view.nativeControl(for: element) as? LoomLineFieldControl)?.input.setAccessibilityValue((value as? NSAttributedString)?.string ?? value as? String ?? "")
    }

    private var isActionlessGroupRowProxy: Bool {
        guard hasRowProxyModel, mountedRowProxy == true, let view, let element, element.style.accessibilityRole == "groupWithChildren" else { return false }
        return !view.isInteractive(element) && view.accessibilityPressAction(for: element) == nil
            && element.menuOwner == nil && rustItem?.rights.link != true
    }

    override func accessibilityPerformPress() -> Bool {
        if let direct { return rustItem?.perform(in: direct.session, 0, part: spokenLink?.part ?? 0) == true }
        guard let view, let element, mountedRowProxy != false, rustItem != nil || (!view.isBusy(element) && isCurrentLink(element)) else { return false }
        if isActionlessGroupRowProxy { _ = accessibilityPerformShowMenu(); return false }
        let route = spokenRights?.press ?? (link != nil && !element.style.disabled ? 2 : 0)
        if route == 0 { return false }
        if let textAction { return view.performAccessibilityTextAction("tap", element: element, index: textAction.index, id: textAction.id) }
        if let spokenLink { return spokenLink.item.perform(in: view, 0, part: spokenLink.part) }
        if let target = link?.target { view.openLink(element, target); return true }
        if route != 5 { return rustItem?.perform(in: view, 0) == true }
        if view.materialize(element) != nil || view.textField(for: element) != nil { view.focus(element) }
        else { view.activate(element) }
        return true
    }

    override func accessibilityPerformCancel() -> Bool {
        guard mountedRowProxy != false, link == nil, let view, let element, view.takesAccessibilityCancel(element) else { return false }
        return view.handleTaking("key", [.string("escape"), LoomView.keyModifiers([]), .bool(false)])
    }

    override func accessibilityPerformIncrement() -> Bool { adjust(up: true) }
    override func accessibilityPerformDecrement() -> Bool { adjust(up: false) }

    private func adjust(up: Bool) -> Bool {
        if let direct { return rustItem?.perform(in: direct.session, up ? 2 : 3) == true }
        guard let view, mountedRowProxy != false, link == nil, rustItem?.perform(in: view, up ? 2 : 3) == true else { return false }
        NSAccessibility.post(element: self, notification: .valueChanged)
        return true
    }

    override func accessibilityPerformShowMenu() -> Bool {
        guard mountedRowProxy != false, let view = view, let element = element else { return false }
        if isActionlessGroupRowProxy { return isVirtualRowProxy ? view.rustPage?.reveal(element.style.id, nil, "", false, false) == true : !isDetachedVisibleRowProxy }
        if let spokenRights, !spokenRights.menu { return false }
        if let textAction { return view.performAccessibilityTextAction("menu", element: element, index: textAction.index, id: textAction.id) }
        return view.openMenuForAccessibility(element, frame: rustItem.flatMap { view.rustPage?.spokenRect($0, clipped: false) })
    }

    private static let scrollToVisibleAction = NSAccessibility.Action(rawValue: "AXScrollToVisible")
    private static let pageUpAction = NSAccessibility.Action(rawValue: "AXScrollUpByPage")
    private static let pageDownAction = NSAccessibility.Action(rawValue: "AXScrollDownByPage")
    private static let pageLeftAction = NSAccessibility.Action(rawValue: "AXScrollLeftByPage")
    private static let pageRightAction = NSAccessibility.Action(rawValue: "AXScrollRightByPage")

    private var exposesRowProxyActions: Bool {
        guard mountedRowProxy != false, link == nil, let view = view, let element = element else { return false }
        return hasRowProxyModel ? isVirtualRowProxy : view.isOffscreenAccessibilityRowProxy(element)
    }

    override func responds(to selector: Selector!) -> Bool {
        if selector == #selector(accessibilityActionNames) || selector == #selector(accessibilityPerformAction(_:)) { return scrollArea || exposesRowProxyActions }
        return super.responds(to: selector)
    }

    override func accessibilityActionNames() -> [NSAccessibility.Action] {
        if scrollArea { return element?.kind == .hscroll ? [Self.pageLeftAction, Self.pageRightAction] : [Self.pageUpAction, Self.pageDownAction] }
        guard exposesRowProxyActions else { return [] }
        var actions: [NSAccessibility.Action] = []
        if isAccessibilitySelectorAllowed(#selector(accessibilityPerformPress)) { actions.append(.press) }
        if isAccessibilitySelectorAllowed(#selector(accessibilityPerformShowMenu)) { actions.append(.showMenu) }
        actions.append(Self.scrollToVisibleAction)
        return actions
    }

    override func accessibilityPerformAction(_ action: NSAccessibility.Action) {
        if scrollArea, let view, let element {
            let pages: [NSAccessibility.Action: LoomScrollPage] = [Self.pageLeftAction: .left, Self.pageRightAction: .right, Self.pageUpAction: .up, Self.pageDownAction: .down]
            if let offset = pages[action].flatMap({ element.scrollOffset(turning: $0) }) { view.scrollAxis(element, to: offset, animated: true) }
            return
        }
        guard exposesRowProxyActions, let view = view, let element = element else { return }
        switch action {
        case Self.scrollToVisibleAction: view.reveal(element, allScrollAncestors: true)
        case .press: _ = accessibilityPerformPress()
        case .showMenu: _ = accessibilityPerformShowMenu()
        default: break
        }
    }

    override func accessibilityCustomActions() -> [NSAccessibilityCustomAction]? {
        guard mountedRowProxy != false, link == nil, let view, let element else { return nil }
        if rustItem != nil { view.refreshAccessibilityGroupsIfNeeded() }
        guard self.view != nil else { return nil }
        guard let item = rustItem, view.ownsSpoken(item), view.isCurrent(item), !item.commands.isEmpty else { return nil }
        return item.commands.enumerated().map { index, command in
            let title = command.kind == 5 || command.kind == 6 ? view.localizedAction("VoiceOver.Common." + command.name, command.name) : command.name
            return LoomAccessibilityAction(name: title) { [weak self, weak view, weak element] in
                guard let view, let element, self?.element === element, self?.mountedRowProxy != false, !view.isBusy(element),
                      self?.rustItem?.identity == item.identity, item.perform(in: view, index, named: true) else { return false }
                if command.kind == 1 || command.kind == 2 { view.postLayoutChange() }
                return true
            }.appKitAction
        }
    }

    override func isAccessibilitySelectorAllowed(_ selector: Selector) -> Bool {
        if direct != nil {
            switch selector {
            case #selector(accessibilityPerformIncrement), #selector(accessibilityPerformDecrement): return spokenRights?.adjust == true
            case #selector(accessibilityPerformPress): return spokenLink != nil || (spokenRights?.press ?? 0) != 0
            case #selector(accessibilityPerformShowMenu), #selector(accessibilityPerformCancel): return false
            default: return super.isAccessibilitySelectorAllowed(selector)
            }
        }
        guard mountedRowProxy != false, let view = view, let element = element else { return false }
        switch selector {
        case #selector(accessibilityActionNames), #selector(accessibilityPerformAction(_:)): return scrollArea || exposesRowProxyActions
        case #selector(accessibilityPerformCancel): return link == nil && view.takesAccessibilityCancel(element)
        case #selector(accessibilityPerformShowMenu): return isActionlessGroupRowProxy || (spokenRights?.menu ?? (link == nil && element.menuOwner != nil))
        case #selector(accessibilityPerformIncrement), #selector(accessibilityPerformDecrement):
            return spokenRights?.adjust ?? false
        case #selector(accessibilityPerformPress):
            guard isCurrentLink(element) else { return false }
            return isActionlessGroupRowProxy || (spokenRights.map { $0.press != 0 } ?? (link != nil && !element.style.disabled))
        case #selector(setAccessibilityValue(_:)) where element.kind == .searchField: return isAccessibilityEnabled()
        default: return super.isAccessibilitySelectorAllowed(selector)
        }
    }
}

extension LoomAccessibilityRole {
    private static let nativeRoles: [NSAccessibility.Role] = [
        .button, .checkBox, .radioButton, .checkBox, .staticText, .link, .image, .slider,
        .levelIndicator, .progressIndicator, .group, .row, .menuItem, .tabGroup, .textField, .radioGroup,
        .scrollBar, .textField, .group, .group, .scrollArea
    ]
    var native: NSAccessibility.Role { Self.nativeRoles[Int(rawValue)] }
}

extension LoomAccessibilityValue {
    var native: Any {
        switch self {
        case let .text(text): return text
        case let .number(number): return NSNumber(value: number)
        case let .state(isOn): return NSNumber(value: isOn ? 1 : 0)
        }
    }
}

extension LoomView {
    var readsSensitive: Bool { NSWorkspace.shared.isVoiceOverEnabled }

    func ownsSpoken(_ item: LoomSpokenItem) -> Bool { item.page == runtime.pageSession?.handle?.id && (!item.sensitive || readsSensitive) }

    func isCurrent(_ item: LoomSpokenItem) -> Bool {
        guard item.page == runtime.pageSession?.handle?.id, var reply = runtime.pageSession?.request([.string("revision")], observing: true) else { return false }
        return reply.integer(8) == item.revision
    }

    func takesAccessibilityCancel(_ e: Element) -> Bool {
        routesKeys && sequence(first: e, next: \.parent).contains { $0.style.accessibilityRole == "menu" }
    }

    public override func accessibilityChildren() -> [Any]? { if let hostAccessibilityChildren { return hostAccessibilityChildren(defaultAccessibilityChildren) }; return defaultAccessibilityChildren() }
    private func defaultAccessibilityChildren() -> [Any]? {
        if usesAppKitAccessibility || documentTextInput != nil { return super.accessibilityChildren() }
        if let list = activeHostedAccessibilityList { return list.rows() + NSAccessibility.unignoredChildren(from: list.supplementaryViews()) }
        return spokenChildren()
    }
    public override func accessibilityRole() -> NSAccessibility.Role? { documentTextInput != nil ? .textArea : (activeHostedAccessibilityList == nil ? super.accessibilityRole() : .list) }
    public override func accessibilityRows() -> [Any]? { activeHostedAccessibilityList.map { $0.rows().compactMap { $0 as? NSAccessibilityRow } } ?? super.accessibilityRows() }
    public override func accessibilityVisibleRows() -> [Any]? { activeHostedAccessibilityList == nil ? super.accessibilityVisibleRows() : accessibilityRows() }
    public override func accessibilitySelectedRows() -> [Any]? { activeHostedAccessibilityList == nil ? super.accessibilitySelectedRows() : [] }
    public override func accessibilityParent() -> Any? { if let hostAccessibilityParent { return hostAccessibilityParent(defaultAccessibilityParent) }; return defaultAccessibilityParent() }
    private func defaultAccessibilityParent() -> Any? {
        if documentTextInput != nil { return window != nil ? superview.flatMap { NSAccessibility.unignoredAncestor(of: $0) } : nil }
        return hostedListHidesAccessibilityParent ? nil : super.accessibilityParent()
    }
    private var currentAccessibilityGroupContext: LoomAccessibilityGroupContext {
        let slide = rustPage?.scrollSlide
        return .init(voiceOver: readsSensitive, segmentParent: segmentAccessibilityParent.map(ObjectIdentifier.init), focus: rustPage?.tabFocus, slide: slide?.scroll, shown: CGFloat(slide?.distance ?? 0))
    }
    func refreshAccessibilityGroupsIfNeeded() {
        if runtime.pageSession?.dirty == true { rustPage?.sync(.update); rustPage?.flushPendingSync() }
        if accessibilityRowProxyPolicy != nil || accessibilityGroupContext != currentAccessibilityGroupContext { _ = spokenChildren() }
    }

    private func ownParts(of e: Element) -> [Any] {
        switch e.renderObject {
        case let picker as TimePickerLayer: picker.view = self; return [picker.accessibilityGroup]
        case let entry as KeyEntryLayer: entry.view = self; return [entry.accessibilityEntry]
        case let field as CodeFieldLayer: field.view = self; return [field.accessibilityGroup]
        default: break
        }
        switch natives[ObjectIdentifier(e)] {
        case let tokens as LoomLineFieldControl: return tokens.accessibilityChildren()
        default: return []
        }
    }
    private func spokenPart(of parts: [Any], at point: NSPoint) -> Any? {
        for part in parts.reversed() {
            if let native = part as? NSView {
                if native.accessibilityFrame().contains(point) { return native.accessibilityHitTest(point) ?? native }
            } else if let element = part as? NSAccessibilityElement, element.accessibilityFrame().contains(point) {
                if let group = element as? LoomFieldGroupAccessibility { return group.accessibilityHitTest(point) }
                return element
            }
        }
        return nil
    }
    private func spokenProxy(_ model: AnyObject, id: String, virtual: Bool) -> LoomAccessibilityElement {
        let old = virtual ? heldVirtualAccessibilityRowProxy : heldVisibleAccessibilityRowProxy
        if let old, old.matchesRowProxyModel(model, id: id) { return old }
        let ax = LoomAccessibilityElement(); ax.bindRowProxyModel(model, id: id, virtual: virtual)
        if virtual { heldVirtualAccessibilityRowProxy = ax } else { heldVisibleAccessibilityRowProxy = ax }
        return ax
    }
    private func spokenChildren(at point: CGPoint? = nil) -> [Any] {
        guard window != nil else { return [] }
        let sensitive = readsSensitive
        guard let tree = spokenTree(at: point, sensitive: sensitive) else { return lastSpoken(sensitive, at: point) }
        let live = rustPage?.isLive == true
        var held: [ObjectIdentifier: LoomAccessibilityElement] = [:], roots: [Any] = [], nodes: [LoomAccessibilityElement] = [], cachedTabs: [ObjectIdentifier: [LoomSegmentAccessibilityItem]] = [:]
        var hitTab: LoomSegmentAccessibilityItem?
        func makeTabs(_ tabs: [LoomSpokenSegment], of element: Element, item: LoomSpokenItem, owner: LoomAccessibilityElement) -> [LoomSegmentAccessibilityItem] {
            var pool = owner.element.flatMap { cachedTabs[ObjectIdentifier($0)] } ?? []
            return tabs.enumerated().map { index, segment in
                let tab = pool.firstIndex(where: { $0.id == segment.title }).map { pool.remove(at: $0) } ?? LoomSegmentAccessibilityItem(id: segment.title)
                (tab.view, tab.element, tab.rust) = (self, element, (item, index, segment)); tab.setAccessibilityParent(owner)
                if segment.hit { hitTab = tab }
                return tab
            }
        }
        let policy = trust == .app ? accessibilityRowProxyPolicy?() : nil
        for (element, parent, info, item, tabs, links) in tree.rows {
            let id = ObjectIdentifier(element), ax: LoomAccessibilityElement
            if let policy, policy.id == element.style.id, wantsAccessibilityRowProxy(element) {
                guard policy.includes, let model = policy.model else { nodes.append(LoomAccessibilityElement()); continue }
                ax = spokenProxy(model, id: policy.id, virtual: live ? !item.shown : isOffscreenAccessibilityRowProxy(element))
            } else { ax = accessibilityElements[id].flatMap { $0.element === element && $0.rustInfo != nil && !$0.hasRowProxyModel ? $0 : nil } ?? LoomAccessibilityElement() }
            let previous = ax.groupChildren ?? []
            if let old = ax.groupChildren?.compactMap({ $0 as? LoomSegmentAccessibilityItem }), !old.isEmpty { cachedTabs[id] = old }
            (ax.rustInfo, ax.rustItem, ax.spokenFocus, ax.groupChildren) = (info, item, item.focused, info.role == .tabGroup ? [] : nil)
            let group = nodes.indices.contains(parent) ? nodes[parent] : nil, own = ownParts(of: element), native = own.isEmpty ? nativeView(for: element).flatMap { element.kind == .searchField && $0.isHidden ? nil : $0 } : nil
            if element.kind == .segments, native == nil, let group, group.rustInfo?.role == .tabGroup {
                group.groupChildren = (group.groupChildren ?? []) + makeTabs(tabs, of: element, item: item, owner: group)
            } else {
                if !tabs.isEmpty, native == nil { ax.groupChildren = makeTabs(tabs, of: element, item: item, owner: ax) }
                let host = hostBox(element)
                if !links.isEmpty || element.style.onTextAction != nil || host != nil {
                    let actions = element.style.onTextAction == nil && host == nil ? [] : textActionAccessibilityChildren(of: element, parent: ax)
                    let children = actions + links.enumerated().map { index, link in
                        let slot = actions.count + index
                        let old = previous.indices.contains(slot) ? previous[slot] as? LoomAccessibilityElement : nil
                        let child = old.flatMap { $0.spokenLink?.item.identity == (live ? item.identity : nil) && $0.link?.target == link.target ? $0 : nil } ?? LoomAccessibilityElement()
                        child.spokenLink = live && host == nil ? (item, UInt32(index + 1)) : nil
                        return child.adopted(by: self, element, parent: ax, link: link, host: host?.key.host)
                    }
                    if !children.isEmpty || host == nil { ax.groupChildren = children }
                }
                (held[id], ax.scrollArea) = (ax.adopted(by: self, element, parent: group ?? self), info.role == .scrollArea)
                var parts = own.isEmpty ? [native ?? ax] : own
                if group?.scrollArea != false, element.kind == .segments, element.style.overlapping, let tabs = ax.groupChildren as? [LoomSegmentAccessibilityItem] {
                    for tab in tabs { tab.setAccessibilityParent(segmentAccessibilityParent ?? group ?? self) }
                    parts = tabs
                }
                if let group { group.groupChildren = (group.groupChildren ?? []) + parts } else { roots += parts }
            }
            nodes.append(ax)
        }
        (accessibilityElements, accessibilityGroupContext) = (held, currentAccessibilityGroupContext)
        spokenKept = runtime.pageSession?.handle.map { ($0.id, sensitive, roots) }
        if let hitTab { return [hitTab] }
        if point != nil { return nodes.indices.contains(tree.hit) ? [nodes[tree.hit]] : [] }
        return roots
    }

    func lastSpoken(_ sensitive: Bool, at point: CGPoint?) -> [Any] {
        if let kept = spokenKept, kept.page == runtime.pageSession?.handle?.id, kept.sensitive == sensitive { return point == nil ? kept.roots : [] }
        let held = Array(accessibilityElements.values)
        for part in held.flatMap({ $0.groupChildren ?? [] }) + held as [Any] {
            (part as? LoomSegmentAccessibilityItem)?.rust = nil
            (part as? LoomAccessibilityElement)?.silence()
        }
        (accessibilityElements, spokenKept) = ([:], nil)
        return []
    }

    public override func accessibilityHitTest(_ point: NSPoint) -> Any? {
        if let hostAccessibilityHitTest { return hostAccessibilityHitTest(point) { defaultAccessibilityHitTest(point) } }
        return defaultAccessibilityHitTest(point)
    }
    private func defaultAccessibilityHitTest(_ point: NSPoint) -> Any? {
        if usesAppKitAccessibility || documentTextInput != nil { return super.accessibilityHitTest(point) }
        guard let window else { return self }
        if let list = activeHostedAccessibilityList {
            for view in list.supplementaryViews().reversed() where !view.isHiddenOrHasHiddenAncestor && view.accessibilityFrame().contains(point) {
                if let target = view.accessibilityHitTest(point) as? NSAccessibilityProtocol, target.isAccessibilityElement() { return target }
            }
        }
        let hit = spokenChildren(at: convert(window.convertPoint(fromScreen: point), from: nil)).first
        guard let ax = hit as? LoomAccessibilityElement, let element = ax.element else { return hit ?? accessibilityHitFallback?(point) ?? self }
        let parts = ownParts(of: element)
        if !parts.isEmpty { return spokenPart(of: parts, at: point) ?? accessibilityHitFallback?(point) ?? self }
        if let native = nativeView(for: element) { return native.accessibilityHitTest(point) ?? native }
        guard usesAccessibilityLinkFrames, ax.link == nil, element.kind == .text else { return ax }
        return (ax.accessibilityChildren() as? [LoomAccessibilityElement])?.first { $0.link != nil && $0.hitTestFrame().contains(point) } ?? ax
    }

    var usesAccessibilityLinkFrames: Bool { trust == .app && runtime.document.meta["accessibilityLinkFrames"]?.isTruthy == true }

    public override func accessibilityPerformPress() -> Bool { hostAccessibilityActions[#selector(accessibilityPerformPress)]?() ?? super.accessibilityPerformPress() }
    public override func accessibilityPerformShowMenu() -> Bool { hostAccessibilityActions[#selector(accessibilityPerformShowMenu)]?() ?? super.accessibilityPerformShowMenu() }
    public override func isAccessibilitySelectorAllowed(_ selector: Selector) -> Bool { hostAccessibilityActions[selector] != nil || super.isAccessibilitySelectorAllowed(selector) }

    public override var accessibilityFocusedUIElement: Any? {
        if documentTextInput != nil, window?.firstResponder === self { return self }
        guard let f = focused else { return super.accessibilityFocusedUIElement }
        if let native = nativeView(for: f) { return native }
        if !usesAppKitAccessibility, activeHostedAccessibilityList == nil { refreshAccessibilityGroupsIfNeeded() }
        let spoken = accessibilityElements.values.first { $0.spokenFocus }
            ?? sequence(first: f, next: \.parent).lazy.compactMap { e in self.accessibilityElements[ObjectIdentifier(e)].flatMap { $0.element === e ? $0 : nil } }.first
        return spoken ?? super.accessibilityFocusedUIElement
    }

    public override func isAccessibilityElement() -> Bool { hostAccessibilityIsElement?() ?? (documentTextInput != nil || activeHostedAccessibilityList != nil) }
}

extension LoomView {
    func announceBusyDone() {
        if window?.attachedSheet != nil { return }
        if let key = NSApp.keyWindow, key !== window { return }
        announceBusy(LoomView.busyDoneText)
    }
    func announceBusy(_ text: String) {
        if let busyAnnouncer { busyAnnouncer(text); return }
        guard NSWorkspace.shared.isVoiceOverEnabled else { return }
        NSAccessibility.post(element: window ?? NSApp as Any, notification: .announcementRequested, userInfo: [.announcement: text, .priority: NSAccessibilityPriorityLevel.high.rawValue])
    }
}
