import Foundation
import LoomCore

protocol LoomDropReceiver: AnyObject {
    associatedtype Drag
    associatedtype Operation: OptionSet

    static var dropCopy: Operation { get }
    var runtime: LoomRustSession { get }
    var dropSession: LoomDropSession? { get set }
    var hasDropInput: Bool { get }

    func pageDrop(_ contents: LoomDropContents, phase: String, drag: Drag?) -> Bool?
    func dropContents(_ drag: Drag) -> LoomDropContents
    func dropElement(under drag: Drag, where accepts: (Element) -> Bool) -> Element?
    func inputDropOperation(_ drag: Drag) -> Operation?
    func performInputDrop(_ drag: Drag) -> Bool?
    func endInputDrop()
    func relayoutDrop()
}

extension LoomDropReceiver {
    func pageDrop(_ contents: LoomDropContents, phase: String, drag: Drag?) -> Bool? { nil }

    func dropEntered(_ drag: Drag) -> Operation {
        if let operation = inputDropOperation(drag) { return operation }
        endDropSession()
        dropSession = LoomDropSession(dropContents(drag))
        return hoverDrop(drag)
    }

    func dropMoved(_ drag: Drag) -> Operation {
        inputDropOperation(drag) ?? hoverDrop(drag)
    }

    func dropEnded() {
        endInputDrop()
        endDropSession()
    }

    func dropPrepared(_ drag: Drag) -> Bool {
        return dropSession != nil || hasDropInput
    }

    func dropPerformed(_ drag: Drag) -> Bool {
        if let handled = performInputDrop(drag) {
            endInputDrop()
            return handled
        }
        guard let session = dropSession else { return false }
        let taken = pageDrop(session.contents, phase: "land", drag: drag) ?? session.drop(on: dropElement(under: drag, where: session.lands), in: runtime)
        endDropSession()
        return taken
    }

    private func hoverDrop(_ drag: Drag) -> Operation {
        guard let session = dropSession else { return [] }
        let taken = pageDrop(session.contents, phase: "over", drag: drag) ?? session.hover(in: runtime, over: { dropElement(under: drag, where: session.accepts) }, relayout: relayoutDrop)
        return taken ? Self.dropCopy : []
    }

    private func endDropSession() {
        guard let session = dropSession else { return }
        dropSession = nil
        if pageDrop(session.contents, phase: "leave", drag: nil) == nil, session.move(over: nil, in: runtime) { relayoutDrop() }
    }
}
