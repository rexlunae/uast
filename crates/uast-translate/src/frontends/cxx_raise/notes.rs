use super::unkept::Unkept;
use std::collections::HashSet;
use std::path::Path;
use uast_semantic::Fallback;

/// What a C++ program's raising left as the lowering wrote it, each with its
/// reason.
#[derive(Debug, Default)]
pub(crate) struct Notes {
    /// Why no class of the program was kept, where none was.
    pub(crate) unkept: Option<String>,
    /// Whether the lowering with classes kept was run and failed.
    pub(crate) failed: bool,
    /// Each class the program defines that is not kept as a record or an
    /// interface.
    pub(crate) bytes: Vec<Unkept>,
    /// Each class that could have been kept and was left as bytes, and why.
    pub(crate) declined: Vec<String>,
    /// Each pointer, field or interface the inference left as it was.
    pub(crate) stayed: Vec<Fallback>,
    /// Each class whose destructor stays a method the program calls.
    pub(crate) destructors: Vec<String>,
}

const UNKEPT: &str = "No class is kept";

impl Notes {
    /// How many things were left as they were.
    pub(crate) fn len(&self) -> usize {
        usize::from(self.unkept.is_some())
            + self.bytes.len()
            + self.declined.len()
            + self.stayed.len()
            + self.destructors.len()
    }

    /// The crate's `MIGRATION.md`: how it was made, then each thing left as
    /// it was, with why.
    #[allow(dead_code)]
    pub(crate) fn markdown(&self, sources: &[String], root: Option<&Path>) -> String {
        let named = sources
            .iter()
            .map(|s| format!("`{s}`"))
            .collect::<Vec<_>>()
            .join(", ");
        let mut text = format!(
            "# C++ lowered through uast::semantic\n\n\
             Generated from {named} by the C++ frontend (`uast-cxx`) through checked \
             uast::semantic IR, raised to Rust by `uast-rustgen`; no model was used. The \
             program is what `main` reaches: what it returns is the exit status, and code it \
             does not reach is not written.\n\n\
             A class whose layout is that of a record of its fields is a `struct`, and its \
             member functions are that struct's own `impl`; a class of pure virtual \
             functions is a `trait`, each class derived from it implements it, and a pointer \
             or reference to it is `&dyn` or `&mut dyn` of it. A pointer the program uses as \
             a reference to one value is a reference. A constructor that fills a fresh \
             variable is `T::new`; a destructor run where every object of its class ends \
             with its scope is `Drop`. What is not shown to compute the same as the C++ is \
             left as the lowering wrote it: a class as bytes at its Itanium offsets, a \
             pointer as an address, an interface as the functions that dispatch on it.\n"
        );
        if self.len() == 0 {
            text.push_str(
                "\nNothing was left so: every class is kept, and every pointer that could be a reference is one.\n",
            );
            return text;
        }
        for (title, items) in self.sections(root) {
            if title == UNKEPT {
                text.push_str(&format!("\n## {title}\n\n{}\n", items.join("\n\n")));
                continue;
            }
            text.push_str(&format!("\n## {title}\n\n"));
            for item in items {
                text.push_str(&format!("- {item}\n"));
            }
        }
        text
    }

    /// Each kind of thing left as it was, titled, with each thing once.
    fn sections(&self, root: Option<&Path>) -> Vec<(&'static str, Vec<String>)> {
        let mut sections = vec![];
        let mut list = |title: &'static str, items: Vec<String>| {
            let mut seen = HashSet::new();
            let items: Vec<String> = items
                .into_iter()
                .filter(|item| seen.insert(item.clone()))
                .collect();
            if !items.is_empty() {
                sections.push((title, items));
            }
        };
        list(UNKEPT, self.unkept.iter().cloned().collect());
        list(
            "Classes left as bytes",
            self.bytes
                .iter()
                .map(|class| class.sentence(root))
                .chain(self.declined.iter().cloned())
                .collect(),
        );
        let (initializers, stayed): (Vec<_>, Vec<_>) = self
            .stayed
            .iter()
            .partition(|fallback| initializer(fallback));
        list(
            "Pointers and interfaces left as they were",
            stayed.iter().map(ToString::to_string).collect(),
        );
        list(
            "Constructors left as initializers",
            initializers.iter().map(ToString::to_string).collect(),
        );
        list(
            "Destructors left as methods",
            self.destructors
                .iter()
                .map(|class| {
                    format!(
                        "`{class}`: its destructor stays a method the program calls where C++ \
                         ends each object, since those calls are not seen to be exactly the \
                         ones `Drop` would run"
                    )
                })
                .collect(),
        );
        sections
    }

    /// Each thing left as it was, one line each, with the kind it is first.
    pub(crate) fn lines(&self, root: Option<&Path>) -> Vec<String> {
        self.sections(root)
            .into_iter()
            .flat_map(|(title, items)| {
                items
                    .into_iter()
                    .map(move |item| format!("C++, {}: {item}", title.to_lowercase()))
            })
            .collect()
    }
}

/// Whether `fallback` is an initializer `construct` made no constructor of.
fn initializer(fallback: &Fallback) -> bool {
    use uast_semantic::FallbackReason as Reason;
    matches!(
        fallback.reason,
        Reason::InitializerShape
            | Reason::BorrowKept
            | Reason::OwnerHeld
            | Reason::OwnerTaken
            | Reason::ConstructorUnchecked
    )
}
