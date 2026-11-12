use super::*;

pub enum State {
    Items(VecDeque<Value>),
    Count {
        next: i128,
        end: Option<i128>,
        step: i128,
    },
    Chars {
        next: u32,
        end: u32,
    },
    /// The program's own iterator: an object with a `next` method.
    Program(Value),
    Map(Value, Value),
    Filter(Value, Value),
    FilterMap(Value, Value),
    MapWhile(Value, Value, bool),
    FlatMap(Value, Option<Value>, Option<Value>),
    Enumerate(Value, i128),
    Zip(Value, Value),
    Chain(Value, Value, bool),
    Skip(Value, usize),
    Take(Value, usize),
    TakeWhile(Value, Value, bool),
    SkipWhile(Value, Value, bool),
    StepBy(Value, usize, bool),
    Peekable(Value, Option<Option<Value>>),
    Inspect(Value, Value),
    Scan(Value, Value, Value),
    Once(Option<Value>),
    Repeat(Value),
    FromFn(Value),
    Successors(Option<Value>, Value),
    Cycle(Value, Vec<Value>, usize, bool),
}
