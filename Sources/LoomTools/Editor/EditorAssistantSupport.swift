import Foundation
import LoomCompiler
@_spi(LoomTools) import LoomUI
@_spi(LoomTools) import LoomCore

public enum LoomEditorChange {
    case source
    case compiled
}

public struct LoomEditorDiagnostic: Equatable {
    public let line: Int
    public let column: Int
    public let message: String
    public let isError: Bool

    public init(line: Int, column: Int, message: String, isError: Bool) {
        self.line = line
        self.column = column
        self.message = message
        self.isError = isError
    }
}

public final class LoomEditorObservation {
    private var cancel: (() -> Void)?

    init(_ cancel: @escaping () -> Void) {
        self.cancel = cancel
    }

    public func invalidate() {
        cancel?()
        cancel = nil
    }

    deinit { invalidate() }
}

extension LoomEditorView {
    public func observe(_ handler: @escaping (LoomEditorView, LoomEditorChange) -> Void) -> LoomEditorObservation {
        let key = UUID()
        editorObservers[key] = handler
        return LoomEditorObservation { [weak self] in self?.editorObservers[key] = nil }
    }

    func notifyEditorObservers(_ change: LoomEditorChange) {
        for handler in Array(editorObservers.values) { handler(self, change) }
    }

    public var compileDiagnostics: [LoomEditorDiagnostic] {
        let failed = compilation.map { $0.source != source } ?? true
        let isError = lastCompileFailed
        return diagnostics.map { LoomEditorDiagnostic(line: $0.line, column: $0.column, message: $0.message, isError: isError && failed) }
    }

    public var compiledCurrentSource: Bool {
        compilation?.source == source
    }

    public var statusText: String {
        statusLineText
    }

    public func compileNow() {
        compile(immediately: true)
    }

    public var isCodeEditable: Bool {
        get { codeView.isEditable }
        set { codeView.isEditable = newValue }
    }

    public func replaceSource(in range: NSRange, with text: String, reveal: Bool = true) {
        let length = (codeView.string as NSString).length
        let clamped = NSRange(location: min(max(0, range.location), length), length: max(0, min(range.length, length - min(max(0, range.location), length))))
        let editable = codeView.isEditable
        codeView.isEditable = true
        codeView.hidePopovers()
        codeView.insertText(text, replacementRange: clamped)
        codeView.isEditable = editable
        if reveal {
            let end = clamped.location + (text as NSString).length
            codeView.setSelectedRange(NSRange(location: end, length: 0))
            codeView.scrollRangeToVisible(NSRange(location: end, length: 0))
        }
    }

    public func setSource(_ text: String) {
        guard text != source else { return }
        replaceSource(in: NSRange(location: 0, length: (source as NSString).length), with: text, reveal: false)
    }

    public func togglePluginPanel() {
        guard assistantOverlay.pluginPanel != nil else { return }
        if isBottomPanelVisible && selectedBottomTab == "plugin" {
            setBottomPanelVisible(false, animated: true)
        } else {
            setBottomPanelVisible(true, animated: false)
            selectBottomTab("plugin", revealPanel: true)
        }
    }

    public func openPluginPanel() {
        guard assistantOverlay.pluginPanel != nil else { return }
        setBottomPanelVisible(true, animated: false)
        selectBottomTab("plugin", revealPanel: true)
    }

    public func reconfigure(_ next: LoomEditorConfiguration, source text: String) {
        if config.validatesBeforePreview || next.validatesBeforePreview { clearPreview() }
        var merged = next
        var libraries: [String: LoomLibrary] = [:]
        for library in next.completion.libraries { libraries[library.name] = library }
        for library in next.context.libraries.libraries.values { libraries[library.name] = library }
        merged.completion.libraries = libraries.values.sorted { $0.name < $1.name }
        merged.completion.trust = next.trust
        if merged.completion.prelude == nil { merged.completion.prelude = next.prelude }
        if merged.completion.colorTokens.isEmpty { merged.completion.colorTokens = next.context.theme.colors.keys.sorted() }
        if merged.completion.fontStyles.isEmpty { merged.completion.fontStyles = next.context.theme.fontSizes.keys.sorted() }
        merged.completion.moduleResolver = next.moduleResolver
        merged.completion.sourceID = next.sourceID
        merged.demoTools = config.demoTools
        merged.themes = config.themes
        merged.widths = config.widths
        merged.attach = config.attach
        merged.layoutStore = config.layoutStore
        config = merged
        if editedScenario != nil {
            editedScenario = try? config.scenarioFile?.resolve(selectedScenarioName)
            if editedScenario == nil { selectedScenarioName = "Live state" }
            canvas.previewWidth = editedScenario?.width.map { CGFloat($0) }
        }
        var nextContext = next.context
        if config.themes.indices.contains(selectedThemeIndex) { nextContext.theme = config.themes[selectedThemeIndex].theme }
        context = nextContext
        codeView.hidePopovers()
        clearAssistantMarks()
        if text != source {
            codeView.string = text
            codeView.rebuildLineIndex()
            codeUndoManager.removeAllActions()
            codeView.setSelectedRange(NSRange(location: 0, length: 0))
        }
        lastError = nil
        highlight()
        if config.compilesSource { compilation = nil }
        syncChromeBars()
        compile(immediately: true)
    }

    func applyPlainStatus(_ text: String) {
        pendingCompile = nil
        let problem = config.plainStatus?(text)
        lastCompileFailed = problem != nil
        statusLineText = problem.map { "✗ \($0)" } ?? "✓ \((text as NSString).length) characters"
        diagnostics = problem.map { [LoomCompilation.Failure(message: $0)] } ?? []
        _ = syncDiagnosticMarks(in: text, isError: problem != nil)
        syncChromeBars()
    }
}
