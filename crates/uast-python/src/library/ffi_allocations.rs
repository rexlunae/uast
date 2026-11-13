//! Managed storage that confined ctypes code may address. Never trust an
//! owner supplied by Python to establish an arbitrary address's validity.
use super::ffi_memory::FfiMemory;
use std::collections::BTreeMap;
use std::rc::{Rc, Weak};
use uast_eval::Value;

#[derive(Default)]
pub(crate) struct FfiAllocations {
    memory: BTreeMap<usize, Weak<FfiMemory>>,
    objects: BTreeMap<usize, Weak<Value>>,
}

impl FfiAllocations {
    pub fn register(&mut self, memory: &Rc<FfiMemory>) {
        if memory.owns_storage() {
            self.memory
                .insert(memory.pointer.as_ptr() as usize, Rc::downgrade(memory));
        }
        if self.memory.len().is_multiple_of(256) {
            self.memory.retain(|_, value| value.strong_count() != 0);
            self.objects.retain(|_, value| value.strong_count() != 0);
        }
    }

    pub fn range(&self, address: usize, size: usize) -> Option<Rc<FfiMemory>> {
        let end = address.checked_add(size)?;
        let (&base, memory) = self
            .memory
            .range(..=address)
            .rev()
            .find_map(|(base, memory)| memory.upgrade().map(|memory| (base, memory)))?;
        (end <= base.checked_add(memory.size)?).then_some(memory)
    }

    pub fn register_object(&mut self, value: &Rc<Value>) -> usize {
        let address = Rc::as_ptr(value) as usize;
        self.objects.insert(address, Rc::downgrade(value));
        address
    }

    pub fn object(&self, address: usize) -> Option<Rc<Value>> {
        self.objects.get(&address)?.upgrade()
    }
}
