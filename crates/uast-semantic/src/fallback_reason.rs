use serde::{Deserialize, Serialize};
use std::fmt;

/// Why [`Program::infer_references`](crate::Program::infer_references) left
/// a pointer as the address it was: the evidence that it is a reference to
/// one value was missing, in this way.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub enum FallbackReason {
    /// The frontend did not say what it points at, or what it points at has
    /// no layout.
    NoTarget,
    /// Its name is bound more than once in its function, so a use of the
    /// name is not known to be a use of it.
    Rebound,
    /// It is assigned, so it does not reach one value throughout.
    Assigned,
    /// It is used as a number or as an address in its own right: stored,
    /// returned, compared, moved by an amount that is not a constant, or
    /// passed where an address is expected.
    Escapes,
    /// It reads or writes bytes that are not exactly one part of its target.
    OutsideTarget,
    /// It reads or writes a value wider than a byte with its bytes in the
    /// order a variable does not hold them in, so the value read is not
    /// the value the variable holds.
    ByteOrder,
    /// It is the address of a part of a record whose fields overlap, which
    /// another field of the record reaches too.
    Overlapping,
    /// It holds an allocation whose release is not seen to come at most
    /// once on every path, with no use of it after: the release is in a
    /// loop or near a jump, or something names it afterwards.
    Released,
    /// It holds what a function of the program returned, and that function
    /// is not seen to return an owner on every path to every caller.
    Giver,
    /// The function's own address is taken, so calls of it are not all known.
    FunctionAddressed,
    /// A call passes it an address that is not known to be of one variable
    /// of the caller, used for nothing else.
    CallerAddress,
    /// A call passes the variable it reaches a second time, or uses that
    /// variable in another argument.
    Aliased,
    /// Its function may be called from where the calls are not seen, with
    /// another of its pointers reaching the same value or a part of it,
    /// or an address the call reaches some other way (one a global or
    /// memory holds), and one of the two writes.
    CallersMayAlias,
    /// It is the address of a variable whose address is also used some
    /// other way, so the variable is not reached through references alone.
    SharedVariable,
    /// It reaches several values one after another and its function may
    /// be called from where the calls are not seen: such a caller gives
    /// an address with no count of the values behind it.
    Uncounted,
    /// It is a field of a record the program copies whole, takes the
    /// address of, or shares with callers that are not seen: were the
    /// field an owner, the record could be none of these.
    Copied,
    /// It is a reference to text that was asked to be UTF-8 and stays
    /// bytes that end at a zero: text it is given is not well-formed
    /// UTF-8, or it shares its text with a parameter that holds bytes.
    Encoding,
    /// The program with the references in place did not pass its check,
    /// with no interface made and no field an owner either, and nothing
    /// was changed.
    Unchecked,
    /// The program with the interfaces a frontend states made of the
    /// functions that find a record by its number did not pass its
    /// check: this interface, named, is not made, and the rest is
    /// inferred as if nothing were stated of it. Where the faults were
    /// found in some interfaces alone, it is one of them, and the others
    /// are made; otherwise none of those stated is.
    InterfaceUnchecked,
    /// This interface, named, is not made, and the rest is inferred as
    /// if nothing were stated of it, because another is not made, whose
    /// methods then take an address, and the next inference would make
    /// an address that reaches a record of this one: of a value lent as
    /// the other, or passed on to where such an address goes, that holds
    /// or reaches one, or of a value lent as this one there. It is left
    /// with the other at once, and not found the next time the
    /// references are inferred.
    InterfaceReached,
    /// The program with the fields that may own what they hold made
    /// owners did not pass its check: this field, of its record, is not
    /// made one, nor is any other, and the rest is inferred with none.
    OwnerUnchecked,
    /// It is a value of a record that says which record it is by a number
    /// it holds, and it is lent as the interface the record implements
    /// where the number is not shown to have been written and to have
    /// stayed. The functions that find a record by its number then do
    /// what no reference to an interface does, so the interface its
    /// record implements is not made of them; the program's other
    /// interfaces are.
    Unnumbered,
    /// It holds a record that says which record it is by a number, or
    /// reaches one, and it is reached as bytes: at an address made of
    /// it, or by what the program does not define and is given it. The
    /// number may then be written where no statement names it, so the
    /// interface that record implements is not made of the functions
    /// that find a record by its number; the program's other interfaces
    /// are.
    Exposed,
    /// It is, or reaches, a value of a record that says which record it
    /// is by a number, and the number is written there as something
    /// other than that record's number, or its field is reached in a
    /// way that is no write of that number: borrowed, addressed, moved
    /// or measured, or left out of the record written whole. A value of
    /// the record may then hold another number than its own, so the
    /// interface the record implements is not made of the functions
    /// that find a record by its number; the program's other interfaces
    /// are.
    Renumbered,
    /// An initializer that fills a variable is not one a constructor is
    /// made of: its first parameter is no borrow that writes its record
    /// and always reaches one, its other parameters are not all taken
    /// plainly by position, or it gives a value.
    InitializerShape,
    /// An initializer that fills a variable may keep the borrow of it it
    /// is given past the call, where a constructor's own variable would
    /// have ended.
    BorrowKept,
    /// An initializer that fills a variable fills a record that holds an
    /// owner and has no finalizer, which no function gives back.
    OwnerHeld,
    /// An initializer that fills a variable takes an owner, which a
    /// constructor would have to hand on.
    OwnerTaken,
    /// The program with the constructor made of an initializer did not
    /// pass its check.
    ConstructorUnchecked,
}

impl fmt::Display for FallbackReason {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(match self {
            Self::NoTarget => "what it points at is not stated",
            Self::Rebound => "its name is bound more than once",
            Self::Assigned => "it is assigned",
            Self::Escapes => "it is used as an address in its own right",
            Self::OutsideTarget => "it reaches bytes that are not one part of its target",
            Self::ByteOrder => {
                "it reads or writes bytes in the order a variable does not hold them in"
            }
            Self::Overlapping => "it reaches a part of a record whose fields overlap",
            Self::Released => "its release is not seen to be its last use on every path",
            Self::Giver => "the function it comes from is not seen to always return an owner",
            Self::FunctionAddressed => "the address of its function is taken",
            Self::CallerAddress => "a call passes an address not known to be of one variable",
            Self::Aliased => "a call uses the variable it reaches twice",
            Self::CallersMayAlias => {
                "an unseen caller may pass the value another pointer reaches, and one writes"
            }
            Self::SharedVariable => "the variable it reaches is reached some other way too",
            Self::Uncounted => "an unseen caller gives no count of the values it reaches",
            Self::Copied => "its record is copied whole, or reached by address",
            Self::Encoding => "text it is given or gives on is not known to be UTF-8",
            Self::Unchecked => "the program with references did not pass its check",
            Self::InterfaceUnchecked => {
                "the program with the interface made did not pass its check"
            }
            Self::InterfaceReached => {
                "where an interface whose methods take an address is not made, an address reaches one of its records"
            }
            Self::OwnerUnchecked => "the program with the field an owner did not pass its check",
            Self::Unnumbered => {
                "it is lent as an interface where its record's number is not shown to be written"
            }
            Self::Exposed => {
                "it holds or reaches a record's number where an address, or what the program does not define, reaches its bytes"
            }
            Self::Renumbered => {
                "its record's number is written as another, or its field is reached otherwise than by a write of the number"
            }
            Self::InitializerShape => {
                "it does not take a borrow that writes its record first, the rest by position, and give nothing"
            }
            Self::BorrowKept => "it may keep the borrow of what it fills past the call",
            Self::OwnerHeld => "its record holds an owner and has no finalizer, so none is given back",
            Self::OwnerTaken => "it takes an owner, which a constructor would hand on",
            Self::ConstructorUnchecked => "the program with its constructor did not pass its check",
        })
    }
}
