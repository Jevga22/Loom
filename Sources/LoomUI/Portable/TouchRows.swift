import Foundation
import LoomCore

extension Element {
    func touchRows(of lists: [Element]) {
        func touch(_ element: Element) {
            element.touched = true
            guard element.renderObject == nil else { return }
            for child in element.children { touch(child) }
        }
        for rows in lists where rows.verticalListPlace?.scroll === self {
            for row in rows.children { touch(row) }
            var ancestor: Element? = rows
            while let element = ancestor, element !== self {
                element.touched = true
                ancestor = element.parent
            }
        }
    }
}
