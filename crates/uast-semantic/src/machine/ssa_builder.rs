use super::stack_offsets::{self, Frame, StackOffsets};
use super::{
    Abi, Behaviour, BlockId, ControlEffect, ControlFlowGraph, Definition, DefinitionId,
    DefinitionSite, Flag, FlowStep, LiftedProgram, Location, PhiOperand, Storage, Transfer,
    UseKind, UseSite, Value,
};
use std::collections::{BTreeMap, HashMap};

/// The definition each storage holds at a point; a storage left out holds its entry
/// definition.
type State = BTreeMap<Storage, DefinitionId>;

/// Builds the SSA form of one function: definitions, phis where they meet, and the
/// definition reaching every use.
pub(crate) struct SsaBuilder<'a> {
    program: &'a LiftedProgram,
    graph: &'a ControlFlowGraph,
    abi: Abi,
    /// The function's blocks in reverse postorder, its entry first.
    blocks: &'a [BlockId],
    predecessors: &'a HashMap<BlockId, Vec<BlockId>>,
    stack: &'a StackOffsets,
    pub(crate) definitions: Vec<Definition>,
    entries: HashMap<Storage, DefinitionId>,
    phis: HashMap<(BlockId, Storage), DefinitionId>,
    /// Instruction and call definitions, so each pass over the code reuses the ids
    /// the first made: `(instruction, storage, by the call)`.
    sites: HashMap<(usize, Storage, bool), DefinitionId>,
    pub(crate) uses: Vec<UseSite>,
    /// The widest access to each stack slot.
    pub(crate) slots: BTreeMap<i64, u16>,
}

impl<'a> SsaBuilder<'a> {
    pub(crate) fn new(
        program: &'a LiftedProgram,
        graph: &'a ControlFlowGraph,
        abi: Abi,
        blocks: &'a [BlockId],
        predecessors: &'a HashMap<BlockId, Vec<BlockId>>,
        stack: &'a StackOffsets,
    ) -> Self {
        Self {
            program,
            graph,
            abi,
            blocks,
            predecessors,
            stack,
            definitions: Vec::new(),
            entries: HashMap::new(),
            phis: HashMap::new(),
            sites: HashMap::new(),
            uses: Vec::new(),
            slots: BTreeMap::new(),
        }
    }

    fn define(
        &mut self,
        storage: Storage,
        site: DefinitionSite,
        merges: Option<DefinitionId>,
    ) -> DefinitionId {
        let id = DefinitionId(self.definitions.len());
        self.definitions.push(Definition {
            id,
            storage,
            site,
            merges,
        });
        id
    }

    pub(crate) fn entry(&mut self, storage: &Storage) -> DefinitionId {
        if let Some(&id) = self.entries.get(storage) {
            return id;
        }
        let id = self.define(storage.clone(), DefinitionSite::Entry, None);
        self.entries.insert(storage.clone(), id);
        id
    }

    fn current(&mut self, state: &State, storage: &Storage) -> DefinitionId {
        match state.get(storage) {
            Some(&id) => id,
            None => self.entry(storage),
        }
    }

    /// The storage a location names, when data flow tracks it.
    fn storage(&mut self, location: &Location, frame: &Frame) -> Option<Storage> {
        match location {
            Location::Register(register) => Some(Storage::Register(register.name.clone())),
            Location::Flag(flag) => Some(Storage::Flag(*flag)),
            Location::Memory { address, bytes, .. } => {
                let offset = stack_offsets::offset(address, frame)?;
                let widest = self.slots.entry(offset).or_insert(0);
                *widest = (*widest).max(*bytes);
                Some(Storage::Stack(offset))
            }
        }
    }

    /// The other stack slots whose bytes the access at `storage` of `location` shares,
    /// and whether it covers each whole.
    fn overlapping(&self, storage: &Storage, location: &Location) -> Vec<(Storage, bool)> {
        let (Storage::Stack(offset), Location::Memory { bytes, .. }) = (storage, location) else {
            return Vec::new();
        };
        let end = offset + i64::from(*bytes);
        self.slots
            .iter()
            .filter(|&(&other, &width)| {
                other != *offset && other < end && *offset < other + i64::from(width)
            })
            .map(|(&other, &width)| {
                let covered = *offset <= other && other + i64::from(width) <= end;
                (Storage::Stack(other), covered)
            })
            .collect()
    }

    fn reads(&mut self, value: &Value, frame: &Frame, steps: &mut Vec<FlowStep>) {
        let mut locations = Vec::new();
        value.for_each_read(&mut |location| locations.push(location.clone()));
        for location in locations {
            if let Some(storage) = self.storage(&location, frame) {
                // A read of stack bytes another slot shares reads that slot too.
                for (other, _) in self.overlapping(&storage, &location) {
                    steps.push(FlowStep::Use(other, UseKind::Read));
                }
                steps.push(FlowStep::Use(storage, UseKind::Read));
            }
        }
    }

    /// What a call or return does to data flow, after any delay slot.
    /// Under a guard (Arm's `bleq`), a call may not happen, so what it may change
    /// keeps its old value too.
    fn linkage(&self, control: &ControlEffect, guarded: bool, steps: &mut Vec<FlowStep>) {
        match control {
            ControlEffect::Call(_) => {
                for name in self.abi.arguments() {
                    steps.push(FlowStep::Use(
                        Storage::Register(name.to_string()),
                        UseKind::CallArgument,
                    ));
                }
                for name in self.abi.caller_saved() {
                    steps.push(FlowStep::Clobber(
                        Storage::Register(name.to_string()),
                        guarded,
                    ));
                }
                if self.abi.has_flags() {
                    for flag in [Flag::Zero, Flag::Sign, Flag::Carry, Flag::Overflow] {
                        steps.push(FlowStep::Clobber(Storage::Flag(flag), guarded));
                    }
                }
            }
            ControlEffect::Return(_) => steps.push(FlowStep::Use(
                Storage::Register(self.abi.result().to_string()),
                UseKind::ReturnValue,
            )),
            _ => {}
        }
    }

    /// The uses and definitions of the instruction at `index`, and its linkage to a
    /// callee or caller, which waits for a delay slot.
    fn steps(&mut self, index: usize) -> (Vec<FlowStep>, Vec<FlowStep>, bool) {
        let frame = self.stack.before.get(&index).cloned().unwrap_or_default();
        let mut steps = Vec::new();
        let mut linkage = Vec::new();
        let program = self.program;
        match &program.instructions[index].behaviour {
            Behaviour::Known(effect) => {
                let call = matches!(effect.control, ControlEffect::Call(_));
                if let Some(guard) = &effect.guard {
                    self.reads(guard, &frame, &mut steps);
                }
                let transfers: Vec<&Transfer> = effect
                    .transfers
                    .iter()
                    .filter(|transfer| {
                        // A call's push of its return address and its stack pointer
                        // change belong to the callee's frame.
                        !(call
                            && match &transfer.destination {
                                Location::Register(register) => {
                                    register.name == self.abi.stack_pointer()
                                }
                                Location::Memory { .. } => true,
                                Location::Flag(_) => false,
                            })
                    })
                    .collect();
                for transfer in &transfers {
                    self.reads(&transfer.value, &frame, &mut steps);
                    if let Location::Memory { address, .. } = &transfer.destination {
                        self.reads(address, &frame, &mut steps);
                    }
                }
                match &effect.control {
                    ControlEffect::Jump(super::Target::Computed(value))
                    | ControlEffect::Call(super::Target::Computed(value))
                    | ControlEffect::Return(value) => self.reads(value, &frame, &mut steps),
                    _ => {}
                }
                let guarded = effect.guard.is_some();
                for transfer in &transfers {
                    let partial = guarded
                        || matches!(&transfer.destination, Location::Register(register)
                            if register.offset != 0 || register.bits < self.word());
                    if let Some(storage) = self.storage(&transfer.destination, &frame) {
                        // A write to stack bytes another slot shares changes it: all of
                        // it when it covers the slot, and otherwise only part.
                        for (other, covered) in self.overlapping(&storage, &transfer.destination) {
                            steps.push(FlowStep::Define(other, guarded || !covered));
                        }
                        steps.push(FlowStep::Define(storage, partial));
                    }
                }
                self.linkage(&effect.control, guarded, &mut linkage);
                (steps, linkage, effect.delay_slot)
            }
            Behaviour::Opaque(opaque) => {
                for register in &opaque.registers {
                    steps.push(FlowStep::Use(
                        Storage::Register(register.name.clone()),
                        UseKind::Read,
                    ));
                }
                for register in &opaque.registers {
                    steps.push(FlowStep::Define(
                        Storage::Register(register.name.clone()),
                        false,
                    ));
                }
                (steps, linkage, false)
            }
        }
    }

    fn word(&self) -> u16 {
        self.program.isa.word_bits().unwrap_or(0)
    }

    /// Applies `steps` of the instruction at `index` to `state`: every use sees the
    /// state before the instruction's definitions.
    fn apply(&mut self, index: usize, steps: Vec<FlowStep>, state: &mut State, record: bool) {
        let before = state.clone();
        for step in steps {
            match step {
                FlowStep::Use(storage, kind) => {
                    let definition = self.current(&before, &storage);
                    // One use of a storage per instruction, however often its
                    // transfers read it.
                    if record
                        && !self
                            .uses
                            .iter()
                            .rev()
                            .take_while(|u| u.instruction == index)
                            .any(|u| u.storage == storage && u.kind == kind)
                    {
                        self.uses.push(UseSite {
                            instruction: index,
                            storage,
                            definition,
                            kind,
                        });
                    }
                }
                FlowStep::Define(storage, partial) => {
                    let merges = partial.then(|| self.current(&before, &storage));
                    let key = (index, storage.clone(), false);
                    let id = match self.sites.get(&key) {
                        Some(&id) => {
                            self.definitions[id.0].merges = merges;
                            id
                        }
                        None => {
                            let id = self.define(
                                storage.clone(),
                                DefinitionSite::Instruction(index),
                                merges,
                            );
                            self.sites.insert(key, id);
                            id
                        }
                    };
                    state.insert(storage, id);
                }
                FlowStep::Clobber(storage, guarded) => {
                    let merges = guarded.then(|| self.current(&before, &storage));
                    let key = (index, storage.clone(), true);
                    let id = match self.sites.get(&key) {
                        Some(&id) => {
                            self.definitions[id.0].merges = merges;
                            id
                        }
                        None => {
                            let id =
                                self.define(storage.clone(), DefinitionSite::Call(index), merges);
                            self.sites.insert(key, id);
                            id
                        }
                    };
                    state.insert(storage, id);
                }
            }
        }
    }

    fn run_block(&mut self, block: BlockId, mut state: State, record: bool) -> State {
        let mut pending: Option<(usize, Vec<FlowStep>)> = None;
        for index in self.graph.block(block).instructions.clone() {
            let (steps, linkage, delay) = self.steps(index);
            self.apply(index, steps, &mut state, record);
            // A delay slot runs before the call or return it follows takes effect.
            if let Some((at, linkage)) = pending.take() {
                self.apply(at, linkage, &mut state, record);
            }
            if delay {
                pending = Some((index, linkage));
            } else {
                self.apply(index, linkage, &mut state, record);
            }
        }
        if let Some((at, linkage)) = pending {
            self.apply(at, linkage, &mut state, record);
        }
        state
    }

    /// The state on entry to `block`: each storage's definition along every
    /// predecessor, or a phi where they differ.
    fn join(&mut self, block: BlockId, out: &HashMap<BlockId, State>) -> State {
        let mut incoming: Vec<State> = self
            .predecessors
            .get(&block)
            .into_iter()
            .flatten()
            .filter_map(|from| out.get(from).cloned())
            .collect();
        if Some(&block) == self.blocks.first() {
            incoming.push(State::new());
        }
        let keys: Vec<Storage> = incoming
            .iter()
            .flat_map(|state| state.keys().cloned())
            .collect::<std::collections::BTreeSet<_>>()
            .into_iter()
            .collect();
        let mut joined = State::new();
        for storage in keys {
            let reaching: Vec<DefinitionId> = incoming
                .iter()
                .map(|state| state.get(&storage).copied())
                .map(|id| id.unwrap_or_else(|| self.entry(&storage)))
                .collect();
            let first = reaching[0];
            let id = if reaching.iter().all(|&id| id == first) {
                first
            } else {
                self.phi(block, &storage)
            };
            if id != self.entry(&storage) {
                joined.insert(storage, id);
            }
        }
        joined
    }

    fn phi(&mut self, block: BlockId, storage: &Storage) -> DefinitionId {
        if let Some(&id) = self.phis.get(&(block, storage.clone())) {
            return id;
        }
        let site = DefinitionSite::Phi {
            block,
            operands: Vec::new(),
        };
        let id = self.define(storage.clone(), site, None);
        self.phis.insert((block, storage.clone()), id);
        id
    }

    /// Runs data flow to a fixed point, then records every use, fills in each phi's
    /// operands, and removes phis that turned out to choose between one definition.
    pub(crate) fn build(mut self) -> Self {
        // Every slot's width first, so overlapping accesses are seen from the start.
        for &block in self.blocks {
            for index in self.graph.block(block).instructions.clone() {
                self.steps(index);
            }
        }
        let mut out: HashMap<BlockId, State> = HashMap::new();
        loop {
            let mut changed = false;
            for &block in self.blocks {
                let state = self.join(block, &out);
                let state = self.run_block(block, state, false);
                if out.get(&block) != Some(&state) {
                    out.insert(block, state);
                    changed = true;
                }
            }
            if !changed {
                break;
            }
        }
        for &block in self.blocks {
            let state = self.join(block, &out);
            self.run_block(block, state, true);
        }
        let phis: Vec<((BlockId, Storage), DefinitionId)> = self
            .phis
            .iter()
            .map(|(key, &id)| (key.clone(), id))
            .collect();
        for ((block, storage), id) in phis {
            let mut operands = Vec::new();
            if Some(&block) == self.blocks.first() {
                operands.push(PhiOperand {
                    from: None,
                    definition: self.entry(&storage),
                });
            }
            let predecessors = self.predecessors.get(&block).cloned().unwrap_or_default();
            for from in predecessors {
                if let Some(state) = out.get(&from) {
                    let definition = match state.get(&storage) {
                        Some(&definition) => definition,
                        None => self.entry(&storage),
                    };
                    operands.push(PhiOperand {
                        from: Some(from),
                        definition,
                    });
                }
            }
            self.definitions[id.0].site = DefinitionSite::Phi { block, operands };
        }
        self.simplify();
        self
    }

    /// Replaces each phi whose operands, besides itself, are one definition by that
    /// definition, then renumbers the definitions that remain.
    fn simplify(&mut self) {
        let mut replaced: HashMap<DefinitionId, DefinitionId> = HashMap::new();
        let resolve = |replaced: &HashMap<DefinitionId, DefinitionId>, mut id: DefinitionId| {
            while let Some(&next) = replaced.get(&id) {
                id = next;
            }
            id
        };
        loop {
            let mut changed = false;
            for definition in &self.definitions {
                if replaced.contains_key(&definition.id) {
                    continue;
                }
                let DefinitionSite::Phi { operands, .. } = &definition.site else {
                    continue;
                };
                let mut sources = operands
                    .iter()
                    .map(|operand| resolve(&replaced, operand.definition))
                    .filter(|&source| source != definition.id);
                let Some(first) = sources.next() else {
                    continue;
                };
                if sources.all(|source| source == first) {
                    replaced.insert(definition.id, first);
                    changed = true;
                }
            }
            if !changed {
                break;
            }
        }
        let mut renumber = HashMap::new();
        let mut kept = Vec::new();
        for definition in std::mem::take(&mut self.definitions) {
            if replaced.contains_key(&definition.id) {
                continue;
            }
            renumber.insert(definition.id, DefinitionId(kept.len()));
            kept.push(definition);
        }
        let map = |id: DefinitionId| renumber[&resolve(&replaced, id)];
        for definition in &mut kept {
            definition.id = map(definition.id);
            definition.merges = definition.merges.map(map);
            if let DefinitionSite::Phi { operands, .. } = &mut definition.site {
                for operand in operands {
                    operand.definition = map(operand.definition);
                }
            }
        }
        for use_site in &mut self.uses {
            use_site.definition = map(use_site.definition);
        }
        self.definitions = kept;
    }
}
