use super::*;

pub struct Expressions<'a> {
    document: Document<'a>,
    slots: usize,
}

impl<'a> Expressions<'a> {
    pub fn decode(bytes: &'a [u8], names: &[&'a str]) -> crate::binary::Result<Self> {
        let (document, slots) = crate::document::decode_expressions(bytes, names)?;
        Ok(Self { document, slots })
    }

    pub fn direct_slot(&self, expr: ExprId) -> Option<usize> {
        let code = &self.document.program;
        match code
            .expressions
            .get(expr.0 as usize)?
            .slice(&code.instructions)?
        {
            [crate::document::Instruction::Slot(index)] => Some(index.0 as usize),
            _ => None,
        }
    }

    pub fn evaluate<T>(
        &self,
        expr: ExprId,
        slots: &[Input<'_>],
        locals: &[Input<'_>],
        environment: Environment<'a>,
        app: bool,
        read: impl FnOnce(Values<'_>, Value, usize) -> T,
    ) -> Result<T> {
        if slots.len() > crate::binary::LIMITS.states as usize {
            return Err(Error::InvalidReference);
        }
        run(
            &self.document,
            &self.document.functions,
            self.slots,
            expr,
            slots,
            locals,
            environment,
            app,
            read,
        )
    }
}

pub fn evaluate<'a, T>(
    document: &Document<'a>,
    expr: ExprId,
    slots: &[Input<'_>],
    locals: &[Input<'_>],
    environment: Environment<'a>,
    app: bool,
    read: impl FnOnce(Values<'_>, Value, usize) -> T,
) -> Result<T> {
    if slots.len() != document.slots.len() {
        return Err(Error::InvalidReference);
    }
    run(
        document,
        &[],
        slots.len(),
        expr,
        slots,
        locals,
        environment,
        app,
        read,
    )
}

fn run<'a, T>(
    document: &Document<'a>,
    functions: &[StringId],
    required: usize,
    expr: ExprId,
    slots: &[Input<'_>],
    locals: &[Input<'_>],
    environment: Environment<'a>,
    app: bool,
    read: impl FnOnce(Values<'_>, Value, usize) -> T,
) -> Result<T> {
    if locals.len() > 255 {
        return Err(Error::InvalidReference);
    }
    if document.program.expressions.get(expr.0 as usize).is_none() {
        return Err(Error::InvalidReference);
    }
    let constants = &document.constants;
    let bindings = functions
        .iter()
        .map(|&id| constants.string(id).ok_or(Error::InvalidReference))
        .filter(|name| !name.as_ref().is_ok_and(|name| crate::host::is_standard(name)))
        .map(|name| {
            Ok(crate::host::NamedBinding {
                name: name?,
                kind: Kind::Pure,
                access: Trust::Untrusted,
                min_arguments: 0,
                max_arguments: 16,
                replies: &[],
            })
        })
        .collect::<Result<Vec<_>>>()?;
    let mut hosts = Hosts::resolve(document, &bindings)?;
    hosts.environment = Some(Box::new(environment));
    let mut arena = Arena::default();
    let mut remaining = crate::values::STATE_BYTES;
    let mut import = |v: &Input<'_>| v.import(constants, &mut arena, &mut remaining, 1);
    let mut slots = slots.iter().map(&mut import).collect::<Result<Vec<_>>>()?;
    if slots.len() < required {
        slots.resize(required, Value::Null);
    }
    let locals = locals.iter().map(import).collect::<Result<Vec<_>>>()?;
    let mut budget = Budget::frame();
    let start = budget.left();
    let trust = if app { Trust::App } else { Trust::Untrusted };
    let result = Machine {
        hosts: &hosts,
        document,
        arena: &mut arena,
        trust,
        slots: &slots,
        budget: &mut budget,
        reads: &mut Vec::new(),
        stack: &mut Vec::new(),
    }
    .eval_slow(expr, &locals);
    let (value, work) = match result {
        Ok(value) => (value, start - budget.left()),
        Err(Error::Limit("instruction limit")) => (Value::Null, start - budget.left()),
        Err(Error::Limit(_)) => (Value::Null, Budget::expression_limit(trust) + 1),
        Err(e) => return Err(e),
    };
    Ok(read(
        Values {
            constants,
            arena: &arena,
        },
        value,
        work,
    ))
}
