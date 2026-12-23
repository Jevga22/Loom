import Foundation

public enum LoomStreamedText {
    public static func sharedPrefix(_ old: String, _ new: String) -> Int {
        let previous = Array(old.utf16)
        let next = Array(new.utf16)
        var prefix = 0
        while prefix < min(previous.count, next.count), previous[prefix] == next[prefix] { prefix += 1 }
        if prefix < previous.count {
            while prefix > 0, next[prefix - 1] != 32 { prefix -= 1 }
        }
        return prefix
    }

    public static func isNumericUpdate(_ old: String, _ new: String) -> Bool {
        func outline(_ text: String) -> [UInt16] {
            var result: [UInt16] = []
            var run: [UInt16] = []
            var hasDigit = false
            func closeRun() {
                if hasDigit { result.append(0) } else { result += run }
                run.removeAll(keepingCapacity: true)
                hasDigit = false
            }
            for unit in text.utf16 {
                let isDigit = (48...57).contains(unit) || (0x660...0x669).contains(unit) || (0x6F0...0x6F9).contains(unit)
                if isDigit || unit == 46 || unit == 44 || unit == 58 || unit == 0x66B || unit == 0x66C {
                    run.append(unit)
                    hasDigit = hasDigit || isDigit
                } else {
                    closeRun()
                    result.append(unit)
                }
            }
            closeRun()
            return result
        }
        return old != new && outline(old) == outline(new)
    }
}
