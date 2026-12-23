public enum SearchFieldState {
    case None
    case Focus
}

public struct SearchState: Equatable {
    public let state: SearchFieldState
    public let request: String
    public let responder: Bool

    public init(state: SearchFieldState, request: String?, responder: Bool = false) {
        self.state = state
        self.request = request ?? ""
        self.responder = responder
    }
}

public final class SearchInteractions {
    public let stateModified: (SearchState, Bool) -> Void
    public let textModified: (SearchState) -> Void
    public let responderModified: (SearchState) -> Void

    public init(_ state: @escaping (SearchState, Bool) -> Void, _ text: @escaping (SearchState) -> Void, responderModified: @escaping (SearchState) -> Void = { _ in }) {
        stateModified = state
        textModified = text
        self.responderModified = responderModified
    }
}
