//! How a pattern searches after an empty match, where Python (3.7 on)
//! takes the first way the pattern matches that is not empty there.

use crate::library::py_regex::Spans;
use fancy_regex::{Assertion, Expr, Regex};
use regex_automata::nfa::thompson::pikevm::{Cache, PikeVM};
use regex_automata::nfa::thompson::{Builder, NFA, State, Transition};
use regex_automata::util::primitives::StateID;
use regex_automata::{Anchored, Input};
use std::cell::RefCell;

/// The search after an empty match, made for one pattern.
pub(crate) enum Advancing {
    /// A pattern the engine runs without going back into it: its ways of
    /// matching at a place, ordered as Python orders them, kept only
    /// where they take something. The automaton is the pattern's own with
    /// each state twice, before and after anything is taken, and the
    /// match only after: it runs as far as the pattern's own search does,
    /// over any length of text.
    Taking { vm: PikeVM, cache: RefCell<Cache> },
    /// A pattern the engine backtracks through anyway: the pattern
    /// followed by `(?!\G)`. The engine's `\G` holds only where the search
    /// started, so a match that ends there started there and took nothing.
    Backtracking(Regex),
}

impl Advancing {
    /// The search for `pattern` (the engine's syntax, its flags first);
    /// `backtracking` makes the engine's regex for it followed by `(?!\G)`.
    pub(crate) fn new(
        pattern: &str,
        backtracking: impl FnOnce(&str) -> Result<Regex, String>,
    ) -> Result<Advancing, String> {
        let tree = Expr::parse_tree(pattern).map_err(|e| e.to_string())?;
        if !easy(&tree.expr) {
            return backtracking(&format!("{pattern}(?!\\G)")).map(Advancing::Backtracking);
        }
        // The pattern as the engine hands it to regex-automata.
        let mut cooked = String::new();
        tree.expr.to_str(&mut cooked, 0);
        let nfa = NFA::new(&cooked).map_err(|e| e.to_string())?;
        let vm = PikeVM::new_from_nfa(taking(&nfa)?).map_err(|e| e.to_string())?;
        let cache = RefCell::new(vm.create_cache());
        Ok(Advancing::Taking { vm, cache })
    }

    /// For a pattern run without going back into it, the first way it
    /// matches at byte `pos` of `haystack` that takes something there.
    pub(crate) fn taking_at(&self, haystack: &str, pos: usize) -> Option<Spans> {
        let Advancing::Taking { vm, cache } = self else {
            return None;
        };
        let input = Input::new(haystack)
            .span(pos..haystack.len())
            .anchored(Anchored::Yes);
        let mut caps = vm.create_captures();
        vm.search(&mut cache.borrow_mut(), &input, &mut caps);
        caps.is_match().then(|| {
            (0..caps.group_len())
                .map(|n| caps.get_group(n).map(|span| (span.start, span.end)))
                .collect()
        })
    }
}

/// Whether the engine hands `expr` whole to regex-automata, which never
/// goes back into a pattern. Anything else is taken as backtracked.
fn easy(expr: &Expr) -> bool {
    match expr {
        Expr::Empty | Expr::Any { .. } | Expr::Literal { .. } | Expr::Delegate { .. } => true,
        Expr::Assertion(assertion) => matches!(
            assertion,
            Assertion::StartText
                | Assertion::EndText
                | Assertion::StartLine { .. }
                | Assertion::EndLine { .. }
        ),
        Expr::Concat(children) | Expr::Alt(children) => children.iter().all(easy),
        Expr::Group(child) => easy(child),
        Expr::Repeat { child, .. } => easy(child),
        _ => false,
    }
}

/// `nfa` matching only where it took something: each state twice, at
/// `2 * id` before anything is taken and at `2 * id + 1` after, a byte
/// leading to the second, and the match only there. Its states keep their
/// order, so its ways of matching keep theirs.
fn taking(nfa: &NFA) -> Result<NFA, String> {
    let at = |sid: StateID, taken: bool| {
        StateID::new(2 * sid.as_usize() + usize::from(taken)).map_err(|e| e.to_string())
    };
    let moved = |trans: &Transition| -> Result<Transition, String> {
        Ok(Transition {
            next: at(trans.next, true)?,
            ..*trans
        })
    };
    let mut builder = Builder::new();
    builder.set_utf8(nfa.is_utf8());
    builder.set_look_matcher(nfa.look_matcher().clone());
    builder.start_pattern().map_err(|e| e.to_string())?;
    for (n, state) in nfa.states().iter().enumerate() {
        for taken in [false, true] {
            let added = match state {
                State::ByteRange { trans } => builder.add_range(moved(trans)?),
                State::Sparse(sparse) => {
                    let transitions = sparse
                        .transitions
                        .iter()
                        .map(moved)
                        .collect::<Result<_, _>>()?;
                    builder.add_sparse(transitions)
                }
                State::Dense(dense) => {
                    let mut transitions: Vec<Transition> = Vec::new();
                    for (byte, &next) in (0..=u8::MAX).zip(dense.transitions.iter()) {
                        if next == StateID::ZERO {
                            continue;
                        }
                        match transitions.last_mut() {
                            Some(last) if last.next == next && last.end + 1 == byte => {
                                last.end = byte;
                            }
                            _ => transitions.push(Transition {
                                start: byte,
                                end: byte,
                                next,
                            }),
                        }
                    }
                    let transitions = transitions.iter().map(moved).collect::<Result<_, _>>()?;
                    builder.add_sparse(transitions)
                }
                State::Look { look, next } => builder.add_look(at(*next, taken)?, *look),
                State::Union { alternates } => {
                    let alternates = alternates
                        .iter()
                        .map(|&alt| at(alt, taken))
                        .collect::<Result<_, _>>()?;
                    builder.add_union(alternates)
                }
                State::BinaryUnion { alt1, alt2 } => {
                    builder.add_union(vec![at(*alt1, taken)?, at(*alt2, taken)?])
                }
                State::Capture {
                    next,
                    pattern_id,
                    group_index,
                    slot,
                } => {
                    let next = at(*next, taken)?;
                    let opens = nfa
                        .group_info()
                        .slots(*pattern_id, group_index.as_usize())
                        .is_some_and(|(start, _)| start == slot.as_usize());
                    if opens {
                        builder.add_capture_start(next, group_index.as_u32(), None)
                    } else {
                        builder.add_capture_end(next, group_index.as_u32())
                    }
                }
                State::Match { .. } if taken => builder.add_match(),
                State::Match { .. } | State::Fail => builder.add_fail(),
            }
            .map_err(|e| e.to_string())?;
            if added != at(StateID::new(n).map_err(|e| e.to_string())?, taken)? {
                return Err("the automaton's states were not numbered in order".to_string());
            }
        }
    }
    let start = at(nfa.start_anchored(), false)?;
    builder.finish_pattern(start).map_err(|e| e.to_string())?;
    builder.build(start, start).map_err(|e| e.to_string())
}
