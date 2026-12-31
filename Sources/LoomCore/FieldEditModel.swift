public struct LoomFieldEditResult: Equatable, Hashable, Sendable {
    public var textChanged: Bool
    public var selectionChanged: Bool
    public var markedChanged: Bool
    public var committed: Bool
    public var rejected: Bool

    public init(
        textChanged: Bool = false,
        selectionChanged: Bool = false,
        markedChanged: Bool = false,
        committed: Bool = false,
        rejected: Bool = false
    ) {
        self.textChanged = textChanged
        self.selectionChanged = selectionChanged
        self.markedChanged = markedChanged
        self.committed = committed
        self.rejected = rejected
    }

}

public struct LoomFieldEditor: Equatable, Sendable {
    private var contents: LoomTextEdit
    public var edit: LoomTextEdit {
        get { contents }
        set { contents.assign(newValue) }
        _modify { yield &contents }
    }

    public static func == (lhs: Self, rhs: Self) -> Bool { LoomTextEdit.equal(lhs.edit, rhs.edit, full: true) }
    public var sessionID: UInt64 { edit.state.session }
    public var batchDepth: Int { edit.state.batch }

    public init(text: String = "", multiline: Bool = false, limit: Int = 0, sessionID: UInt64 = 0) {
        contents = LoomTextEdit(text, limit: max(0, limit), multiline: multiline)
        edit.attach(sessionID)
    }

    public var text: String { edit.text }

    @discardableResult
    public mutating func event(_ action: LoomTextEdit.Action, _ text: String = "", start: Int = 0, end: Int = 0, cursor: Int = 0, session: UInt64? = nil) -> LoomFieldEditResult {
        let result = edit.send(action, text, start: start, end: end, position: cursor, session: session)
        return LoomFieldEditResult(textChanged: result.changed, selectionChanged: result.selected, markedChanged: result.marked, committed: result.committed, rejected: result.rejected)
    }
}
