use super::data_globals::DataGlobals;
use super::expression_builder::{ExpressionBuilder, flag_name, unsigned};
use super::{
    Abi, Behaviour, BlockId, ControlEffect, ControlFlowGraph, DataFlow, DefinitionSite,
    Destination, Effect, Flag, LiftedProgram, Location, Region, Storage, Structure, Target,
    TranslationError, Value,
};
use crate::{
    BinaryOp, Declaration, Expression, ExpressionKind, Function, Literal, Parameter, Statement,
    ValueType,
};
use std::collections::{BTreeMap, BTreeSet};
use uast_core::{Span, Tree};

/// Turns each function of a lifted program into a semantic [`Function`] (plan step
/// L5b); see [`MachineTranslation`](super::MachineTranslation).
pub(crate) struct Translator<'a> {
    tree: &'a Tree,
    source: &'a [u8],
    lifted: &'a LiftedProgram,
    graph: &'a ControlFlowGraph,
    abi: Abi,
    flows: Vec<DataFlow>,
    structures: Vec<Structure>,
    /// The width of each register the program names, and of the convention's.
    widths: BTreeMap<String, u16>,
    flags: BTreeSet<Flag>,
    /// The semantic name of each function.
    names: Vec<String>,
    /// The functions the program calls but does not hold, by name.
    pub(crate) declarations: BTreeMap<String, Declaration>,
    /// The program's data, as globals, and the operands that name it.
    pub(crate) data: DataGlobals,
}

/// Calls `visit` with each location an effect reads or writes.
fn each_location(effect: &Effect, visit: &mut impl FnMut(&Location)) {
    let mut value = |value: &Value| value.for_each_read(&mut *visit);
    if let Some(guard) = &effect.guard {
        value(guard);
    }
    for transfer in &effect.transfers {
        value(&transfer.value);
        if let Location::Memory { address, .. } = &transfer.destination {
            value(address);
        }
    }
    match &effect.control {
        ControlEffect::Jump(Target::Computed(target))
        | ControlEffect::Call(Target::Computed(target))
        | ControlEffect::Return(target) => value(target),
        _ => {}
    }
    for transfer in &effect.transfers {
        visit(&transfer.destination);
    }
}

impl<'a> Translator<'a> {
    pub(crate) fn new(
        tree: &'a Tree,
        source: &'a [u8],
        lifted: &'a LiftedProgram,
        graph: &'a ControlFlowGraph,
        abi: Abi,
    ) -> Self {
        let mut widths: BTreeMap<String, u16> = BTreeMap::new();
        let mut flags = BTreeSet::new();
        for semantics in &lifted.instructions {
            if let Behaviour::Known(effect) = &semantics.behaviour {
                each_location(effect, &mut |location| match location {
                    Location::Register(register) => {
                        let top = register.offset + register.bits;
                        let width = widths.entry(register.name.clone()).or_default();
                        *width = (*width).max(top);
                    }
                    Location::Flag(flag) => {
                        flags.insert(*flag);
                    }
                    Location::Memory { .. } => {}
                });
            }
        }
        let word = widths.get(abi.stack_pointer()).copied().unwrap_or(64);
        for name in abi
            .arguments()
            .iter()
            .chain([&abi.result(), &abi.stack_pointer()])
        {
            widths.entry(name.to_string()).or_insert(word);
        }
        let names: Vec<String> = graph
            .functions
            .iter()
            .map(|function| {
                function
                    .name
                    .clone()
                    .unwrap_or_else(|| format!("function_{}", function.entry))
            })
            .collect();
        let taken: BTreeSet<String> = widths
            .keys()
            .cloned()
            .chain(names.iter().cloned())
            .chain(graph.functions.iter().flat_map(|f| f.name.clone()))
            .collect();
        let data = DataGlobals::read(tree, source, lifted, &taken);
        Self {
            tree,
            source,
            lifted,
            graph,
            abi,
            data,
            flows: DataFlow::program(lifted, graph, abi),
            structures: Structure::program(graph),
            widths,
            flags,
            names,
            declarations: BTreeMap::new(),
        }
    }

    fn word(&self) -> u16 {
        self.widths[self.abi.stack_pointer()]
    }

    fn register_type(&self, name: &str) -> ValueType {
        unsigned(self.widths.get(name).copied().unwrap_or(self.word()))
    }

    /// The register parameters of function `index`, after the stack pointer.
    fn parameters(&self, index: usize) -> Vec<String> {
        let stack = self.abi.stack_pointer();
        self.flows[index]
            .parameters
            .iter()
            .filter_map(|storage| match storage {
                Storage::Register(name) if name != stack => Some(name.clone()),
                _ => None,
            })
            .collect()
    }

    fn return_type(&self, index: usize) -> ValueType {
        if self.flows[index].result.is_some() {
            self.register_type(self.abi.result())
        } else {
            ValueType::Unit
        }
    }

    fn builder(&self, instruction: usize) -> ExpressionBuilder<'_> {
        ExpressionBuilder {
            widths: &self.widths,
            symbols: &self.data.symbols,
            instruction,
            span: self
                .tree
                .node(self.lifted.instructions[instruction].instruction)
                .span,
        }
    }

    fn effect(&self, instruction: usize) -> Result<&'a Effect, TranslationError> {
        match &self.lifted.instructions[instruction].behaviour {
            Behaviour::Known(effect) => Ok(effect),
            Behaviour::Opaque(_) => Err(TranslationError::Opaque { instruction }),
        }
    }

    pub(crate) fn function(&mut self, index: usize) -> Result<Function, TranslationError> {
        let function = &self.graph.functions[index];
        let stack = self.abi.stack_pointer();
        let parameters: Vec<String> = std::iter::once(stack.to_string())
            .chain(self.parameters(index))
            .collect();
        let span = self
            .tree
            .node(
                self.lifted.instructions[self.graph.block(function.entry).instructions.start]
                    .instruction,
            )
            .span;
        let mut body = Vec::new();
        for (name, &bits) in &self.widths {
            if !parameters.contains(name) {
                body.push(Statement::Let {
                    name: name.clone(),
                    value_type: Some(unsigned(bits)),
                    value: self.builder(0).constant(0, bits),
                    span,
                });
            }
        }
        for &flag in &self.flags {
            body.push(Statement::Let {
                name: flag_name(flag),
                value_type: Some(unsigned(1)),
                value: self.builder(0).constant(0, 1),
                span,
            });
        }
        let structure = self.structures[index].clone();
        body.extend(self.regions(index, &structure, &structure.body)?);
        Ok(Function {
            name: self.names[index].clone(),
            parameters: parameters
                .iter()
                .map(|name| Parameter::new(name.clone(), self.register_type(name), span))
                .collect(),
            return_type: self.return_type(index),
            body,
            span,
        })
    }

    fn regions(
        &mut self,
        index: usize,
        structure: &Structure,
        regions: &[Region],
    ) -> Result<Vec<Statement>, TranslationError> {
        let mut out = Vec::new();
        for region in regions {
            match region {
                Region::Block(block) => {
                    if structure.labels.contains(block) {
                        out.push(Statement::Label {
                            name: block.to_string(),
                        });
                    }
                    out.extend(self.block(index, *block)?);
                }
                Region::If {
                    block,
                    taken,
                    not_taken,
                } => {
                    let terminator = self.graph.block(*block).terminator.expect("a branch");
                    let builder = self.builder(terminator);
                    out.push(Statement::If {
                        condition: builder.condition(builder.name(&guard_name(terminator))),
                        then_body: self.regions(index, structure, taken)?,
                        else_body: self.regions(index, structure, not_taken)?,
                    });
                }
                Region::Loop { header, body } => out.push(Statement::While {
                    condition: Expression::new(
                        ExpressionKind::Literal(Literal::Boolean(true)),
                        Span::EMPTY,
                    ),
                    body: self.regions(index, structure, body)?,
                    label: Some(loop_name(*header)),
                }),
                Region::Break(header) => out.push(Statement::Break {
                    label: Some(loop_name(*header)),
                }),
                Region::Continue(header) => out.push(Statement::Continue {
                    label: Some(loop_name(*header)),
                }),
                Region::Goto(block) => out.push(Statement::Goto {
                    label: block.to_string(),
                }),
                Region::Halt(block) => {
                    let last = self.graph.block(*block).instructions.end - 1;
                    out.push(Statement::Assert {
                        condition: Expression::new(
                            ExpressionKind::Literal(Literal::Boolean(false)),
                            self.builder(last).span,
                        ),
                    });
                    out.push(self.return_statement(index, last));
                }
                Region::Leave { block, destination } => {
                    let last = self
                        .graph
                        .block(*block)
                        .terminator
                        .unwrap_or(self.graph.block(*block).instructions.end - 1);
                    match destination {
                        Destination::Return => out.push(self.return_statement(index, last)),
                        Destination::Unresolved(_) => {
                            return Err(TranslationError::Unresolved { instruction: last });
                        }
                        // A tail call: the callee returns for this function.
                        Destination::Block(_) | Destination::External(_) => {
                            let (call, returns) = self.call(last, destination, false)?;
                            let span = self.builder(last).span;
                            out.push(if returns {
                                Statement::Assign {
                                    name: self.abi.result().to_string(),
                                    value: call,
                                    span,
                                }
                            } else {
                                Statement::Evaluate { value: call }
                            });
                            out.push(self.return_statement(index, last));
                        }
                    }
                }
            }
        }
        Ok(out)
    }

    /// `return result`, of the result register, or `return ()` when the function has
    /// no result.
    fn return_statement(&self, index: usize, instruction: usize) -> Statement {
        let builder = self.builder(instruction);
        let value = match self.return_type(index) {
            ValueType::Unit => {
                Expression::new(ExpressionKind::Literal(Literal::Unit), builder.span)
            }
            _ => builder.name(self.abi.result()),
        };
        Statement::Return { value }
    }

    /// The call `instruction` makes to `destination`, and whether it gives a result.
    /// A call pushes no return address here, but the callee's stack pointer is where
    /// it would be after the push; a tail call (`call` false) leaves it as it is.
    fn call(
        &mut self,
        instruction: usize,
        destination: &Destination,
        call: bool,
    ) -> Result<(Expression, bool), TranslationError> {
        let builder = self.builder(instruction);
        let stack = self.abi.stack_pointer();
        let word = self.word();
        let pushed = if call {
            self.abi.return_address_bytes()
        } else {
            0
        };
        let stack_value = if pushed == 0 {
            builder.name(stack)
        } else {
            builder.binary(
                BinaryOp::Subtract,
                builder.name(stack),
                builder.constant(pushed as u128, word),
            )
        };
        let (name, registers, returns) = match destination {
            Destination::Block(entry) => {
                let callee = self
                    .graph
                    .functions
                    .iter()
                    .position(|function| function.entry == *entry)
                    .ok_or(TranslationError::Shared { instruction })?;
                (
                    self.names[callee].clone(),
                    self.parameters(callee),
                    self.flows[callee].result.is_some(),
                )
            }
            Destination::External(target) => {
                let name = match target {
                    Target::Symbol(node) => {
                        let text =
                            super::instruction_view::leaf_text(self.tree, self.source, *node);
                        text.split('@').next().unwrap_or(&text).to_string()
                    }
                    Target::Address(address) => format!("function_{address:x}"),
                    Target::Computed(_) => {
                        return Err(TranslationError::Unresolved { instruction });
                    }
                };
                let registers: Vec<String> = self
                    .abi
                    .arguments()
                    .iter()
                    .map(|name| name.to_string())
                    .collect();
                let result = self.register_type(self.abi.result());
                let span = builder.span;
                let parameters = std::iter::once(stack.to_string())
                    .chain(registers.iter().cloned())
                    .map(|name| {
                        let value_type = self.register_type(&name);
                        Parameter::new(name, value_type, span)
                    })
                    .collect();
                self.declarations
                    .entry(name.clone())
                    .or_insert(Declaration {
                        name: name.clone(),
                        parameters,
                        return_type: result,
                        span,
                        kind: crate::DeclarationKind::MachineFunction,
                    });
                (name, registers, true)
            }
            Destination::Return | Destination::Unresolved(_) => {
                return Err(TranslationError::Unresolved { instruction });
            }
        };
        let builder = self.builder(instruction);
        let arguments = std::iter::once(stack_value)
            .chain(registers.iter().map(|name| builder.name(name)))
            .collect();
        Ok((
            Expression::new(
                ExpressionKind::Call {
                    function: name,
                    arguments,
                },
                builder.span,
            ),
            returns,
        ))
    }

    /// Fails when anything in function `index` reads the return address the call at
    /// `instruction` leaves in a register, as a MIPS delay slot's `move a0, ra` does:
    /// the semantic call passes none, and its value needs the program's layout.
    fn check_link(
        &self,
        index: usize,
        instruction: usize,
        effect: &Effect,
    ) -> Result<(), TranslationError> {
        let flow = &self.flows[index];
        for transfer in &effect.transfers {
            let Location::Register(register) = &transfer.destination else {
                continue;
            };
            if !follows(&transfer.value) {
                continue;
            }
            let read = flow
                .definitions
                .iter()
                .filter(|definition| {
                    definition.site == DefinitionSite::Instruction(instruction)
                        && definition.storage == Storage::Register(register.name.clone())
                })
                .any(|definition| flow.uses_of(definition.id).next().is_some());
            if read {
                return Err(TranslationError::Address { instruction });
            }
        }
        Ok(())
    }

    /// The declaration standing for function `index` where it is not defined.
    pub(crate) fn declaration(&self, index: usize) -> Declaration {
        let function = &self.graph.functions[index];
        let span = self
            .tree
            .node(
                self.lifted.instructions[self.graph.block(function.entry).instructions.start]
                    .instruction,
            )
            .span;
        Declaration {
            name: self.names[index].clone(),
            parameters: std::iter::once(self.abi.stack_pointer().to_string())
                .chain(self.parameters(index))
                .map(|name| {
                    let value_type = self.register_type(&name);
                    Parameter::new(name, value_type, span)
                })
                .collect(),
            return_type: self.return_type(index),
            span,
            kind: crate::DeclarationKind::Function,
        }
    }

    /// The statements of one block's instructions: their transfers, its calls, and the
    /// guard of its conditional terminator, worked out before the terminator's own
    /// transfers and its delay slot run.
    fn block(&mut self, index: usize, block: BlockId) -> Result<Vec<Statement>, TranslationError> {
        let block = self.graph.block(block).clone();
        let mut out = Vec::new();
        // A call waiting for its delay slot to run first.
        let mut waiting: Option<Vec<Statement>> = None;
        for instruction in block.instructions.clone() {
            let effect = self.effect(instruction)?;
            let builder = self.builder(instruction);
            let guard = effect
                .guard
                .as_ref()
                .map(|guard| builder.value(guard))
                .transpose()?;
            let mut statements = Vec::new();
            match &effect.control {
                ControlEffect::Call(_) => {
                    self.check_link(index, instruction, effect)?;
                    let destination = self.graph.functions[index]
                        .calls
                        .iter()
                        .find(|call| call.instruction == instruction)
                        .map(|call| call.destination.clone())
                        .ok_or(TranslationError::Unresolved { instruction })?;
                    let (call, returns) = self.call(instruction, &destination, true)?;
                    statements.push(if returns {
                        Statement::Assign {
                            name: self.abi.result().to_string(),
                            value: call,
                            span: self.builder(instruction).span,
                        }
                    } else {
                        Statement::Evaluate { value: call }
                    });
                }
                ControlEffect::Halt => {}
                // The region after the block returns; what the return loads on the
                // way, as Arm's `pop {r0, pc}` does the result, it loads first.
                ControlEffect::Return(_) | ControlEffect::Jump(_) | ControlEffect::FallThrough => {
                    statements = self.transfers(instruction, effect)?;
                }
                ControlEffect::SystemCall | ControlEffect::Breakpoint => {
                    return Err(TranslationError::Trap { instruction });
                }
            }
            let builder = self.builder(instruction);
            let is_terminator = block.terminator == Some(instruction);
            let statements = match guard {
                Some(guard) if is_terminator => {
                    // The region's `If` tests this, so it is kept by name.
                    out.push(Statement::Let {
                        name: guard_name(instruction),
                        value_type: Some(unsigned(1)),
                        value: guard,
                        span: builder.span,
                    });
                    if statements.is_empty() {
                        statements
                    } else {
                        vec![Statement::If {
                            condition: builder.condition(builder.name(&guard_name(instruction))),
                            then_body: statements,
                            else_body: Vec::new(),
                        }]
                    }
                }
                Some(guard) if !statements.is_empty() => vec![Statement::If {
                    condition: builder.condition(guard),
                    then_body: statements,
                    else_body: Vec::new(),
                }],
                _ => statements,
            };
            let delayed = waiting.take();
            if effect.delay_slot && matches!(effect.control, ControlEffect::Call(_)) {
                waiting = Some(statements);
            } else {
                out.extend(statements);
            }
            if let Some(delayed) = delayed {
                out.extend(delayed);
            }
        }
        out.extend(waiting.into_iter().flatten());
        Ok(out)
    }

    /// An instruction's transfers, which all read the state before any of them.
    fn transfers(
        &self,
        instruction: usize,
        effect: &Effect,
    ) -> Result<Vec<Statement>, TranslationError> {
        let builder = self.builder(instruction);
        let mut out = Vec::new();
        if let [transfer] = effect.transfers.as_slice() {
            let value = builder.value(&transfer.value)?;
            out.push(builder.write(&transfer.destination, value, None)?);
            return Ok(out);
        }
        let mut writes = Vec::new();
        for (k, transfer) in effect.transfers.iter().enumerate() {
            let value_name = format!("t{instruction}_{k}");
            out.push(Statement::Let {
                name: value_name.clone(),
                value_type: Some(unsigned(transfer.value.bits())),
                value: builder.value(&transfer.value)?,
                span: builder.span,
            });
            let address = match &transfer.destination {
                Location::Memory { address, .. } => {
                    let address_name = format!("a{instruction}_{k}");
                    out.push(Statement::Let {
                        name: address_name.clone(),
                        value_type: Some(ValueType::Pointer),
                        value: builder.convert(ValueType::Pointer, builder.value(address)?),
                        span: builder.span,
                    });
                    Some(builder.name(&address_name))
                }
                _ => None,
            };
            writes.push((&transfer.destination, builder.name(&value_name), address));
        }
        for (destination, value, address) in writes {
            out.push(builder.write(destination, value, address)?);
        }
        Ok(out)
    }
}

/// Whether `value` is worked out from the address of the instruction after one, as a
/// return address is.
fn follows(value: &Value) -> bool {
    match value {
        Value::NextAddress { .. } => true,
        Value::Binary { left, right, .. }
        | Value::Compare { left, right, .. }
        | Value::Lanes { left, right, .. } => follows(left) || follows(right),
        Value::Unary { operand, .. } => follows(operand),
        Value::ZeroExtend { value, .. }
        | Value::SignExtend { value, .. }
        | Value::Truncate { value, .. } => follows(value),
        Value::Select {
            condition,
            then,
            otherwise,
        } => follows(condition) || follows(then) || follows(otherwise),
        _ => false,
    }
}

/// The variable holding the guard of the conditional terminator `instruction`.
fn guard_name(instruction: usize) -> String {
    format!("c{instruction}")
}

/// The label of the loop headed by `header`.
fn loop_name(header: BlockId) -> String {
    format!("loop_{header}")
}
