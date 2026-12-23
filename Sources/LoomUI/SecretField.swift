import LoomCore

public protocol LoomSecretInput: LoomNativeTextInput {
    var secretText: String { get }
    func setSecretText(_ text: String)
    func submitSecretText()
}

public final class LoomSecretField {
    public var onSubmit: ((String) -> Void)?
    public var onAttach: (() -> Void)?
    private weak var inputOwner: LoomView?
    private weak var input: LoomSecretInput?
    private weak var cells: CodeFieldLayer?

    public init() {}

    public var isAttached: Bool { input != nil || cells != nil }

    public var text: String { input?.secretText ?? cells?.code ?? "" }

    public func set(_ text: String) {
        if let input { input.setSecretText(text) } else { cells?.setSecretText(text) }
    }

    public func clear() {
        guard !text.isEmpty else { return }
        set("")
    }

    public func submit() {
        if let input { input.submitSecretText() } else { cells?.invoke() }
    }

    @discardableResult
    public func focus() -> Bool {
        guard let owner = cells?.view ?? inputOwner, !owner.isPassivePreview,
              let window = cells?.view?.window ?? input?.view.window,
              let responder = cells?.responder ?? input?.responder else { return false }
        return window.firstResponder === responder || window.makeFirstResponder(responder)
    }

    func attach(_ input: LoomSecretInput, in owner: LoomView) {
        inputOwner = owner
        self.input = input
        cells = nil
        onAttach?()
    }

    func attach(_ field: CodeFieldLayer) {
        cells = field
        input = nil
        inputOwner = nil
        onAttach?()
    }

    func isAttached(_ field: CodeFieldLayer) -> Bool { cells === field }

    func detach(_ field: CodeFieldLayer) {
        if cells === field { cells = nil }
    }
}

extension LoomView {
    public func bindSecretField(_ name: String, _ field: LoomSecretField) {
        secretFields[name] = field
        for (id, control) in natives {
            guard let input = control as? LoomSecretInput, let e = renderer.controls[id], e.style.secretField == name else { continue }
            field.attach(input, in: self)
        }
        for (id, input) in fallbackSecrets {
            guard let e = renderer.controls[id], e.style.secretField == name else { continue }
            field.attach(input, in: self)
        }
        for (_, e) in renderer.controls where e.kind == .codeField && e.style.secretField == name {
            guard let cells = e.renderObject as? CodeFieldLayer else { continue }
            cells.view = self
            field.attach(cells)
        }
    }

    public func secretField(_ name: String) -> LoomSecretField {
        if let field = secretFields[name] { return field }
        let field = LoomSecretField()
        bindSecretField(name, field)
        return field
    }

    func attachSecretField(_ e: Element, _ control: LoomNativeControl) {
        let name = e.style.secretField
        guard !name.isEmpty, let input = control as? LoomSecretInput else { return }
        secretField(name).attach(input, in: self)
    }

    func performSecretEdit(_ e: Element, _ value: Value) {
        guard let action = e.style.onChange else { return }
        runtime.perform(action: action, on: e, arguments: [LoomSecretEdit.report(value)])
    }

    func performSecretSubmit(_ e: Element, _ text: String) {
        secretFields[e.style.secretField]?.onSubmit?(text)
        if let action = e.style.onTap { runtime.perform(action: action, on: e) }
    }
}

extension LoomView {
    @_spi(LoomTools) public func automationTypeSecret(_ input: String, into element: Element) -> Bool {
        guard automationVisible(element), !element.style.disabled, element.kind == .textField || element.kind == .codeField else { return false }
        if element.kind == .codeField {
            guard let cells = element.renderObject as? CodeFieldLayer else { return false }
            cells.setSecretText(cells.code + input)
            performSecretEdit(element, .record(["code": .string(cells.code), "kind": .string("type")]))
            return true
        }
        let control: LoomSecretInput? = (materialize(element) as? LoomSecretInput) ?? fallbackSecrets[ObjectIdentifier(element)]
        guard let control else { return false }
        let text = control.secretText + input
        control.setSecretText(text)
        performSecretEdit(element, .string(control.secretText))
        return true
    }
}
