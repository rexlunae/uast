//! Values the machine could not give, for a platform other than its own
//! ([`crate::Settings::elsewhere`]): how they go through the evaluation,
//! and how they are left out of what it gives.
use crate::{
    Error,
    frame::Frame,
    loader::Loader,
    value::{Members, Value},
};
use std::rc::Rc;
use uast_core::NodeId;

/// The functions that only compute a value from their arguments: given an
/// unknown one, they give an unknown value, with the machine's answer
/// computed from the machine's.
const COMPUTING: &[&str] = &[
    "exec_script",
    "expand_directory",
    "filter_exclude",
    "filter_include",
    "filter_labels_exclude",
    "filter_labels_include",
    "get_label_info",
    "get_path_info",
    "get_target_outputs",
    "getenv",
    "label_matches",
    "len",
    "path_exists",
    "process_file_template",
    "read_file",
    "rebase_path",
    "split_list",
    "string_hash",
    "string_join",
    "string_replace",
    "string_split",
];

impl Loader<'_> {
    /// Notes what the evaluation went on without, at node `at`.
    pub(crate) fn note_unknown(&self, frame: &Frame, at: NodeId, what: &str) {
        let place = self.error_at(frame, at, what);
        self.unknown.borrow_mut().insert(place.to_string());
    }

    /// The unknown value made from `values`, at least one of them unknown:
    /// unknown for the first one's reason, with what `compute` makes of
    /// the machine's answers when every value has one.
    pub(crate) fn unknown_of(
        &self,
        values: &[&Value],
        compute: impl FnOnce(&Self, &[Value]) -> Result<Value, Error>,
    ) -> Value {
        let why = values
            .iter()
            .find_map(|v| v.unknown_in())
            .unwrap_or_else(|| Rc::from("unknown"));
        let machine = values
            .iter()
            .map(|v| v.machine())
            .collect::<Option<Vec<_>>>()
            .and_then(|m| compute(self, &m).ok());
        Value::unknown(&why, machine)
    }

    /// The call of `name` with arguments `args`, when it is a function
    /// that computes from its arguments and one of them is unknown: its
    /// unknown value. Otherwise the arguments are kept for the call to
    /// take, so that each is evaluated once.
    pub(crate) fn computed_from_unknown(
        &mut self,
        frame: &Frame,
        scope: &crate::scope::Scope,
        id: NodeId,
        name: &str,
        args: &[NodeId],
        block: Option<NodeId>,
    ) -> Result<Option<Value>, Error> {
        if !COMPUTING.contains(&name) {
            return Ok(None);
        }
        let mut values = Vec::with_capacity(args.len());
        for &a in args {
            values.push(self.eval(frame, scope, a)?);
        }
        let file = Rc::as_ptr(&frame.file) as usize;
        if !values.iter().any(|v| v.unknown_in().is_some()) {
            for (&a, v) in args.iter().zip(values) {
                self.given.insert((file, a), v);
            }
            return Ok(None);
        }
        let refs: Vec<&Value> = values.iter().collect();
        let why = refs.iter().find_map(|v| v.unknown_in());
        let machine: Option<Vec<Value>> = values.iter().map(Value::machine).collect();
        let result = match machine {
            Some(machine) => {
                for (&a, v) in args.iter().zip(machine) {
                    self.given.insert((file, a), v);
                }
                let result = self.call_named(frame, scope, id, name, args, block).ok();
                for &a in args {
                    self.given.remove(&(file, a));
                }
                result
            }
            None => None,
        };
        Ok(Some(Value::unknown(
            why.as_deref().unwrap_or("unknown"),
            result,
        )))
    }

    /// The variables a target, config or tool sets, as the build graph
    /// takes them: an unknown value as the machine has it, or, when the
    /// machine has no answer, left out (an item of a list, or the whole
    /// variable), with a note.
    pub(crate) fn settle(&self, frame: &Frame, at: NodeId, values: Members) -> Members {
        let mut out = Members::new();
        for (name, value) in values {
            if value.unknown_in().is_none() {
                out.insert(name, value);
                continue;
            }
            if let Some(why) = value.unknown_in()
                && value.machine().is_none()
            {
                self.note_unknown(frame, at, &format!("{name} left without {why}"));
            }
            if let Some(v) = self.settled(&value) {
                out.insert(name, v);
            }
        }
        out
    }

    /// `value` as the machine has it; a list without the items the
    /// machine has no answer for.
    pub(crate) fn settled(&self, value: &Value) -> Option<Value> {
        match value {
            Value::Unknown(u) => u.machine.as_ref().and_then(|m| self.settled(m)),
            Value::List(items) => {
                let mut out = Vec::with_capacity(items.len());
                for item in items.iter() {
                    match (item, self.settled(item)) {
                        // An unknown list in a list is its items, as `+=`
                        // would have made it.
                        (Value::Unknown(_), Some(Value::List(answer))) => {
                            out.extend(answer.iter().cloned())
                        }
                        (_, Some(v)) => out.push(v),
                        (_, None) => {}
                    }
                }
                Some(Value::list(out))
            }
            Value::Scope(members, caller) if value.unknown_in().is_some() => {
                let members = members
                    .iter()
                    .filter_map(|(k, v)| Some((k.clone(), self.settled(v)?)))
                    .collect();
                Some(Value::Scope(Rc::new(members), *caller))
            }
            other => Some(other.clone()),
        }
    }
}
