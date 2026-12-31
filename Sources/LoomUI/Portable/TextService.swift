enum LoomTextService {
    static func isAccepted(sends: Bool?, returns: Bool?, hasSelection: Bool, isEditable: Bool) -> Bool {
        (sends != nil || returns != nil) && (sends.map { $0 && hasSelection } ?? true) && (returns.map { $0 && isEditable } ?? true)
    }
}
