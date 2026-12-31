import CLoomBridge
import CLoomHost
import Foundation
import LoomApp; import LoomCore; import LoomUI
import LoomGeometry

public final class Painter {
    let type: Typesetter
    let images: Images
    var bodies: ElementBodies?
    public var palette: Palette { type.palette }
    public var scale: CGFloat = 1
    var time = 0.0
    var isActive: () -> Bool = { RenderWindows.isActive }
    private var concealed: [Concealed] = []
    var leavesOutProtected = false

    private struct Concealed { weak var element: Element? }

    func conceal(_ e: Element, _ hidden: Bool) {
        concealed.removeAll { $0.element == nil || $0.element === e }
        if hidden {
            concealed.append(Concealed(element: e))
            if !externalGlassPresses.isEmpty {
                externalGlassPresses = externalGlassPresses.filter { $0.value.element.map { !below(e, $0) } == true }
                glassPressesChanged = true
            }
        }
    }
    var concealedElements: [Element] { concealed.compactMap(\.element) }

    func canPressGlass(_ element: Element, in root: Element) -> Bool {
        guard !element.kind.isTransparent, element.kind != .segments, !element.frame.isEmpty else { return false }
        var current = element
        let screen = document.hasScrollPaths ? followed?.runtime.delegate as? Screen : nil
        while true {
            guard !current.style.hidden, screen?.pathOpacity(current) ?? scrollPaths?.shift(of: current, look(current).scrollPath, on: .zero)?.opacity ?? Double(current.style.opacity) > 0,
                  !concealed.contains(where: { $0.element === current }) else { return false }
            if current === root { return true }
            guard let parent = current.parent, parent.children.contains(where: { $0 === current }),
                  parent.hostsChosenAlternative(current) else { return false }
            current = parent
        }
    }

    var themePattern: (image: LoomPixelImage, picture: OwnedDerivedImage, turn: Int)?
    var below: CGFloat = 0
    public var hovered: Element?
    var flights: Flights?
    public var pressed: Element?
    var scrub: (element: Element, fraction: Double)?
    public var presses = PressScales()
    let rowMoves = RowMoves()
    private weak var followed: LoomLayoutSession?
    public var field: Field?
    var selection: TextSelection?
    var selectionInk: ((Element) -> Ink?)?
    var mountEmoji: (([InlineEmoji.Item], Element, CGPoint, Ink?) -> [InlineEmoji.Picture?])?
    var found: [ObjectIdentifier: [FoundMark]] = [:]
    var holdsRaised = false
    private(set) var scrollPlanes: Set<RaisedPlane> = []
    var overMedia: [ObjectIdentifier: Element] = [:]
    var raisedPlane: ((Element) -> RaisedPlane?)?
    var holdsContent = false
    var isStage = false
    var presentedElements: (() -> [Element])?
    var asksFrame: (Double) -> Void = { RenderWindows.current.wake(after: $0) }
    var reusesRows = true
    var reusesChildren = true
    public var watch: DrawingWatch?
    var artworks: [String: UInt32] = [:]
    var toggleDrag: LoomToggleDrag.Session?
    var toggleChoices: [ObjectIdentifier: LoomToggleChoice] = [:]
    let texts = FieldTexts()
    var hoveredChart: Element?
    var chartPointer = CGPoint.zero
    var menu: EditMenu? { didSet { if menu == nil, oldValue?.isReady == true { closingMenu = oldValue } } }
    var closingMenu: EditMenu?
    weak var leftPress: Element?
    var hoverColored: Element?
    var hoverContent: Element?
    let hoverColors: Bool
    let hasCharts: Bool
    let stateContent: Bool
    var scrolled: (element: Element, at: Double)?
    let bar = ScrollBar()
    let swipes: RowSwipes
    let rowPins: RowPins?
    let scrollPaths: ScrollPaths?
    private(set) var wake: Double?
    private var stands: [String: Stand] = [:]
    var reducesMotion = false
    var isFixture = false
    var hostsContent: ((Element) -> Bool)?
    var wall: () -> Double = { Shot.wall }
    let mediaPlayers = MediaPlayers()

    var followsPointer = false
    var nativeControls: Set<NodeKind> = []
    private(set) var turn = 0
    var keyWindow: () -> Bool = { GlassHost.capturing || RenderWindows.current.isActive }
    var externalGlassPresses: [ObjectIdentifier: ExternalGlassPress] = [:]
    var glassPressesChanged = false
    let clock: Clock
    let document: Document

    init(type: Typesetter, images: Images, clock: Clock = Clock(), document: Document) {
        self.document = document
        self.clock = clock
        hoverColors = document.uses(.hoverColor)
        hasCharts = document.nodes.contains { $0.kind == .chart || $0.kind == .pieChart }
        stateContent = document.uses(.hoverImage, .pressImage, .hoverTint, .pressTint)
        swipes = RowSwipes(clock: clock)
        self.type = type
        self.images = images
        rowPins = document.uses(.rowPin) ? RowPins() : nil
        scrollPaths = document.uses(.scrollPath) ? ScrollPaths() : nil
    }

    func resetWake() { wake = nil }

    func again(_ seconds: Double) {
        wake = min(wake ?? seconds, seconds)
    }

    func holdRaised(_ holds: Bool, over scrolls: Set<RaisedPlane> = []) {
        (holdsRaised, scrollPlanes) = (holds, scrolls)
    }

    func plane(of e: Element) -> RaisedPlane? {
        guard e.style.aboveNatives || overMedia[ObjectIdentifier(e)] != nil else { return nil }
        guard let raisedPlane else { return .view }
        return raisedPlane(e).flatMap { $0 == .view || scrollPlanes.contains($0) ? $0 : nil }
    }

    public func look(_ e: Element) -> Look {
        let kept = e.renderObject
        if let known = (kept as? Look), known.stamp == e.styleStamp, known.palette == type.looks {
            return known
        }
        let made = Look(e, type.looks)
        if kept == nil || kept is Look { e.renderObject = made }
        if e.kind == .tokenField { made.fieldContent = (kept as? Look)?.fieldContent }
        return made
    }

    static func pose(_ e: Element, _ bodies: ElementBodies?) -> Affine {
        let turned = e.clickTurnFrame, own = pose(e, in: turned, bodies)
        return turned.origin == e.frame.origin ? own : Affine.translation(Double(e.frame.minX - turned.minX), Double(e.frame.minY - turned.minY)).then(own)
    }

    private static func pose(_ e: Element, in rect: CGRect, _ bodies: ElementBodies?) -> Affine {
        if let placed = bodies?.placement(of: e) { return placed.pose(Turn(e), rect) }
        return Cubes.Face(e)?.pose(rect) ?? Turn(e).pose(rect)
    }

    static func pose(_ e: Element, _ bodies: ElementBodies?, _ paths: ScrollPaths?) -> Affine {
        paths?.placed(e, pose(e, bodies), by: LoomScrollPath(e), in: e.frame) ?? pose(e, bodies)
    }

    static func window(_ e: Element, _ bodies: ElementBodies? = nil, _ paths: ScrollPaths? = nil) -> Affine {
        var pose = pose(e, bodies, paths), child = e
        while let x = child.parent {
            pose = pose.pinned(child, in: x).inside(x, bodies)
            if !x.kind.isTransparent { pose = pose.then(self.pose(x, bodies, paths)) }
            child = x
        }
        return pose
    }

    func pose(_ e: Element) -> Affine { shifted(e, Self.pose(e, bodies), in: e.frame) }

    func layer(_ e: Element) -> Affine {
        let frame = e.layerFrame
        return shifted(e, Self.pose(e, in: frame, bodies), in: frame)
    }

    static func tilt(_ e: Element, _ look: Look, _ bodies: ElementBodies?) -> Homography? {
        let face = Cubes.Face(e)
        guard face != nil || look.hasMatrix || e.style.rotation3D != .null, bodies?.placement(of: e) == nil else { return nil }
        let rect = e.clickTurnFrame
        guard let whole = face.map({ $0.whole(rect) }) ?? Turn(e).whole(rect) else { return nil }
        return Homography(.translation(Double(e.frame.minX - rect.minX), Double(e.frame.minY - rect.minY))).then(whole)
    }

    func inside(_ e: Element, _ look: Look, _ p: CGPoint) -> CGPoint? {
        guard let tilt = Self.tilt(e, look, bodies) else { return pose(e).inverse?.apply(p) }
        let path = scrollPaths?.shift(of: e, look.scrollPath, on: e.layerFrame.offsetBy(dx: -e.frame.minX, dy: -e.frame.minY))
        let shift = swipes.offset(e), drop = rowPins?.shift(of: e) ?? 0, from = path?.move.inverse?.apply(p) ?? p
        guard let flat = tilt.back(Double(from.x), Double(from.y) - Double(drop)), let own = (path?.scaled ?? Affine()).inverse?.apply(flat.x, flat.y) else { return nil }
        return CGPoint(x: own.x - Double(shift), y: own.y)
    }

    func isTilted(_ e: Element) -> Bool {
        sequence(first: e, next: \.parent).contains { !$0.kind.isTransparent && Self.tilt($0, look($0), bodies) != nil }
    }

    func inside(_ p: CGPoint, of e: Element) -> CGPoint? {
        var own = p
        if let parent = e.parent {
            guard let around = inside(p, of: parent), let back = Affine().pinned(e, in: parent).inside(parent, bodies).inverse else { return nil }
            own = back.apply(around)
        }
        return e.kind.isTransparent ? own : inside(e, look(e), own)
    }

    func shifted(_ e: Element, _ pose: Affine, in frame: CGRect) -> Affine {
        let offset = swipes.offset(e), placed = scrollPaths?.placed(e, pose, by: look(e).scrollPath, in: frame) ?? pose
        let own = offset == 0 ? placed : Affine.translation(Double(offset), 0).then(placed)
        return rowPins?.shift(of: e).map { own.then(.translation(0, Double($0))) } ?? own
    }

    func below(_ target: Element?, _ e: Element) -> Bool {
        target.map { e === $0 || e.isDescendant(of: $0) } ?? false
    }


    func follow(_ session: LoomLayoutSession) {
        followed = session
        session.onAnimatedUpdate = { [weak self] update in self?.moveRows(update) }
    }

    private func moveRows(_ update: LoomAnimatedUpdate) {
        let duration = update.curve.delay + update.curve.duration
        if !update.lifted.isEmpty, moveBackdrop != nil { rowMoves.lift(update.lifted, duration: duration) }
        guard !update.fades.isEmpty else { return }
        rowMoves.fade(update.fades, along: update.curve)
    }

    static func inner(_ bounds: CGRect, _ padding: Insets) -> CGRect {
        CGRect(x: bounds.minX + padding.leading, y: bounds.minY + padding.top, width: max(0, bounds.width - padding.horizontal), height: max(0, bounds.height - padding.top - padding.bottom))
    }

    var moveBackdrop: Ink? { palette.ink(followed?.hostRules.moveBackdrop.map(ColorRef.token)) }

    func ink(_ e: Element) -> Ink? {
        let s = e.style
        if s.pathData.isEmpty, pressLook === e, let press = s.pressColor { return palette.ink(press, "highlight") }
        if s.pathData.isEmpty, hoverColored === e, !s.disabled, let hover = s.hoverColor, let ink = palette.ink(hover) { return ink }
        switch e.kind {
        case .circle, .rect: return palette.ink(s.background ?? s.foreground)
        case .textField: return nativeControls.contains(.textField) ? nil : palette.ink(s.background, "surface")
        case .searchField: return palette.ink(s.background, "searchField")
        case .divider, .slider, .progress, .toggle, .segments, .stepSlider, .radialProgress: return nil
        default: return palette.ink(s.background)
        }
    }

    func isHosted(_ e: Element) -> Bool {
        (nativeControls.contains(e.kind) || e.kind == .searchField || e.kind == .tokenField) && e.kind != .media && hostsContent?(e) == true
    }

    func selectionInk(of e: Element) -> Ink {
        keyWindow() ? selectionInk?(e) ?? palette.colors["selection"] ?? palette.ink(.token("accent"), "accent").faded(0.3) : Ink(rgb: 0xaaaaaa)
    }

    private static let pairs: [(UInt32, UInt32)] = [(0xff885e, 0xff516a), (0xffcd6a, 0xffa85c), (0x82b1ff, 0x665fff), (0xa0de7e, 0x54cb68), (0x53edd6, 0x28c9b7), (0x72d5fd, 0x2a9ef1), (0xe0a2f3, 0xd669ed)]

    enum Stand {
        case empty, track, person(Ink, Ink)

        init(_ name: String) {
            guard name.contains("avatar") || name.contains("photo") || name.contains("peer") else {
                self = name.hasPrefix("icon.") ? .empty : .track
                return
            }
            let hash = name.unicodeScalars.reduce(UInt32(7)) { ($0 &* 31) &+ $1.value }
            let pair = Painter.pairs[Int(hash % UInt32(Painter.pairs.count))]
            self = .person(Ink(rgb: pair.0), Ink(rgb: pair.1))
        }
    }

    var placeholderTrack: Ink { palette.ink(.token("track"), "track").faded(0.6) }

    func stand(_ name: String) -> Stand {
        guard !isFixture, images.host == nil, !name.hasPrefix(LoomFlightRecord.ghostPrefix) else { return .empty }
        if let known = stands[name] { return known }
        if stands.count >= 1024 { stands.removeAll() }
        let made = Stand(name)
        stands[name] = made
        return made
    }

    static func source(_ e: Element) -> String { e.style.image.isEmpty ? e.style.text : e.style.image }

    func toggleChoice(_ e: Element) -> Bool? {
        guard let choice = toggleChoices[ObjectIdentifier(e)], choice.toggle === e else { return nil }
        return choice.side
    }


    func indicator(_ e: Element) -> Double {
        if bar.shown === e { return 1 }
        guard let scrolled, scrolled.element === e else { return 0 }
        return LoomScrollIndicator.strength(age: time - scrolled.at, style: ScrollBar.style(for: e))
    }
}
