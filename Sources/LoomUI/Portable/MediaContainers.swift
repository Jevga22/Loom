import LoomCore

struct LoomMediaContainers<Container: AnyObject> {
    private var containers: [ObjectIdentifier: Container] = [:]

    var isEmpty: Bool { containers.isEmpty }
    var values: Dictionary<ObjectIdentifier, Container>.Values { containers.values }

    subscript(scroll: ObjectIdentifier) -> Container? { containers[scroll] }

    func settled(_ scroll: ObjectIdentifier, in placed: Set<ObjectIdentifier>) -> Container? {
        placed.contains(scroll) ? containers[scroll] : nil
    }

    mutating func open(_ scroll: ObjectIdentifier, make: () -> Container) -> (container: Container, isNew: Bool) {
        if let known = containers[scroll] { return (known, false) }
        let made = make()
        containers[scroll] = made
        return (made, true)
    }

    mutating func close(outside placed: Set<ObjectIdentifier>, isUnused: (Container) -> Bool) -> [Container] {
        var unused: [Container] = []
        for (scroll, container) in containers where !placed.contains(scroll) && isUnused(container) {
            containers[scroll] = nil
            unused.append(container)
        }
        return unused
    }

    func overlayHost(opened container: Container?) -> Container? { container ?? containers.values.first }
}
