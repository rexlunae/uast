use rspirv::binary::{Consumer, ParseAction};
use rspirv::dr::{Instruction, ModuleHeader};

/// What a SPIR-V parse yields, in the order the words hold it: the module's header,
/// then each instruction.
#[derive(Default)]
pub(crate) struct SpirvCollector {
    pub(crate) header: Option<ModuleHeader>,
    pub(crate) instructions: Vec<Instruction>,
}

impl Consumer for SpirvCollector {
    fn initialize(&mut self) -> ParseAction {
        ParseAction::Continue
    }

    fn finalize(&mut self) -> ParseAction {
        ParseAction::Continue
    }

    fn consume_header(&mut self, header: ModuleHeader) -> ParseAction {
        self.header = Some(header);
        ParseAction::Continue
    }

    fn consume_instruction(&mut self, instruction: Instruction) -> ParseAction {
        self.instructions.push(instruction);
        ParseAction::Continue
    }
}
