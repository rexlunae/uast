use crate::{
    Arguments, BareHost, Class, Closure, Code, CompiledBlock, CompiledExpression, CompiledHandlers,
    ErrorKind, Exception, Fault, Flow, Host, Map, ModuleFinder, ModuleSource, Object, Scope,
    SearchStep, Value,
};
use std::cell::RefCell;
use std::collections::HashMap;
use std::rc::Rc;
use uast_semantic::{Function, ParameterKind, Program};

/// Runs semantic programs of any source language, asking its [`Host`] for
/// what the language and the outside world supply.
pub struct Interpreter {
    pub(crate) host: Box<dyn Host>,
    /// Modules imported so far, by name; each runs once.
    modules: HashMap<String, Value>,
    /// The scopes of modules still running, by name, so that a module
    /// imported back while it runs shows what it has bound so far.
    loading: HashMap<String, Rc<Scope>>,
    /// How many modules of the host's own ([`SearchStep::Own`]) are
    /// loading now, each inside the one before: while any is, a module is
    /// looked for by the host alone.
    own_loading: usize,
    /// The exceptions whose handlers are running, innermost last, for a
    /// `Raise` with no value.
    pub(crate) handling: Vec<Exception>,
    /// The values the program made that can hold references, for
    /// [`collect`](Self::collect).
    /// The host function being called, for one that holds a value
    /// ([`Native::holding`](crate::Native::holding)) to take as it begins.
    pub(crate) called: Option<Rc<crate::Native>>,
    pub(crate) tracked: Vec<crate::tracked::Tracked>,
    pub(crate) swept_at: usize,
    /// Where in `tracked` each watched allocation is, by address.
    pub(crate) tracked_at: rustc_hash::FxHashMap<usize, usize>,
    /// When the collector runs on its own.
    pub(crate) schedule: crate::schedule::Schedule,
    /// How many keys of objects hashed by their class have been numbered
    /// (see [`Key::Hashed`](crate::Key::Hashed)).
    pub(crate) hashed_keys: usize,
    /// The generators whose bodies are running, innermost last.
    pub(crate) running: Vec<Rc<crate::Generator>>,
    /// The scopes of the module and function bodies running, innermost
    /// last.
    pub(crate) calls: Vec<Rc<Scope>>,
    /// The memory a program with machine types reads and writes.
    pub(crate) memory: crate::machine::Memory,
    /// Where the characters of long strings indexed lately start.
    pub(crate) text_indexes: crate::text_indexes::TextIndexes,
    /// The names objects' fields are set by, each held once: every object
    /// with a field `name` keys it by the same string.
    pub(crate) names: rustc_hash::FxHashSet<Rc<str>>,
}

impl Interpreter {
    pub fn new(host: impl Host) -> Self {
        Self {
            host: Box::new(host),
            modules: HashMap::new(),
            loading: HashMap::new(),
            own_loading: 0,
            handling: vec![],
            called: None,
            tracked: vec![],
            swept_at: 64,
            tracked_at: Default::default(),
            schedule: Default::default(),
            hashed_keys: 0,
            running: vec![],
            calls: vec![],
            memory: Default::default(),
            text_indexes: Default::default(),
            names: Default::default(),
        }
    }

    /// The one string held for the field name `name`.
    pub(crate) fn field_name(&mut self, name: &str) -> Rc<str> {
        if let Some(held) = self.names.get(name) {
            return held.clone();
        }
        let held: Rc<str> = Rc::from(name);
        self.names.insert(held.clone());
        held
    }

    /// The exception whose handler is running now, innermost, if any.
    pub fn handled(&self) -> Option<Value> {
        self.handling.last().map(|e| e.value.clone())
    }

    /// The scope of the code running now.
    ///
    /// The reference is the caller's to keep, and the collector takes it
    /// that the caller may have: a host function that only reads or
    /// changes the scope and lets go of it uses
    /// [`in_current_scope`](Self::in_current_scope).
    pub fn current_scope(&self) -> Option<Rc<Scope>> {
        let scope = self.calls.last()?;
        scope.lend();
        Some(scope.clone())
    }

    /// Runs `with` on the scope of the code running now, for a host
    /// function that reads or changes it and keeps no reference to it
    /// after. `None` when no code is running.
    ///
    /// Should a reference be left behind all the same (a function the
    /// host made there, a scope nested in it that something holds), the
    /// scope is taken for one the host may hold, as with
    /// [`current_scope`](Self::current_scope).
    pub fn in_current_scope<T>(
        &mut self,
        with: impl FnOnce(&mut Interpreter, &Rc<Scope>) -> T,
    ) -> Option<T> {
        let scope = self.calls.last()?.clone();
        let before = Rc::strong_count(&scope);
        let result = with(self, &scope);
        if Rc::strong_count(&scope) > before {
            scope.lend();
        }
        Some(result)
    }

    /// The top-level scope of the module whose code is running now: its
    /// globals.
    pub fn global_scope(&self) -> Option<Rc<Scope>> {
        let mut scope = self.calls.last()?.clone();
        while let Some(parent) = scope.parent.clone() {
            scope = parent;
        }
        Some(scope)
    }

    /// The exception whose handler is running now, with where it was
    /// raised and the calls it came up through.
    pub fn handled_exception(&self) -> Option<&Exception> {
        self.handling.last()
    }

    /// The host, for native functions.
    pub fn host(&mut self) -> &mut dyn Host {
        &mut *self.host
    }

    /// The host as its concrete type.
    pub fn host_as<T: Host>(&mut self) -> Option<&mut T> {
        self.host.downcast_mut::<T>()
    }

    /// Runs `program`'s top level as a module and gives what it binds, as a
    /// map from names to values. Its functions are values it binds with
    /// `Function` expressions, or callable by name with `Call`.
    pub fn run(&mut self, program: Program) -> Result<Value, Exception> {
        self.run_code(Code::new(program))
    }

    /// [`run`](Self::run), for a program that may be a compiled one.
    pub fn run_code(&mut self, code: Code) -> Result<Value, Exception> {
        let module = self
            .host
            .module_value(Rc::new(RefCell::new(Map::namespace())));
        // Importable while it runs, as far as it has run, as `__main__`.
        self.modules.insert("__main__".to_string(), module.clone());
        self.host.module_bound("__main__", Some(&module));
        if let Err(e) = self.run_into(code, &module, Some("__main__")) {
            self.modules.remove("__main__");
            self.host.module_bound("__main__", None);
            return Err(e);
        }
        Ok(module)
    }

    /// Runs `program` in `scope`, which keeps what it binds.
    pub fn run_in(&mut self, program: Program, scope: &Rc<Scope>) -> Result<(), Exception> {
        self.run_code_in(Code::new(program), scope)
    }

    /// [`run_in`](Self::run_in), for a program that may be a compiled one.
    pub fn run_code_in(&mut self, code: Code, scope: &Rc<Scope>) -> Result<(), Exception> {
        let code = Rc::new(code);
        let depth = self.calls.len();
        self.calls.push(scope.clone());
        let flow = match code.compiled_body() {
            Some(body) => self.block_part(&code, scope, body),
            None => self.block(&code, &code.program().body, scope),
        };
        self.calls.truncate(depth);
        match flow? {
            Flow::Normal | Flow::Return(_) => Ok(()),
            Flow::Break(_) | Flow::Continue(_) => {
                Err(self.error(ErrorKind::Runtime, "break or continue outside a loop"))
            }
        }
    }

    fn run_into(
        &mut self,
        code: Code,
        module: &Value,
        name: Option<&str>,
    ) -> Result<(), Exception> {
        let scope = Scope::root();
        self.track_scope(&scope);
        if let Some(map) = module.module_namespace() {
            // Kept in step both ways: what is set on the module binds in
            // its scope, and what its code binds there, later too, is set
            // on the module.
            map.borrow_mut().run_in(&scope);
            scope.keep_namespace(&map);
        }
        if let Some(name) = name {
            self.loading.insert(name.to_string(), scope.clone());
        }
        let result = self.run_code_in(code, &scope);
        if let Some(name) = name {
            self.loading.remove(name);
        }
        publish(&scope, module);
        result
    }

    /// The module `name`, running it the first time.
    pub fn import(&mut self, name: &str) -> Result<Value, Exception> {
        if let Some(module) = self.modules.get(name).cloned() {
            match self.host.bound_module(name) {
                // The program took it out of the language's table of
                // modules: it is looked for anew.
                Some(None) if !self.loading.contains_key(name) => {
                    self.modules.remove(name);
                }
                // The program put another there: that is the module.
                Some(Some(now)) if !now.same(&module) => {
                    self.modules.insert(name.to_string(), now.clone());
                    return Ok(now);
                }
                _ => {
                    if let Some(scope) = self.loading.get(name) {
                        publish(scope, &module);
                    }
                    return Ok(module);
                }
            }
        }
        // Each place of the search in order, until one has the module.
        // What a module of the host's own imports while it loads is the
        // host's to find, whatever finders the program has.
        let mut at = 0;
        while let Some(step) = match self.own_loading {
            0 => self.host.search_step(name, at),
            _ => (at == 0).then_some(SearchStep::Host),
        } {
            at += 1;
            let found = match step {
                SearchStep::Nothing => None,
                SearchStep::Host => self.found_by_host(name)?,
                SearchStep::Own => {
                    self.own_loading += 1;
                    let found = self.found_by_host(name);
                    self.own_loading -= 1;
                    found?
                }
                SearchStep::Program(finder) => self.found_by_program(name, finder)?,
            };
            if let Some(module) = found {
                return Ok(module);
            }
        }
        Err(self.fault(Fault::Module {
            name: name.to_string(),
        }))
    }

    /// The module `name` as the host finds it ([`Host::import`]), bound
    /// under the name and run, or `None` when the host has none.
    fn found_by_host(&mut self, name: &str) -> Result<Option<Value>, Exception> {
        let source = match self.host.import(name) {
            Ok(Some(source)) => source,
            Ok(None) => return Ok(None),
            Err(message) => {
                return Err(self.error(ErrorKind::Import, &format!("{name}: {message}")));
            }
        };
        let code = match source {
            ModuleSource::Value(value) => {
                if let Value::Map(map) = &value {
                    map.borrow_mut().make_namespace();
                }
                self.modules.insert(name.to_string(), value.clone());
                self.host.module_bound(name, Some(&value));
                return Ok(Some(value));
            }
            ModuleSource::Program(program) => Code::new(program),
            ModuleSource::Compiled(code) => code,
        };
        // Bound before it runs, so a module importing this one back gets
        // it, as far as it has run.
        let module = self
            .host
            .module_value(Rc::new(RefCell::new(Map::namespace())));
        self.modules.insert(name.to_string(), module.clone());
        self.host.module_bound(name, Some(&module));
        if let Err(mut e) = self.run_into(code, &module, Some(name)) {
            self.modules.remove(name);
            self.host.module_bound(name, None);
            // The import it leaves through is the next place to note.
            e.open = true;
            return Err(e);
        }
        // What the module's code put in the language's table under its
        // own name is the module from then on.
        if let Some(Some(now)) = self.host.bound_module(name)
            && !now.same(&module)
        {
            self.modules.insert(name.to_string(), now.clone());
            return Ok(Some(now));
        }
        Ok(Some(module))
    }

    /// The module `name` as a finder of the program's gives it, when it
    /// has one: bound under the name, as a module the host gave is.
    fn found_by_program(
        &mut self,
        name: &str,
        finder: ModuleFinder,
    ) -> Result<Option<Value>, Exception> {
        let asking = self.import(&finder.module)?;
        let function = self.member(&asking, &finder.function)?;
        let arguments = Arguments::new(vec![Value::str(name), finder.finder]);
        let found = self.call(&function, arguments)?;
        if matches!(found, Value::None) {
            return Ok(None);
        }
        self.modules.insert(name.to_string(), found.clone());
        self.host.module_bound(name, Some(&found));
        Ok(Some(found))
    }

    /// An exception of `kind`, as the host's language raises it.
    pub fn error(&mut self, kind: ErrorKind, message: &str) -> Exception {
        Exception {
            value: self.host.exception(kind, message),
            value_type: None,
            kind: Some(kind),
            message: message.to_string(),
            trace: vec![],
            open: true,
        }
    }

    /// The exception `fault` raises: the one the host's language has for
    /// it, in its words ([`Host::faults`](crate::Host::faults)), or one of
    /// the fault's kind in the evaluator's own.
    pub fn fault(&mut self, fault: Fault) -> Exception {
        let kind = fault.kind();
        if let Some(wording) = self.host.faults()
            && let Some((value, message)) = wording(self, &fault)
        {
            return Exception {
                value,
                value_type: None,
                kind: Some(kind),
                message,
                trace: vec![],
                open: true,
            };
        }
        self.error(kind, &fault.to_string())
    }

    /// Runs `block`, a part of a compiled body that has a function of its
    /// own, on more stack when little is left: a compiled body nests its
    /// parts as deeply as its program nests, and the evaluator takes more
    /// stack as it goes deeper.
    pub fn block_part(
        &mut self,
        code: &Rc<Code>,
        scope: &Rc<Scope>,
        block: CompiledBlock,
    ) -> Result<Flow, Exception> {
        crate::stack::guarded(|| block(self, code, scope))
    }

    /// [`block_part`](Self::block_part), for a part of an expression.
    pub fn expression_part(
        &mut self,
        code: &Rc<Code>,
        scope: &Rc<Scope>,
        expression: CompiledExpression,
    ) -> Result<Value, Exception> {
        crate::stack::guarded(|| expression(self, code, scope))
    }

    /// [`block_part`](Self::block_part), for the handlers of a try
    /// statement that come after those one function asks.
    pub fn handlers_part(
        &mut self,
        code: &Rc<Code>,
        scope: &Rc<Scope>,
        exception: Exception,
        handlers: CompiledHandlers,
    ) -> Result<Flow, Exception> {
        crate::stack::guarded(|| handlers(self, code, scope, exception))
    }

    /// [`error`](Self::error), as what an expression that fails with it
    /// gives.
    pub fn failure(&mut self, kind: ErrorKind, message: &str) -> Result<Value, Exception> {
        Err(self.error(kind, message))
    }

    /// The error for `key`, missing from a map, carrying the key itself.
    pub fn missing_key(&mut self, key: &Value) -> Exception {
        Exception {
            value: self.host.missing_key(key),
            value_type: None,
            kind: Some(ErrorKind::Key),
            message: format!("{key:?}"),
            trace: vec![],
            open: true,
        }
    }

    /// Calls `callee` with `arguments`.
    pub fn call(&mut self, callee: &Value, arguments: Arguments) -> Result<Value, Exception> {
        crate::stack::guarded(|| self.call_value(callee, arguments))
    }

    fn call_value(&mut self, callee: &Value, arguments: Arguments) -> Result<Value, Exception> {
        match callee {
            Value::Function(closure) => self.call_closure(closure, arguments),
            Value::Native(native) => {
                let native = native.clone();
                // One that holds a value is told which function it is,
                // to read the value from.
                if native.held.is_some() {
                    self.called = Some(native.clone());
                }
                (native.body)(self, arguments)
            }
            Value::Method(method) => {
                let mut arguments = arguments;
                arguments.positional.insert(0, method.receiver.clone());
                self.call(&method.function, arguments)
            }
            Value::Class(class) => self.instantiate(class, arguments),
            Value::Object(object) if self.host.protocol_method(crate::Protocol::Call).is_some() => {
                let name = self
                    .host
                    .protocol_method(crate::Protocol::Call)
                    .unwrap_or_default();
                match object.class.member(name) {
                    Some(member) => {
                        let mut arguments = arguments;
                        arguments.positional.insert(0, callee.clone());
                        self.call(&member, arguments)
                    }
                    None => Err(self.fault(Fault::Call {
                        callee: callee.clone(),
                    })),
                }
            }
            other => Err(self.fault(Fault::Call {
                callee: other.clone(),
            })),
        }
    }

    /// A new object of `class` with no fields, its constructor not run
    /// (Python's `object.__new__`).
    pub fn allocate(&mut self, class: &Rc<Class>) -> Value {
        let object = Value::Object(Rc::new(Object {
            class: class.clone(),
            fields: Rc::new(RefCell::new(Map::data())),
            hash: Default::default(),
            keyed_as: Default::default(),
            host_state: Default::default(),
        }));
        self.track(&object);
        object
    }

    fn instantiate(&mut self, class: &Rc<Class>, arguments: Arguments) -> Result<Value, Exception> {
        if let Some(call) = self.host.class_call(class) {
            let mut arguments = arguments;
            arguments.positional.insert(0, Value::Class(class.clone()));
            return self.call(&call, arguments);
        }
        self.construct(class, arguments)
    }

    /// Makes an object of `class` and runs its constructor, whatever the
    /// host would run for a call of the class (Python's `type.__call__`).
    pub fn construct(
        &mut self,
        class: &Rc<Class>,
        arguments: Arguments,
    ) -> Result<Value, Exception> {
        let new = self
            .host
            .protocol_method(crate::Protocol::New)
            .and_then(|name| class.member(name));
        // A class that makes its objects itself takes what its constructor
        // does not.
        let made_itself = matches!(new, Some(Value::Function(_)));
        // The class whose constructor runs: this one, or the one the host
        // says what was made is of.
        let mut constructs = class.clone();
        let object = match new {
            Some(new) => {
                let mut given = arguments.clone();
                given.positional.insert(0, Value::Class(class.clone()));
                let made = self.call(&new, given)?;
                // The constructor runs only on an object of the class.
                match &made {
                    Value::Object(o) if o.class.derives(class) => made,
                    _ => match self.host.made_by(&made, class) {
                        Some(own) => {
                            constructs = own;
                            made
                        }
                        None => return Ok(made),
                    },
                }
            }
            None => self.allocate(class),
        };
        if let Some(constructor) = constructs.member(&constructs.constructor) {
            let mut arguments = arguments;
            arguments.positional.insert(0, object.clone());
            let returned = self.call(&constructor, arguments)?;
            if let Some(message) = self.host.constructor_returned(&returned) {
                return Err(self.error(crate::ErrorKind::Type, &message));
            }
        } else if !made_itself
            && (!arguments.positional.is_empty() || !arguments.keywords.is_empty())
        {
            return Err(self.fault(Fault::NoArguments {
                class: class.clone(),
            }));
        }
        // Its constructor has set the fields most objects keep: the room
        // kept for more goes.
        if let Value::Object(o) = &object
            && let Ok(mut fields) = o.fields.try_borrow_mut()
        {
            fields.shrink_to_fit();
        }
        self.host.constructed(&object);
        Ok(object)
    }

    fn call_closure(
        &mut self,
        closure: &Rc<Closure>,
        arguments: Arguments,
    ) -> Result<Value, Exception> {
        let scope = Scope::call(&closure.scope);
        self.bind(closure, arguments, &scope)?;
        let code = closure.code.clone();
        let function = &code.program().functions[closure.index];
        let is_gen = code
            .program()
            .function_meta
            .get(&function.name)
            .is_some_and(|m| m.effects.is_generator);
        if is_gen {
            return self.generator_closure(closure.clone(), scope, &function.name);
        }
        self.run_bound_closure(closure, &scope)
    }

    pub(crate) fn run_bound_closure(
        &mut self,
        closure: &Rc<Closure>,
        scope: &Rc<Scope>,
    ) -> Result<Value, Exception> {
        let code = closure.code.clone();
        let function = &code.program().functions[closure.index];
        let depth = self.calls.len();
        self.calls.push(scope.clone());
        let mut flow = match code.compiled_function(closure.index) {
            Some(compiled) => (compiled.body)(self, &code, scope),
            None => self.block(&code, &function.body, scope),
        };
        self.calls.truncate(depth);
        if let Err(e) = &mut flow {
            // The call it leaves through is the next place to note.
            e.open = true;
        }
        match flow? {
            Flow::Return(value) => Ok(value),
            Flow::Normal => Ok(Value::None),
            Flow::Break(_) | Flow::Continue(_) => Err(self.error(
                ErrorKind::Runtime,
                &format!("break or continue outside a loop in {}", function.name),
            )),
        }
    }

    /// Binds a call's arguments to the closure's parameters in `scope`.
    fn bind(
        &mut self,
        closure: &Closure,
        arguments: Arguments,
        scope: &Rc<Scope>,
    ) -> Result<(), Exception> {
        let code = closure.code.clone();
        let function = &code.program().functions[closure.index];
        let compiled = code.compiled_function(closure.index);
        // What the call gave, for saying what is wrong with it.
        let given = arguments.positional.len();
        let names: Vec<Rc<str>> = arguments.keywords.iter().map(|(k, _)| k.clone()).collect();
        // A compiled function's defaults are its compiled ones: what the
        // program says of its parameters only repeats them.
        let defaulted = |at: usize| match compiled {
            Some(compiled) => compiled.defaults.get(at).copied().flatten().is_some(),
            None => function.parameters[at].default.is_some(),
        };
        let refused = |this: &mut Self| this.fault(misbound(function, &defaulted, given, &names));
        if names
            .iter()
            .enumerate()
            .any(|(at, name)| names[..at].contains(name))
        {
            return Err(refused(self));
        }
        let mut positional = arguments.positional.into_iter();
        let mut keywords = arguments.keywords;
        let mut take_keyword = |name: &str| {
            keywords
                .iter()
                .position(|(k, _)| &**k == name)
                .map(|at| keywords.remove(at).1)
        };
        let mut rest_bound = false;
        let mut keywords_parameter = None;
        for (at, parameter) in function.parameters.iter().enumerate() {
            let value = match parameter.kind {
                ParameterKind::Positional => {
                    let given = if rest_bound { None } else { positional.next() };
                    let named = take_keyword(&parameter.name);
                    if given.is_some() && named.is_some() {
                        return Err(refused(self));
                    }
                    given.or(named)
                }
                ParameterKind::KeywordOnly => take_keyword(&parameter.name),
                ParameterKind::Rest => {
                    rest_bound = true;
                    Some(Value::tuple(positional.by_ref().collect()))
                }
                ParameterKind::Keywords => {
                    keywords_parameter = Some(&parameter.name);
                    continue;
                }
            };
            let value = match (value, compiled) {
                (Some(value), _) => value,
                (None, Some(compiled)) => match compiled.defaults.get(at).copied().flatten() {
                    Some(default) => default(self, &code, scope)?,
                    None => return Err(refused(self)),
                },
                (None, None) => match &parameter.default {
                    Some(default) => self.expression(&code, default, scope)?,
                    None => return Err(refused(self)),
                },
            };
            scope.define(&parameter.name, value);
        }
        if positional.next().is_some() {
            return Err(refused(self));
        }
        match keywords_parameter {
            Some(name) => {
                let mut map = Map::data();
                for (k, v) in keywords {
                    map.insert_str(&k, v);
                }
                scope.define(name, Value::map(map));
            }
            None => {
                if !keywords.is_empty() {
                    return Err(refused(self));
                }
            }
        }
        Ok(())
    }

    /// Makes a closure of the function `name` of `code` over `scope`.
    pub fn closure(
        &mut self,
        code: &Rc<Code>,
        name: &str,
        scope: &Rc<Scope>,
    ) -> Result<Value, Exception> {
        let Some(index) = code.function(name) else {
            return Err(self.error(ErrorKind::Name, &format!("no function {name}")));
        };
        // The scopes between the closure's and the call it is made in: a
        // function defined in a block (`if`, `for`) closes over the block's
        // scope, while its name is bound in the call's, which then holds it.
        let mut around = Some(scope);
        while let Some(s) = around {
            self.track_scope(s);
            if s.call {
                break;
            }
            around = s.parent.as_ref();
        }
        let closure = Value::Function(Rc::new(Closure {
            code: code.clone(),
            index,
            scope: scope.clone(),
            fields: Rc::new(RefCell::new(Map::data())),
            kept: RefCell::new(Map::new()),
        }));
        self.track(&closure);
        Ok(closure)
    }
}

impl Default for Interpreter {
    fn default() -> Self {
        Self::new(BareHost)
    }
}

impl Interpreter {
    /// How many blocks of the memory a program with machine types reads
    /// and writes are live: its variables in memory, what its owners
    /// hold, and what it allocated and has not freed.
    pub fn live_blocks(&self) -> usize {
        self.memory.live()
    }

    /// Ends the program for good, for a host that keeps nothing of it
    /// (a script run whose output is all it gives back): everything the
    /// collector watches is emptied, whatever still refers to it, so that
    /// what the program built is freed even where it is held in ways the
    /// collector cannot see.
    ///
    /// Watched values include any the host supplied and the program
    /// stored into (a host list it appended to is emptied too), and what
    /// is not watched is left as it is (the module [`run`](Self::run)
    /// gave back keeps its bindings). A host that keeps a value past the
    /// run, its own or the program's, drops the interpreter instead,
    /// whose collector frees only what nothing else holds.
    pub fn discard(mut self) {
        self.host.discard();
        drop(std::mem::replace(&mut self.host, Box::new(crate::BareHost)));
        self.modules.clear();
        self.loading.clear();
        self.handling.clear();
        let tracked = std::mem::take(&mut self.tracked);
        self.tracked_at.clear();
        let live: Vec<crate::live::Live> = tracked
            .iter()
            .filter_map(crate::tracked::Tracked::upgrade)
            .collect();
        drop(tracked);
        for node in &live {
            node.clear();
        }
    }
}

impl Drop for Interpreter {
    fn drop(&mut self) {
        // The host goes first, so that what it held is collected too.
        drop(std::mem::replace(&mut self.host, Box::new(BareHost)));
        self.modules.clear();
        self.loading.clear();
        self.handling.clear();
        self.collect();
    }
}

/// Copies what `scope` binds into the module map `module`.
impl Interpreter {
    /// Brings `module`, when it is a module still running, up to date with
    /// the names it has bound so far, so that reading it from outside (a
    /// member, its `__dict__`) sees them as the language's own modules do.
    pub(crate) fn publish_loading(&self, module: &Value) {
        if self.loading.is_empty() {
            return;
        }
        let Some(map) = module.module_namespace() else {
            return;
        };
        for (name, scope) in &self.loading {
            if let Some(running) = self.modules.get(name).and_then(Value::module_namespace)
                && Rc::ptr_eq(&running, &map)
            {
                publish(scope, module);
                return;
            }
        }
    }
}

fn publish(scope: &Scope, module: &Value) {
    if let Some(map) = module.module_namespace() {
        let mut map = map.borrow_mut();
        for (name, value) in scope.bindings() {
            map.insert_str(&name, value);
        }
    }
}

/// What is wrong with a call of `function` that gave `given` arguments by
/// position and the ones named `names`, when its arguments do not bind:
/// the first of a name given twice, a name that is no parameter or one
/// that has a value by position already (in the order the names were
/// given), more arguments by position than it takes, and parameters left
/// with no value, those given by position first. `defaulted` says whether
/// the parameter at a place has a default.
fn misbound(
    function: &Function,
    defaulted: &dyn Fn(usize) -> bool,
    given: usize,
    names: &[Rc<str>],
) -> Fault {
    use ParameterKind as P;
    let parameters = &function.parameters;
    let name = || function.name.clone();
    if let Some(twice) = names
        .iter()
        .enumerate()
        .find_map(|(at, name)| names[..at].contains(name).then_some(name))
    {
        return Fault::Repeated {
            function: name(),
            parameter: twice.to_string(),
            named: true,
        };
    }
    // The parameters arguments given by position go to: those before one
    // that takes the rest.
    let rest = parameters.iter().position(|p| p.kind == P::Rest);
    let by_position: Vec<usize> = (0..rest.unwrap_or(parameters.len()))
        .filter(|&at| parameters[at].kind == P::Positional)
        .collect();
    let mut bound = vec![false; parameters.len()];
    for &at in by_position.iter().take(given) {
        bound[at] = true;
    }
    let takes_keywords = parameters.iter().any(|p| p.kind == P::Keywords);
    for keyword in names {
        let named = parameters
            .iter()
            .position(|p| matches!(p.kind, P::Positional | P::KeywordOnly) && *p.name == **keyword);
        match named {
            Some(at) if bound[at] => {
                return Fault::Repeated {
                    function: name(),
                    parameter: keyword.to_string(),
                    named: false,
                };
            }
            Some(at) => bound[at] = true,
            None if takes_keywords => {}
            None => {
                return Fault::Unexpected {
                    function: name(),
                    keyword: keyword.to_string(),
                };
            }
        }
    }
    if rest.is_none() && given > by_position.len() {
        return Fault::Excess {
            function: name(),
            least: by_position.iter().filter(|&&at| !defaulted(at)).count(),
            most: by_position.len(),
            given,
            named: (0..parameters.len())
                .filter(|&at| parameters[at].kind == P::KeywordOnly && bound[at])
                .count(),
        };
    }
    let missing = |kind: P| -> Vec<String> {
        (0..parameters.len())
            .filter(|&at| parameters[at].kind == kind && !bound[at] && !defaulted(at))
            .map(|at| parameters[at].name.clone())
            .collect()
    };
    let by_position = missing(P::Positional);
    if !by_position.is_empty() {
        return Fault::Missing {
            function: name(),
            parameters: by_position,
            named: false,
        };
    }
    Fault::Missing {
        function: name(),
        parameters: missing(P::KeywordOnly),
        named: true,
    }
}
