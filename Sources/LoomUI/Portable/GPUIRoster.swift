#if DEBUG || LOOM_BENCH || LOOM_PORTABLE
protocol GPUIRosterMember: AnyObject {
    var index: Int { get set }
}

struct GPUIRoster<Member: GPUIRosterMember> {
    private(set) var members: [Member] = []
    private var known: [ObjectIdentifier: Member] = [:]
    private var checked = 0

    var checksPerFrame: Int { min(members.count, max(2, members.count / 960)) }

    subscript(id: ObjectIdentifier) -> Member? { known[id] }

    mutating func add(_ member: Member, as id: ObjectIdentifier) {
        member.index = members.count
        known[id] = member
        members.append(member)
    }

    mutating func remove(_ member: Member, as id: ObjectIdentifier) {
        known[id] = nil
        let last = members.removeLast()
        guard last !== member else { return }
        members[member.index] = last
        last.index = member.index
    }

    mutating func removeAll() {
        known.removeAll()
        members.removeAll()
    }

    mutating func nextToCheck() -> Member {
        checked = checked + 1 < members.count ? checked + 1 : 0
        return members[checked]
    }
}

struct GPUIDropped<Member> {
    private(set) var members: [Member] = []

    mutating func append(_ member: Member) { members.append(member) }

    mutating func removeAll() { members.removeAll() }

    mutating func release(all: Bool) {
        members.removeLast(all ? members.count : min(members.count, max(24, members.count / 16)))
    }
}
#endif
