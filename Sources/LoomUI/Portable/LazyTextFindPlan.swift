import Foundation

public enum LoomLazyTextFindPlan {
    public static let defaultBatchRows = 8
    public static let rowBudgetSeconds: Double = 0.008
    public static let maxProjectedElements = 2048

    public static func shouldStopForDeadline(processed: Int, first: Int, now: Double, deadline: Double) -> Bool {
        processed > first && now >= deadline
    }

    public static func matchesSearch(searchID: UUID, requestedID: UUID) -> Bool {
        searchID == requestedID
    }
}
