//! The named symbols of LaTeX math mode.

use crate::SymbolRole;

/// One named symbol of LaTeX math mode: the command name without its
/// backslash, the character or name it writes, and what it is in the layout.
///
/// The table covers the symbols of plain TeX, LaTeX, `amsmath` and `amssymb`
/// that formulas in papers and on the web use; commands with arguments
/// (`\frac`, `\sqrt`, accents, fonts) are the reader's, not the table's.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub struct LatexSymbol {
    name: &'static str,
    value: &'static str,
    role: SymbolRole,
}

impl LatexSymbol {
    const fn new(name: &'static str, value: &'static str, role: SymbolRole) -> Self {
        Self { name, value, role }
    }

    /// The command name, without its backslash.
    pub const fn name(self) -> &'static str {
        self.name
    }

    /// The character, or for a function the name, the command writes.
    pub const fn value(self) -> &'static str {
        self.value
    }

    /// What the command becomes in the layout.
    pub const fn role(self) -> SymbolRole {
        self.role
    }

    /// The symbol a command name (without its backslash) names.
    pub fn lookup(name: &str) -> Option<Self> {
        TABLE
            .binary_search_by(|symbol| symbol.name.cmp(name))
            .ok()
            .map(|index| TABLE[index])
    }

    /// Whether a character is one a command names as an identifier (`∞`,
    /// `∂`, `∅`), so that it is an identifier however it is spelled.
    pub fn names_identifier(character: char) -> bool {
        let mut buffer = [0; 4];
        let spelled = character.encode_utf8(&mut buffer);
        TABLE
            .iter()
            .any(|symbol| symbol.role == SymbolRole::Identifier && symbol.value == spelled)
    }

    /// Every named symbol, sorted by name.
    pub fn all() -> &'static [Self] {
        &TABLE
    }
}

const TABLE: [LatexSymbol; 361] = [
    LatexSymbol::new("Box", "□", SymbolRole::Operator),
    LatexSymbol::new("Cap", "⋒", SymbolRole::Operator),
    LatexSymbol::new("Cup", "⋓", SymbolRole::Operator),
    LatexSymbol::new("Delta", "Δ", SymbolRole::Identifier),
    LatexSymbol::new("Diamond", "◇", SymbolRole::Operator),
    LatexSymbol::new("Downarrow", "⇓", SymbolRole::Operator),
    LatexSymbol::new("Finv", "Ⅎ", SymbolRole::Identifier),
    LatexSymbol::new("Game", "⅁", SymbolRole::Identifier),
    LatexSymbol::new("Gamma", "Γ", SymbolRole::Identifier),
    LatexSymbol::new("Im", "ℑ", SymbolRole::Identifier),
    LatexSymbol::new("Join", "⋈", SymbolRole::Operator),
    LatexSymbol::new("Lambda", "Λ", SymbolRole::Identifier),
    LatexSymbol::new("Leftarrow", "⇐", SymbolRole::Operator),
    LatexSymbol::new("Leftrightarrow", "⇔", SymbolRole::Operator),
    LatexSymbol::new("Longleftarrow", "⟸", SymbolRole::Operator),
    LatexSymbol::new("Longleftrightarrow", "⟺", SymbolRole::Operator),
    LatexSymbol::new("Longrightarrow", "⟹", SymbolRole::Operator),
    LatexSymbol::new("Omega", "Ω", SymbolRole::Identifier),
    LatexSymbol::new("Phi", "Φ", SymbolRole::Identifier),
    LatexSymbol::new("Pi", "Π", SymbolRole::Identifier),
    LatexSymbol::new("Pr", "Pr", SymbolRole::LimitFunction),
    LatexSymbol::new("Psi", "Ψ", SymbolRole::Identifier),
    LatexSymbol::new("Re", "ℜ", SymbolRole::Identifier),
    LatexSymbol::new("Rightarrow", "⇒", SymbolRole::Operator),
    LatexSymbol::new("Sigma", "Σ", SymbolRole::Identifier),
    LatexSymbol::new("Theta", "Θ", SymbolRole::Identifier),
    LatexSymbol::new("Tr", "Tr", SymbolRole::Function),
    LatexSymbol::new("Uparrow", "⇑", SymbolRole::Operator),
    LatexSymbol::new("Updownarrow", "⇕", SymbolRole::Operator),
    LatexSymbol::new("Upsilon", "Υ", SymbolRole::Identifier),
    LatexSymbol::new("Vdash", "⊩", SymbolRole::Operator),
    LatexSymbol::new("Vert", "‖", SymbolRole::Operator),
    LatexSymbol::new("Xi", "Ξ", SymbolRole::Identifier),
    LatexSymbol::new("aleph", "ℵ", SymbolRole::Identifier),
    LatexSymbol::new("alpha", "α", SymbolRole::Identifier),
    LatexSymbol::new("amalg", "⨿", SymbolRole::Operator),
    LatexSymbol::new("angle", "∠", SymbolRole::Operator),
    LatexSymbol::new("approx", "≈", SymbolRole::Operator),
    LatexSymbol::new("approxeq", "≊", SymbolRole::Operator),
    LatexSymbol::new("arccos", "arccos", SymbolRole::Function),
    LatexSymbol::new("arccot", "arccot", SymbolRole::Function),
    LatexSymbol::new("arccsc", "arccsc", SymbolRole::Function),
    LatexSymbol::new("arcsec", "arcsec", SymbolRole::Function),
    LatexSymbol::new("arcsin", "arcsin", SymbolRole::Function),
    LatexSymbol::new("arctan", "arctan", SymbolRole::Function),
    LatexSymbol::new("arg", "arg", SymbolRole::Function),
    LatexSymbol::new("argmax", "argmax", SymbolRole::LimitFunction),
    LatexSymbol::new("argmin", "argmin", SymbolRole::LimitFunction),
    LatexSymbol::new("ast", "∗", SymbolRole::Operator),
    LatexSymbol::new("asymp", "≍", SymbolRole::Operator),
    LatexSymbol::new("backsim", "∽", SymbolRole::Operator),
    LatexSymbol::new("backslash", "\\", SymbolRole::Operator),
    LatexSymbol::new("barwedge", "⊼", SymbolRole::Operator),
    LatexSymbol::new("because", "∵", SymbolRole::Operator),
    LatexSymbol::new("beta", "β", SymbolRole::Identifier),
    LatexSymbol::new("beth", "ℶ", SymbolRole::Identifier),
    LatexSymbol::new("bigcap", "⋂", SymbolRole::Operator),
    LatexSymbol::new("bigcup", "⋃", SymbolRole::Operator),
    LatexSymbol::new("bigodot", "⨀", SymbolRole::Operator),
    LatexSymbol::new("bigoplus", "⨁", SymbolRole::Operator),
    LatexSymbol::new("bigotimes", "⨂", SymbolRole::Operator),
    LatexSymbol::new("bigsqcup", "⨆", SymbolRole::Operator),
    LatexSymbol::new("bigstar", "★", SymbolRole::Operator),
    LatexSymbol::new("bigtriangledown", "▽", SymbolRole::Operator),
    LatexSymbol::new("bigtriangleup", "△", SymbolRole::Operator),
    LatexSymbol::new("biguplus", "⨄", SymbolRole::Operator),
    LatexSymbol::new("bigvee", "⋁", SymbolRole::Operator),
    LatexSymbol::new("bigwedge", "⋀", SymbolRole::Operator),
    LatexSymbol::new("blacksquare", "∎", SymbolRole::Operator),
    LatexSymbol::new("bot", "⊥", SymbolRole::Operator),
    LatexSymbol::new("bowtie", "⋈", SymbolRole::Operator),
    LatexSymbol::new("boxdot", "⊡", SymbolRole::Operator),
    LatexSymbol::new("boxminus", "⊟", SymbolRole::Operator),
    LatexSymbol::new("boxplus", "⊞", SymbolRole::Operator),
    LatexSymbol::new("boxtimes", "⊠", SymbolRole::Operator),
    LatexSymbol::new("bullet", "∙", SymbolRole::Operator),
    LatexSymbol::new("cap", "∩", SymbolRole::Operator),
    LatexSymbol::new("cdot", "⋅", SymbolRole::Operator),
    LatexSymbol::new("cdots", "⋯", SymbolRole::Operator),
    LatexSymbol::new("chi", "χ", SymbolRole::Identifier),
    LatexSymbol::new("circ", "∘", SymbolRole::Operator),
    LatexSymbol::new("circledast", "⊛", SymbolRole::Operator),
    LatexSymbol::new("circledcirc", "⊚", SymbolRole::Operator),
    LatexSymbol::new("circleddash", "⊝", SymbolRole::Operator),
    LatexSymbol::new("colon", ":", SymbolRole::Operator),
    LatexSymbol::new("coloneqq", "≔", SymbolRole::Operator),
    LatexSymbol::new("complement", "∁", SymbolRole::Identifier),
    LatexSymbol::new("cong", "≅", SymbolRole::Operator),
    LatexSymbol::new("coprod", "∐", SymbolRole::Operator),
    LatexSymbol::new("cos", "cos", SymbolRole::Function),
    LatexSymbol::new("cosh", "cosh", SymbolRole::Function),
    LatexSymbol::new("cot", "cot", SymbolRole::Function),
    LatexSymbol::new("coth", "coth", SymbolRole::Function),
    LatexSymbol::new("csc", "csc", SymbolRole::Function),
    LatexSymbol::new("csch", "csch", SymbolRole::Function),
    LatexSymbol::new("cup", "∪", SymbolRole::Operator),
    LatexSymbol::new("dagger", "†", SymbolRole::Operator),
    LatexSymbol::new("daleth", "ℸ", SymbolRole::Identifier),
    LatexSymbol::new("dashv", "⊣", SymbolRole::Operator),
    LatexSymbol::new("ddagger", "‡", SymbolRole::Operator),
    LatexSymbol::new("ddots", "⋱", SymbolRole::Operator),
    LatexSymbol::new("deg", "deg", SymbolRole::Function),
    LatexSymbol::new("delta", "δ", SymbolRole::Identifier),
    LatexSymbol::new("det", "det", SymbolRole::LimitFunction),
    LatexSymbol::new("diamond", "⋄", SymbolRole::Operator),
    LatexSymbol::new("digamma", "ϝ", SymbolRole::Identifier),
    LatexSymbol::new("dim", "dim", SymbolRole::Function),
    LatexSymbol::new("div", "÷", SymbolRole::Operator),
    LatexSymbol::new("divideontimes", "⋇", SymbolRole::Operator),
    LatexSymbol::new("doteq", "≐", SymbolRole::Operator),
    LatexSymbol::new("dotplus", "∔", SymbolRole::Operator),
    LatexSymbol::new("dots", "…", SymbolRole::Operator),
    LatexSymbol::new("dotsb", "⋯", SymbolRole::Operator),
    LatexSymbol::new("dotsc", "…", SymbolRole::Operator),
    LatexSymbol::new("dotsi", "⋯", SymbolRole::Operator),
    LatexSymbol::new("dotsm", "⋯", SymbolRole::Operator),
    LatexSymbol::new("dotso", "…", SymbolRole::Operator),
    LatexSymbol::new("downarrow", "↓", SymbolRole::Operator),
    LatexSymbol::new("ell", "ℓ", SymbolRole::Identifier),
    LatexSymbol::new("emptyset", "∅", SymbolRole::Identifier),
    LatexSymbol::new("epsilon", "ϵ", SymbolRole::Identifier),
    LatexSymbol::new("eqqcolon", "≕", SymbolRole::Operator),
    LatexSymbol::new("equiv", "≡", SymbolRole::Operator),
    LatexSymbol::new("eta", "η", SymbolRole::Identifier),
    LatexSymbol::new("eth", "ð", SymbolRole::Identifier),
    LatexSymbol::new("exists", "∃", SymbolRole::Operator),
    LatexSymbol::new("exp", "exp", SymbolRole::Function),
    LatexSymbol::new("flat", "♭", SymbolRole::Operator),
    LatexSymbol::new("forall", "∀", SymbolRole::Operator),
    LatexSymbol::new("frown", "⌢", SymbolRole::Operator),
    LatexSymbol::new("gamma", "γ", SymbolRole::Identifier),
    LatexSymbol::new("gcd", "gcd", SymbolRole::LimitFunction),
    LatexSymbol::new("ge", "≥", SymbolRole::Operator),
    LatexSymbol::new("geq", "≥", SymbolRole::Operator),
    LatexSymbol::new("geqq", "≧", SymbolRole::Operator),
    LatexSymbol::new("geqslant", "⩾", SymbolRole::Operator),
    LatexSymbol::new("gets", "←", SymbolRole::Operator),
    LatexSymbol::new("gg", "≫", SymbolRole::Operator),
    LatexSymbol::new("gimel", "ℷ", SymbolRole::Identifier),
    LatexSymbol::new("gneq", "⪈", SymbolRole::Operator),
    LatexSymbol::new("gtrsim", "≳", SymbolRole::Operator),
    LatexSymbol::new("hbar", "ℏ", SymbolRole::Identifier),
    LatexSymbol::new("hom", "hom", SymbolRole::Function),
    LatexSymbol::new("hookleftarrow", "↩", SymbolRole::Operator),
    LatexSymbol::new("hookrightarrow", "↪", SymbolRole::Operator),
    LatexSymbol::new("hslash", "ℏ", SymbolRole::Identifier),
    LatexSymbol::new("iddots", "⋰", SymbolRole::Operator),
    LatexSymbol::new("iff", "⟺", SymbolRole::Operator),
    LatexSymbol::new("iiiint", "⨌", SymbolRole::Operator),
    LatexSymbol::new("iiint", "∭", SymbolRole::Operator),
    LatexSymbol::new("iint", "∬", SymbolRole::Operator),
    LatexSymbol::new("imath", "ı", SymbolRole::Identifier),
    LatexSymbol::new("impliedby", "⟸", SymbolRole::Operator),
    LatexSymbol::new("implies", "⟹", SymbolRole::Operator),
    LatexSymbol::new("in", "∈", SymbolRole::Operator),
    LatexSymbol::new("inf", "inf", SymbolRole::LimitFunction),
    LatexSymbol::new("infty", "∞", SymbolRole::Identifier),
    LatexSymbol::new("injlim", "injlim", SymbolRole::LimitFunction),
    LatexSymbol::new("int", "∫", SymbolRole::Operator),
    LatexSymbol::new("intercal", "⊺", SymbolRole::Operator),
    LatexSymbol::new("iota", "ι", SymbolRole::Identifier),
    LatexSymbol::new("jmath", "ȷ", SymbolRole::Identifier),
    LatexSymbol::new("kappa", "κ", SymbolRole::Identifier),
    LatexSymbol::new("ker", "ker", SymbolRole::Function),
    LatexSymbol::new("lVert", "‖", SymbolRole::Operator),
    LatexSymbol::new("lambda", "λ", SymbolRole::Identifier),
    LatexSymbol::new("land", "∧", SymbolRole::Operator),
    LatexSymbol::new("langle", "⟨", SymbolRole::Operator),
    LatexSymbol::new("lbrace", "{", SymbolRole::Operator),
    LatexSymbol::new("lbrack", "[", SymbolRole::Operator),
    LatexSymbol::new("lceil", "⌈", SymbolRole::Operator),
    LatexSymbol::new("lcm", "lcm", SymbolRole::LimitFunction),
    LatexSymbol::new("ldots", "…", SymbolRole::Operator),
    LatexSymbol::new("le", "≤", SymbolRole::Operator),
    LatexSymbol::new("leftarrow", "←", SymbolRole::Operator),
    LatexSymbol::new("leftharpoondown", "↽", SymbolRole::Operator),
    LatexSymbol::new("leftharpoonup", "↼", SymbolRole::Operator),
    LatexSymbol::new("leftrightarrow", "↔", SymbolRole::Operator),
    LatexSymbol::new("leq", "≤", SymbolRole::Operator),
    LatexSymbol::new("leqq", "≦", SymbolRole::Operator),
    LatexSymbol::new("leqslant", "⩽", SymbolRole::Operator),
    LatexSymbol::new("lesssim", "≲", SymbolRole::Operator),
    LatexSymbol::new("lfloor", "⌊", SymbolRole::Operator),
    LatexSymbol::new("lg", "lg", SymbolRole::Function),
    LatexSymbol::new("lhd", "⊲", SymbolRole::Operator),
    LatexSymbol::new("lim", "lim", SymbolRole::LimitFunction),
    LatexSymbol::new("liminf", "liminf", SymbolRole::LimitFunction),
    LatexSymbol::new("limsup", "limsup", SymbolRole::LimitFunction),
    LatexSymbol::new("ll", "≪", SymbolRole::Operator),
    LatexSymbol::new("llbracket", "⟦", SymbolRole::Operator),
    LatexSymbol::new("llcorner", "⌞", SymbolRole::Operator),
    LatexSymbol::new("ln", "ln", SymbolRole::Function),
    LatexSymbol::new("lneq", "⪇", SymbolRole::Operator),
    LatexSymbol::new("lnot", "¬", SymbolRole::Operator),
    LatexSymbol::new("log", "log", SymbolRole::Function),
    LatexSymbol::new("longleftarrow", "⟵", SymbolRole::Operator),
    LatexSymbol::new("longleftrightarrow", "⟷", SymbolRole::Operator),
    LatexSymbol::new("longmapsto", "⟼", SymbolRole::Operator),
    LatexSymbol::new("longrightarrow", "⟶", SymbolRole::Operator),
    LatexSymbol::new("lor", "∨", SymbolRole::Operator),
    LatexSymbol::new("lrcorner", "⌟", SymbolRole::Operator),
    LatexSymbol::new("ltimes", "⋉", SymbolRole::Operator),
    LatexSymbol::new("lvert", "|", SymbolRole::Operator),
    LatexSymbol::new("mapsto", "↦", SymbolRole::Operator),
    LatexSymbol::new("max", "max", SymbolRole::LimitFunction),
    LatexSymbol::new("measuredangle", "∡", SymbolRole::Operator),
    LatexSymbol::new("mho", "℧", SymbolRole::Identifier),
    LatexSymbol::new("mid", "∣", SymbolRole::Operator),
    LatexSymbol::new("min", "min", SymbolRole::LimitFunction),
    LatexSymbol::new("models", "⊨", SymbolRole::Operator),
    LatexSymbol::new("mp", "∓", SymbolRole::Operator),
    LatexSymbol::new("mu", "μ", SymbolRole::Identifier),
    LatexSymbol::new("multimap", "⊸", SymbolRole::Operator),
    LatexSymbol::new("nabla", "∇", SymbolRole::Identifier),
    LatexSymbol::new("natural", "♮", SymbolRole::Operator),
    LatexSymbol::new("ncong", "≇", SymbolRole::Operator),
    LatexSymbol::new("ne", "≠", SymbolRole::Operator),
    LatexSymbol::new("nearrow", "↗", SymbolRole::Operator),
    LatexSymbol::new("neg", "¬", SymbolRole::Operator),
    LatexSymbol::new("neq", "≠", SymbolRole::Operator),
    LatexSymbol::new("nexists", "∄", SymbolRole::Operator),
    LatexSymbol::new("ngeq", "≱", SymbolRole::Operator),
    LatexSymbol::new("ngtr", "≯", SymbolRole::Operator),
    LatexSymbol::new("ni", "∋", SymbolRole::Operator),
    LatexSymbol::new("nleq", "≰", SymbolRole::Operator),
    LatexSymbol::new("nless", "≮", SymbolRole::Operator),
    LatexSymbol::new("nmid", "∤", SymbolRole::Operator),
    LatexSymbol::new("notin", "∉", SymbolRole::Operator),
    LatexSymbol::new("nparallel", "∦", SymbolRole::Operator),
    LatexSymbol::new("nsim", "≁", SymbolRole::Operator),
    LatexSymbol::new("nsubseteq", "⊈", SymbolRole::Operator),
    LatexSymbol::new("nsupseteq", "⊉", SymbolRole::Operator),
    LatexSymbol::new("nu", "ν", SymbolRole::Identifier),
    LatexSymbol::new("nwarrow", "↖", SymbolRole::Operator),
    LatexSymbol::new("odot", "⊙", SymbolRole::Operator),
    LatexSymbol::new("oiiint", "∰", SymbolRole::Operator),
    LatexSymbol::new("oiint", "∯", SymbolRole::Operator),
    LatexSymbol::new("oint", "∮", SymbolRole::Operator),
    LatexSymbol::new("omega", "ω", SymbolRole::Identifier),
    LatexSymbol::new("omicron", "ο", SymbolRole::Identifier),
    LatexSymbol::new("ominus", "⊖", SymbolRole::Operator),
    LatexSymbol::new("oplus", "⊕", SymbolRole::Operator),
    LatexSymbol::new("oslash", "⊘", SymbolRole::Operator),
    LatexSymbol::new("otimes", "⊗", SymbolRole::Operator),
    LatexSymbol::new("owns", "∋", SymbolRole::Operator),
    LatexSymbol::new("parallel", "∥", SymbolRole::Operator),
    LatexSymbol::new("partial", "∂", SymbolRole::Identifier),
    LatexSymbol::new("perp", "⊥", SymbolRole::Operator),
    LatexSymbol::new("phi", "ϕ", SymbolRole::Identifier),
    LatexSymbol::new("pi", "π", SymbolRole::Identifier),
    LatexSymbol::new("pm", "±", SymbolRole::Operator),
    LatexSymbol::new("prec", "≺", SymbolRole::Operator),
    LatexSymbol::new("preceq", "⪯", SymbolRole::Operator),
    LatexSymbol::new("prime", "′", SymbolRole::Operator),
    LatexSymbol::new("prod", "∏", SymbolRole::Operator),
    LatexSymbol::new("projlim", "projlim", SymbolRole::LimitFunction),
    LatexSymbol::new("propto", "∝", SymbolRole::Operator),
    LatexSymbol::new("psi", "ψ", SymbolRole::Identifier),
    LatexSymbol::new("qed", "∎", SymbolRole::Operator),
    LatexSymbol::new("rVert", "‖", SymbolRole::Operator),
    LatexSymbol::new("rangle", "⟩", SymbolRole::Operator),
    LatexSymbol::new("rank", "rank", SymbolRole::Function),
    LatexSymbol::new("rbrace", "}", SymbolRole::Operator),
    LatexSymbol::new("rbrack", "]", SymbolRole::Operator),
    LatexSymbol::new("rceil", "⌉", SymbolRole::Operator),
    LatexSymbol::new("rfloor", "⌋", SymbolRole::Operator),
    LatexSymbol::new("rhd", "⊳", SymbolRole::Operator),
    LatexSymbol::new("rho", "ρ", SymbolRole::Identifier),
    LatexSymbol::new("rightarrow", "→", SymbolRole::Operator),
    LatexSymbol::new("rightharpoondown", "⇁", SymbolRole::Operator),
    LatexSymbol::new("rightharpoonup", "⇀", SymbolRole::Operator),
    LatexSymbol::new("rightleftharpoons", "⇌", SymbolRole::Operator),
    LatexSymbol::new("rrbracket", "⟧", SymbolRole::Operator),
    LatexSymbol::new("rtimes", "⋊", SymbolRole::Operator),
    LatexSymbol::new("rvert", "|", SymbolRole::Operator),
    LatexSymbol::new("searrow", "↘", SymbolRole::Operator),
    LatexSymbol::new("sec", "sec", SymbolRole::Function),
    LatexSymbol::new("sech", "sech", SymbolRole::Function),
    LatexSymbol::new("setminus", "∖", SymbolRole::Operator),
    LatexSymbol::new("sgn", "sgn", SymbolRole::Function),
    LatexSymbol::new("sharp", "♯", SymbolRole::Operator),
    LatexSymbol::new("sigma", "σ", SymbolRole::Identifier),
    LatexSymbol::new("sim", "∼", SymbolRole::Operator),
    LatexSymbol::new("simeq", "≃", SymbolRole::Operator),
    LatexSymbol::new("sin", "sin", SymbolRole::Function),
    LatexSymbol::new("sinh", "sinh", SymbolRole::Function),
    LatexSymbol::new("smallsetminus", "∖", SymbolRole::Operator),
    LatexSymbol::new("smile", "⌣", SymbolRole::Operator),
    LatexSymbol::new("span", "span", SymbolRole::Function),
    LatexSymbol::new("sphericalangle", "∢", SymbolRole::Operator),
    LatexSymbol::new("sqcap", "⊓", SymbolRole::Operator),
    LatexSymbol::new("sqcup", "⊔", SymbolRole::Operator),
    LatexSymbol::new("sqsubset", "⊏", SymbolRole::Operator),
    LatexSymbol::new("sqsubseteq", "⊑", SymbolRole::Operator),
    LatexSymbol::new("sqsupset", "⊐", SymbolRole::Operator),
    LatexSymbol::new("sqsupseteq", "⊒", SymbolRole::Operator),
    LatexSymbol::new("square", "□", SymbolRole::Operator),
    LatexSymbol::new("star", "⋆", SymbolRole::Operator),
    LatexSymbol::new("subset", "⊂", SymbolRole::Operator),
    LatexSymbol::new("subseteq", "⊆", SymbolRole::Operator),
    LatexSymbol::new("subsetneq", "⊊", SymbolRole::Operator),
    LatexSymbol::new("succ", "≻", SymbolRole::Operator),
    LatexSymbol::new("succeq", "⪰", SymbolRole::Operator),
    LatexSymbol::new("sum", "∑", SymbolRole::Operator),
    LatexSymbol::new("sup", "sup", SymbolRole::LimitFunction),
    LatexSymbol::new("supset", "⊃", SymbolRole::Operator),
    LatexSymbol::new("supseteq", "⊇", SymbolRole::Operator),
    LatexSymbol::new("supsetneq", "⊋", SymbolRole::Operator),
    LatexSymbol::new("surd", "√", SymbolRole::Operator),
    LatexSymbol::new("swarrow", "↙", SymbolRole::Operator),
    LatexSymbol::new("tan", "tan", SymbolRole::Function),
    LatexSymbol::new("tanh", "tanh", SymbolRole::Function),
    LatexSymbol::new("tau", "τ", SymbolRole::Identifier),
    LatexSymbol::new("therefore", "∴", SymbolRole::Operator),
    LatexSymbol::new("theta", "θ", SymbolRole::Identifier),
    LatexSymbol::new("times", "×", SymbolRole::Operator),
    LatexSymbol::new("to", "→", SymbolRole::Operator),
    LatexSymbol::new("top", "⊤", SymbolRole::Operator),
    LatexSymbol::new("tr", "tr", SymbolRole::Function),
    LatexSymbol::new("triangle", "△", SymbolRole::Operator),
    LatexSymbol::new("triangleq", "≜", SymbolRole::Operator),
    LatexSymbol::new("ulcorner", "⌜", SymbolRole::Operator),
    LatexSymbol::new("unlhd", "⊴", SymbolRole::Operator),
    LatexSymbol::new("unrhd", "⊵", SymbolRole::Operator),
    LatexSymbol::new("uparrow", "↑", SymbolRole::Operator),
    LatexSymbol::new("updownarrow", "↕", SymbolRole::Operator),
    LatexSymbol::new("uplus", "⊎", SymbolRole::Operator),
    LatexSymbol::new("upsilon", "υ", SymbolRole::Identifier),
    LatexSymbol::new("urcorner", "⌝", SymbolRole::Operator),
    LatexSymbol::new("vDash", "⊨", SymbolRole::Operator),
    LatexSymbol::new("varDelta", "𝛥", SymbolRole::Identifier),
    LatexSymbol::new("varGamma", "𝛤", SymbolRole::Identifier),
    LatexSymbol::new("varLambda", "𝛬", SymbolRole::Identifier),
    LatexSymbol::new("varOmega", "𝛺", SymbolRole::Identifier),
    LatexSymbol::new("varPhi", "𝛷", SymbolRole::Identifier),
    LatexSymbol::new("varPi", "𝛱", SymbolRole::Identifier),
    LatexSymbol::new("varPsi", "𝛹", SymbolRole::Identifier),
    LatexSymbol::new("varSigma", "𝛴", SymbolRole::Identifier),
    LatexSymbol::new("varTheta", "𝛩", SymbolRole::Identifier),
    LatexSymbol::new("varUpsilon", "𝛶", SymbolRole::Identifier),
    LatexSymbol::new("varXi", "𝛯", SymbolRole::Identifier),
    LatexSymbol::new("varepsilon", "ε", SymbolRole::Identifier),
    LatexSymbol::new("varkappa", "ϰ", SymbolRole::Identifier),
    LatexSymbol::new("varnothing", "∅", SymbolRole::Identifier),
    LatexSymbol::new("varphi", "φ", SymbolRole::Identifier),
    LatexSymbol::new("varpi", "ϖ", SymbolRole::Identifier),
    LatexSymbol::new("varrho", "ϱ", SymbolRole::Identifier),
    LatexSymbol::new("varsigma", "ς", SymbolRole::Identifier),
    LatexSymbol::new("vartheta", "ϑ", SymbolRole::Identifier),
    LatexSymbol::new("vartriangleleft", "⊲", SymbolRole::Operator),
    LatexSymbol::new("vartriangleright", "⊳", SymbolRole::Operator),
    LatexSymbol::new("vdash", "⊢", SymbolRole::Operator),
    LatexSymbol::new("vdots", "⋮", SymbolRole::Operator),
    LatexSymbol::new("vee", "∨", SymbolRole::Operator),
    LatexSymbol::new("veebar", "⊻", SymbolRole::Operator),
    LatexSymbol::new("vert", "|", SymbolRole::Operator),
    LatexSymbol::new("wedge", "∧", SymbolRole::Operator),
    LatexSymbol::new("wp", "℘", SymbolRole::Identifier),
    LatexSymbol::new("wr", "≀", SymbolRole::Operator),
    LatexSymbol::new("xi", "ξ", SymbolRole::Identifier),
    LatexSymbol::new("zeta", "ζ", SymbolRole::Identifier),
];

#[cfg(test)]
mod tests {
    use super::{LatexSymbol, TABLE};
    use crate::{OperatorDictionary, SymbolRole};

    #[test]
    fn the_table_is_sorted_and_looks_up() {
        for pair in TABLE.windows(2) {
            assert!(pair[0].name() < pair[1].name(), "{}", pair[1].name());
        }
        assert_eq!(
            LatexSymbol::lookup("alpha").map(LatexSymbol::value),
            Some("α")
        );
        assert_eq!(
            LatexSymbol::lookup("leq").map(LatexSymbol::value),
            Some("≤")
        );
        assert_eq!(
            LatexSymbol::lookup("lim").map(LatexSymbol::role),
            Some(SymbolRole::LimitFunction)
        );
        assert_eq!(LatexSymbol::lookup("frac"), None);
    }

    #[test]
    fn every_operator_is_in_the_dictionary() {
        for symbol in LatexSymbol::all() {
            if symbol.role() == SymbolRole::Operator {
                let character = symbol.value().chars().next().expect("value");
                assert!(
                    OperatorDictionary::class_of(character).is_some(),
                    "\\{} writes {}",
                    symbol.name(),
                    symbol.value()
                );
            }
        }
    }
}
