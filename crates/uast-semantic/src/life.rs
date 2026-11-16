use crate::life_walk::LifeWalk;
use crate::{Expression, Statement};

/// Where an owner stands as the statements after its binding run: whether
/// it still holds its value.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum Life {
    /// It holds its value.
    Held,
    /// Its value was moved out of it on some path here.
    Moved,
    /// Nothing runs from here: the function returned, or left a loop.
    Left,
}

impl Life {
    /// How the owner stands after `body`, the statements that follow its
    /// binding in its block; none when it is not seen to be moved at most
    /// once on every path and never used after. `moves` says whether an
    /// expression moves the owner out, `uses` whether one uses it some
    /// other way, and `named` whether a statement names it as what it
    /// binds or writes. A move inside a loop, or anywhere near a jump, is
    /// not followed.
    pub(crate) fn after(
        body: &[Statement],
        moves: &dyn Fn(&Expression) -> bool,
        uses: &dyn Fn(&Expression) -> bool,
        named: &dyn Fn(&str) -> bool,
        stores: &dyn Fn(&Statement) -> bool,
    ) -> Option<Life> {
        let mut jumps = false;
        crate::names::each_statement(body, &mut |statement| {
            jumps |= matches!(statement, Statement::Goto { .. } | Statement::Label { .. });
        });
        let walk = LifeWalk {
            moves,
            uses,
            named,
            jumps,
            absent: &|_| None,
            stores,
        };
        walk.block(body, Life::Held, false)
    }

    /// Whether every path through `body`, a function's whole body, moves
    /// the owner out before the function returns or ends, but for the
    /// paths `absent` finds it holding nothing on: it says whether a
    /// condition holds exactly when the owner holds nothing (true) or
    /// exactly when it holds its value (false).
    pub(crate) fn always(
        body: &[Statement],
        moves: &dyn Fn(&Expression) -> bool,
        absent: &dyn Fn(&Expression) -> Option<bool>,
        stores: &dyn Fn(&Statement) -> bool,
    ) -> bool {
        let none = |_: &Expression| false;
        let walk = LifeWalk {
            moves,
            uses: &none,
            named: &|_| false,
            jumps: false,
            absent,
            stores,
        };
        walk.surely(body) == Some(true)
    }
}
