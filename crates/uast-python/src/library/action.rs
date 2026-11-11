/// What an argparse argument does when it is given.
#[derive(Debug, Clone, PartialEq)]
pub(crate) enum Action {
    Store,
    StoreConst,
    StoreTrue,
    StoreFalse,
    Append,
    AppendConst,
    Extend,
    Count,
    Help,
    Version,
}
