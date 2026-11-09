use super::stack_offsets;
use super::{
    Abi, Behaviour, BlockId, ControlFlowGraph, Definition, DefinitionId, DefinitionSite,
    Destination, Function, LiftedProgram, Location, SlotKind, SsaBuilder, StackOffsets, StackSlot,
    Storage, UseKind, UseSite, Value,
};
use serde::{Deserialize, Serialize};
use std::collections::{BTreeSet, HashMap, HashSet};

/// A callee's parameters, and the argument registers it hands straight back.
type CalleeArguments = (Vec<Storage>, Vec<Storage>);

/// The data flow of one function (plan step L3): its definitions in SSA form, the
/// definition reaching every use, its stack slots, and the parameters and result its
/// calling convention and its code imply.
///
/// Registers are tracked whole; a write to part of one is a definition that
/// [`merges`](Definition::merges) the rest. The stack pointer is followed through
/// copies and constant adjustments, so a slot reached through `rsp`, `rbp` or `x29`
/// is one storage location, named by its offset from the stack pointer on entry.
/// Memory elsewhere is not tracked. A call uses the convention's argument registers
/// and clobbers the registers it lets a callee change; a return uses the result
/// register.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct DataFlow {
    /// The function's entry block.
    pub function: BlockId,
    pub abi: Abi,
    pub definitions: Vec<Definition>,
    /// Every use, in program order, with the definition that reaches it.
    pub uses: Vec<UseSite>,
    /// Every stack slot the function reads or writes, by offset.
    pub slots: Vec<StackSlot>,
    /// The argument registers and stack slots the function reads before writing, in
    /// the convention's order. An argument register before one that is read counts
    /// too, since arguments are passed in order.
    pub parameters: Vec<Storage>,
    /// The result register, when the function leaves a value in it that it computed
    /// (rather than an argument it only stepped through, or what a call left there).
    ///
    /// A function that returns nothing but uses the result register as scratch looks
    /// the same from inside; [`DataFlow::program`] settles it from the callers, when
    /// there are any.
    pub result: Option<Storage>,
}

/// The function's blocks in reverse postorder, its entry first, and each block's
/// predecessors within the function.
fn order(
    graph: &ControlFlowGraph,
    function: &Function,
) -> (Vec<BlockId>, HashMap<BlockId, Vec<BlockId>>) {
    let members: HashSet<BlockId> = function.blocks.iter().copied().collect();
    let successors = |block: BlockId| -> Vec<BlockId> {
        graph
            .block(block)
            .successors
            .iter()
            .filter_map(|edge| match edge.destination {
                Destination::Block(to) if members.contains(&to) => Some(to),
                _ => None,
            })
            .collect()
    };
    let mut postorder = Vec::new();
    let mut seen = HashSet::from([function.entry]);
    let mut stack = vec![(function.entry, successors(function.entry), 0)];
    while let Some((block, next, at)) = stack.last_mut() {
        if let Some(&to) = next.get(*at) {
            *at += 1;
            if seen.insert(to) {
                let after = successors(to);
                stack.push((to, after, 0));
            }
        } else {
            postorder.push(*block);
            stack.pop();
        }
    }
    postorder.reverse();
    let mut predecessors: HashMap<BlockId, Vec<BlockId>> = HashMap::new();
    for &block in &postorder {
        for to in successors(block) {
            predecessors.entry(to).or_default().push(block);
        }
    }
    (postorder, predecessors)
}

impl DataFlow {
    /// The data flow of `function`, a function of `graph`, which was built from
    /// `program`, under `abi`.
    pub fn analyze(
        program: &LiftedProgram,
        graph: &ControlFlowGraph,
        function: &Function,
        abi: Abi,
    ) -> Self {
        let (blocks, predecessors) = order(graph, function);
        let stack = StackOffsets::compute(program, graph, &blocks, &predecessors, abi);
        let built = SsaBuilder::new(program, graph, abi, &blocks, &predecessors, &stack).build();
        let mut flow = Self {
            function: function.entry,
            abi,
            definitions: built.definitions,
            uses: built.uses,
            slots: Vec::new(),
            parameters: Vec::new(),
            result: None,
        };
        flow.slots = built
            .slots
            .iter()
            .map(|(&offset, &bytes)| StackSlot {
                offset,
                bytes,
                kind: flow.slot_kind(program, &stack, offset),
            })
            .collect();
        flow.parameters = flow.parameters();
        flow.result = flow.result(program);
        flow
    }

    /// The data flow of every function of `graph`, in its order, with each result
    /// checked against the callers.
    ///
    /// A function every call to which ignores the result register returns nothing.
    /// Then a function that hands back what a call to a function with a result left
    /// in the result register (`return f(x)`) returns that.
    pub fn program(program: &LiftedProgram, graph: &ControlFlowGraph, abi: Abi) -> Vec<Self> {
        let mut flows: Vec<Self> = graph
            .functions
            .iter()
            .map(|function| Self::analyze(program, graph, function, abi))
            .collect();
        let result = Storage::Register(abi.result().to_string());
        let callee_of = |destination: &Destination| {
            graph
                .functions
                .iter()
                .position(|function| *destination == Destination::Block(function.entry))
        };
        // The parameters of the function each call reaches, and the argument registers
        // it hands straight back, by caller and calling instruction; a call elsewhere
        // may take any argument register.
        let arguments: Vec<HashMap<usize, CalleeArguments>> = graph
            .functions
            .iter()
            .map(|function| {
                function
                    .calls
                    .iter()
                    .filter_map(|call| {
                        let callee = callee_of(&call.destination)?;
                        let flow = &flows[callee];
                        Some((
                            call.instruction,
                            (flow.parameters.clone(), flow.passes_through()),
                        ))
                    })
                    .collect()
            })
            .collect();
        let mut ignored = HashSet::new();
        for callee in 0..flows.len() {
            let entry = graph.functions[callee].entry;
            let mut calls = 0;
            let mut read = false;
            for (caller, function) in graph.functions.iter().enumerate() {
                for call in &function.calls {
                    if call.destination != Destination::Block(entry) {
                        continue;
                    }
                    calls += 1;
                    // A tail call hands the result on to the caller's caller.
                    read |= call.tail
                        || flows[caller].reads_call_result(
                            call.instruction,
                            &result,
                            &arguments[caller],
                            &mut HashSet::new(),
                        );
                }
            }
            if calls > 0 && !read {
                ignored.insert(callee);
            }
        }
        for &callee in &ignored {
            flows[callee].result = None;
        }
        // Until nothing changes, so a wrapper of a wrapper sees the inner result.
        loop {
            let mut changed = false;
            for caller in 0..flows.len() {
                // A function every caller of which ignores its result keeps none.
                if flows[caller].result.is_some() || ignored.contains(&caller) {
                    continue;
                }
                let forwards = graph.functions[caller].calls.iter().any(|call| {
                    !call.tail
                        && callee_of(&call.destination)
                            .is_some_and(|callee| flows[callee].result.is_some())
                        && flows[caller].returns_call_result(call.instruction, &result)
                });
                if forwards {
                    flows[caller].result = Some(result.clone());
                    changed = true;
                }
            }
            if !changed {
                break;
            }
        }
        flows
    }

    /// The definition the call at `instruction` leaves in `storage`.
    fn call_result(&self, instruction: usize, storage: &Storage) -> Option<DefinitionId> {
        self.definitions
            .iter()
            .find(|definition| {
                definition.site == DefinitionSite::Call(instruction)
                    && &definition.storage == storage
            })
            .map(|definition| definition.id)
    }

    /// Whether a return hands back what the call at `instruction` left in `storage`.
    fn returns_call_result(&self, instruction: usize, storage: &Storage) -> bool {
        let Some(clobber) = self.call_result(instruction, storage) else {
            return false;
        };
        let returned = self
            .uses
            .iter()
            .filter(|use_site| use_site.kind == UseKind::ReturnValue)
            .map(|use_site| use_site.definition);
        self.sources(returned).contains(&clobber)
    }

    /// Whether an instruction reads what the call at `instruction` leaves in
    /// `storage`, another call takes it as an argument, or the function returns it as
    /// its own result. `arguments` gives, for each call to a function of the program,
    /// the callee's parameters and the argument registers it hands straight back; a
    /// value handed to a call only to come straight back counts when that call's
    /// result does. A call elsewhere may take any argument register. `seen` holds the
    /// calls already asked about, so a loop of calls ends.
    fn reads_call_result(
        &self,
        instruction: usize,
        storage: &Storage,
        arguments: &HashMap<usize, CalleeArguments>,
        seen: &mut HashSet<usize>,
    ) -> bool {
        let Some(clobber) = self.call_result(instruction, storage) else {
            return false;
        };
        if !seen.insert(instruction) {
            return false;
        }
        if self.returns_call_result(instruction, storage) {
            return true;
        }
        let reached = |use_site: &UseSite| self.sources([use_site.definition]).contains(&clobber);
        let uses: Vec<&UseSite> = self.uses.iter().filter(|u| reached(u)).collect();
        uses.into_iter().any(|use_site| match use_site.kind {
            UseKind::Read => true,
            UseKind::CallArgument => match arguments.get(&use_site.instruction) {
                None => true,
                Some((parameters, passed)) => {
                    parameters.contains(&use_site.storage)
                        || (passed.contains(&use_site.storage)
                            && self.reads_call_result(
                                use_site.instruction,
                                &use_site.storage,
                                arguments,
                                seen,
                            ))
                }
            },
            UseKind::ReturnValue => false,
        })
    }

    pub fn definition(&self, id: DefinitionId) -> &Definition {
        &self.definitions[id.0]
    }

    /// The uses `id` reaches directly (its def-use chain), not counting phis.
    pub fn uses_of(&self, id: DefinitionId) -> impl Iterator<Item = &UseSite> {
        self.uses
            .iter()
            .filter(move |use_site| use_site.definition == id)
    }

    /// The definition of `storage` the function was entered with, if anything uses it.
    pub fn entry_definition(&self, storage: &Storage) -> Option<DefinitionId> {
        self.definitions
            .iter()
            .find(|definition| {
                definition.site == DefinitionSite::Entry && &definition.storage == storage
            })
            .map(|definition| definition.id)
    }

    /// The definitions `from` may stand for: itself, and through phis and partial
    /// writes the definitions they draw on.
    fn sources(&self, from: impl IntoIterator<Item = DefinitionId>) -> BTreeSet<DefinitionId> {
        let mut seen = BTreeSet::new();
        let mut stack: Vec<DefinitionId> = from.into_iter().collect();
        while let Some(id) = stack.pop() {
            if !seen.insert(id) {
                continue;
            }
            let definition = self.definition(id);
            if let DefinitionSite::Phi { operands, .. } = &definition.site {
                stack.extend(operands.iter().map(|operand| operand.definition));
            }
            stack.extend(definition.merges);
        }
        seen
    }

    /// Argument registers the function hands back as it found them on entry, as
    /// `identity: ret` does: a caller that passes a value there still uses it.
    fn passes_through(&self) -> Vec<Storage> {
        let returned = self
            .uses
            .iter()
            .filter(|use_site| use_site.kind == UseKind::ReturnValue)
            .map(|use_site| use_site.definition);
        let sources = self.sources(returned);
        self.abi
            .arguments()
            .iter()
            .map(|name| Storage::Register(name.to_string()))
            .filter(|storage| {
                self.entry_definition(storage)
                    .is_some_and(|id| sources.contains(&id))
            })
            .collect()
    }

    /// Storages the function reads as it found them on entry.
    fn live_in(&self) -> BTreeSet<Storage> {
        let read = self
            .uses
            .iter()
            .filter(|use_site| use_site.kind == UseKind::Read)
            .map(|use_site| use_site.definition);
        self.sources(read)
            .into_iter()
            .map(|id| self.definition(id))
            .filter(|definition| definition.site == DefinitionSite::Entry)
            .map(|definition| definition.storage.clone())
            .collect()
    }

    fn parameters(&self) -> Vec<Storage> {
        let live = self.live_in();
        let registers = self.abi.arguments();
        let count = registers
            .iter()
            .rposition(|name| live.contains(&Storage::Register(name.to_string())))
            .map_or(0, |last| last + 1);
        let mut parameters: Vec<Storage> = registers[..count]
            .iter()
            .map(|name| Storage::Register(name.to_string()))
            .collect();
        parameters.extend(
            self.slots
                .iter()
                .filter(|slot| slot.kind == SlotKind::Parameter)
                .map(|slot| Storage::Stack(slot.offset))
                .filter(|storage| live.contains(storage)),
        );
        parameters
    }

    /// The transfer of instruction `index` that writes `storage`, when it is a register.
    fn written<'a>(
        program: &'a LiftedProgram,
        index: usize,
        storage: &Storage,
    ) -> Option<&'a Value> {
        let Behaviour::Known(effect) = &program.instructions[index].behaviour else {
            return None;
        };
        effect
            .transfers
            .iter()
            .find_map(|transfer| match (&transfer.destination, storage) {
                (Location::Register(register), Storage::Register(name))
                    if &register.name == name =>
                {
                    Some(&transfer.value)
                }
                _ => None,
            })
    }

    /// Whether `id` only steps its storage's entry value along (`x0 := x0 + 1`), and
    /// `looped` whether it does so through a phi, as a pointer argument walked
    /// through a loop is.
    fn steps_entry(
        &self,
        program: &LiftedProgram,
        id: DefinitionId,
        seen: &mut HashSet<DefinitionId>,
        looped: &mut bool,
    ) -> bool {
        if !seen.insert(id) {
            return true;
        }
        let definition = self.definition(id);
        match &definition.site {
            DefinitionSite::Entry => true,
            DefinitionSite::Call(_) => false,
            DefinitionSite::Phi { operands, .. } => {
                *looped = true;
                operands
                    .iter()
                    .all(|operand| self.steps_entry(program, operand.definition, seen, looped))
            }
            DefinitionSite::Instruction(index) => {
                let Some(value) = Self::written(program, *index, &definition.storage) else {
                    return false;
                };
                let (mut itself, mut others) = (false, false);
                value.for_each_read(&mut |location| match location {
                    Location::Register(register)
                        if Storage::Register(register.name.clone()) == definition.storage =>
                    {
                        itself = true;
                    }
                    _ => others = true,
                });
                itself
                    && !others
                    && self
                        .uses
                        .iter()
                        .filter(|use_site| {
                            use_site.instruction == *index
                                && use_site.storage == definition.storage
                                && use_site.kind == UseKind::Read
                        })
                        .all(|use_site| {
                            self.steps_entry(program, use_site.definition, seen, looped)
                        })
            }
        }
    }

    fn result(&self, program: &LiftedProgram) -> Option<Storage> {
        let returned = self
            .uses
            .iter()
            .filter(|use_site| use_site.kind == UseKind::ReturnValue)
            .map(|use_site| use_site.definition);
        // `add x0, x0, #1; ret` returns its argument plus one; only a value stepped
        // along through a loop is taken for a walked pointer.
        let computed = self.sources(returned).into_iter().any(|id| {
            let mut looped = false;
            matches!(self.definition(id).site, DefinitionSite::Instruction(_))
                && !(self.steps_entry(program, id, &mut HashSet::new(), &mut looped) && looped)
        });
        computed.then(|| Storage::Register(self.abi.result().to_string()))
    }

    fn slot_kind(&self, program: &LiftedProgram, stack: &StackOffsets, offset: i64) -> SlotKind {
        if offset >= self.abi.stack_arguments() {
            return SlotKind::Parameter;
        }
        if offset >= 0 {
            return if offset < self.abi.return_address_bytes() {
                SlotKind::ReturnAddress
            } else {
                SlotKind::Home
            };
        }
        // A slot every write of which stores a preserved register's entry value.
        let storage = Storage::Stack(offset);
        let mut saved: Option<String> = None;
        for definition in self.definitions.iter().filter(|d| d.storage == storage) {
            let DefinitionSite::Instruction(index) = definition.site else {
                continue;
            };
            let Behaviour::Known(effect) = &program.instructions[index].behaviour else {
                return SlotKind::Local;
            };
            let frame = stack.before.get(&index).cloned().unwrap_or_default();
            let register = effect.transfers.iter().find_map(|transfer| {
                // The transfer that writes this slot, of the several a paired store
                // (`stp x29, x30, [sp, #-16]!`) makes.
                let Location::Memory { address, .. } = &transfer.destination else {
                    return None;
                };
                if stack_offsets::offset(address, &frame) != Some(offset) {
                    return None;
                }
                let Value::Read(location) = &transfer.value else {
                    return None;
                };
                let Location::Register(register) = location.as_ref() else {
                    return None;
                };
                let stored = Storage::Register(register.name.clone());
                let entry = self.uses.iter().any(|use_site| {
                    use_site.instruction == index
                        && use_site.storage == stored
                        && self.definition(use_site.definition).site == DefinitionSite::Entry
                });
                (entry && self.abi.preserved().contains(&register.name.as_str()))
                    .then(|| register.name.clone())
            });
            match (register, &saved) {
                (Some(name), None) => saved = Some(name),
                (Some(name), Some(previous)) if &name == previous => {}
                _ => return SlotKind::Local,
            }
        }
        saved.map_or(SlotKind::Local, SlotKind::SavedRegister)
    }
}
