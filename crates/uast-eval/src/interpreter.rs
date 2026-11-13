use crate::{
    Arguments, BareHost, Class, Closure, Code, CompiledBlock, CompiledExpression, CompiledHandlers,
    ErrorKind, Exception, Flow, Host, Map, ModuleSource, Object, Scope, Value,
};
use std::cell::RefCell;
use std::collections::HashMap;
use std::rc::Rc;
use uast_semantic::{Function, Parameter, ParameterKind, Program};

/// Runs semantic programs of any source language, asking its [`Host`] for
/// what the language and the outside world supply.
pub struct Interpreter {
    host: Box<dyn Host>,
    /// Modules imported so far, by name; each runs once.
    modules: HashMap<String, Value>,
    /// The scopes of modules still running, by name, so that a module
    /// imported back while it runs shows what it has bound so far.
    loading: HashMap<String, Rc<Scope>>,
    /// The exceptions whose handlers are running, innermost last, for a
    /// `Raise` with no value.
    pub(crate) handling: Vec<Exception>,
    /// The values the program made that can hold references, for
    /// [`collect`](Self::collect).
    pub(crate) tracked: Vec<crate::tracked::Tracked>,
    pub(crate) swept_at: usize,
    /// Where in `tracked` each watched allocation is, by address.
    pub(crate) tracked_at: std::collections::HashMap<usize, usize>,
    /// How many keys of objects hashed by their class have been numbered
    /// (see [`Key::Hashed`](crate::Key::Hashed)).
    pub(crate) hashed_keys: usize,
    /// The generators whose bodies are running, innermost last.
    pub(crate) running: Vec<Rc<crate::Generator>>,
    /// The scopes of the module and function bodies running, innermost
    /// last.
    pub(crate) calls: Vec<Rc<Scope>>,
}

impl Interpreter {
    pub fn new(host: impl Host) -> Self {
        Self {
            host: Box::new(host),
            modules: HashMap::new(),
            loading: HashMap::new(),
            handling: vec![],
            tracked: vec![],
            swept_at: 64,
            tracked_at: std::collections::HashMap::new(),
            hashed_keys: 0,
            running: vec![],
            calls: vec![],
        }
    }

    /// The exception whose handler is running now, innermost, if any.
    pub fn handled(&self) -> Option<Value> {
        self.handling.last().map(|e| e.value.clone())
    }

    /// The scope of the code running now.
    pub fn current_scope(&self) -> Option<Rc<Scope>> {
        self.calls.last().cloned()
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
        let module = Value::map(Map::namespace());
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
        if let Value::Map(map) = module {
            // Kept in step both ways: what is set on the module binds in
            // its scope, and what its code binds there, later too, is set
            // on the module.
            map.borrow_mut().run_in(&scope);
            scope.keep_namespace(map);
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
        if let Some(module) = self.modules.get(name) {
            if let Some(scope) = self.loading.get(name) {
                publish(scope, module);
            }
            return Ok(module.clone());
        }
        let source = match self.host.import(name) {
            Ok(Some(source)) => source,
            Ok(None) => {
                return Err(self.error(ErrorKind::Import, &format!("no module named {name}")));
            }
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
                return Ok(value);
            }
            ModuleSource::Program(program) => Code::new(program),
            ModuleSource::Compiled(code) => code,
        };
        // Bound before it runs, so a module importing this one back gets
        // it, as far as it has run.
        let module = Value::map(Map::namespace());
        self.modules.insert(name.to_string(), module.clone());
        self.host.module_bound(name, Some(&module));
        if let Err(mut e) = self.run_into(code, &module, Some(name)) {
            self.modules.remove(name);
            self.host.module_bound(name, None);
            // The import it leaves through is the next place to note.
            e.open = true;
            return Err(e);
        }
        Ok(module)
    }

    /// An exception of `kind`, as the host's language raises it.
    pub fn error(&mut self, kind: ErrorKind, message: &str) -> Exception {
        Exception {
            value: self.host.exception(kind, message),
            kind: Some(kind),
            message: message.to_string(),
            trace: vec![],
            open: true,
        }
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
                let body = native.body.clone();
                body(self, arguments)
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
                    None => Err(self.error(
                        ErrorKind::Type,
                        &format!("a {} object cannot be called", object.class.name),
                    )),
                }
            }
            other => Err(self.error(
                ErrorKind::Type,
                &format!("a {} cannot be called", other.kind_name()),
            )),
        }
    }

    /// A new object of `class` with no fields, its constructor not run
    /// (Python's `object.__new__`).
    pub fn allocate(&mut self, class: &Rc<Class>) -> Value {
        let object = Value::Object(Rc::new(Object {
            class: class.clone(),
            fields: Rc::new(RefCell::new(Map::data())),
            hash: Default::default(),
        }));
        self.track(&object);
        object
    }

    fn instantiate(&mut self, class: &Rc<Class>, arguments: Arguments) -> Result<Value, Exception> {
        let new = self
            .host
            .protocol_method(crate::Protocol::New)
            .and_then(|name| class.member(name));
        // A class that makes its objects itself takes what its constructor
        // does not.
        let made_itself = matches!(new, Some(Value::Function(_)));
        let object = match new {
            Some(new) => {
                let mut given = arguments.clone();
                given.positional.insert(0, Value::Class(class.clone()));
                let made = self.call(&new, given)?;
                // The constructor runs only on an object of the class.
                match &made {
                    Value::Object(o) if o.class.derives(class) => made,
                    _ => return Ok(made),
                }
            }
            None => self.allocate(class),
        };
        if let Some(constructor) = class.member(&class.constructor) {
            let mut arguments = arguments;
            arguments.positional.insert(0, object.clone());
            self.call(&constructor, arguments)?;
        } else if !made_itself
            && (!arguments.positional.is_empty() || !arguments.keywords.is_empty())
        {
            return Err(self.error(
                ErrorKind::Type,
                &format!("{} takes no arguments", class.name),
            ));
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
        let depth = self.calls.len();
        self.calls.push(scope.clone());
        let mut flow = match code.compiled_function(closure.index) {
            Some(compiled) => (compiled.body)(self, &code, &scope),
            None => self.block(&code, &function.body, &scope),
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

    /// What a call that leaves out an argument with no default fails with.
    fn missing(&mut self, function: &Function, parameter: &Parameter) -> Exception {
        self.error(
            ErrorKind::Type,
            &format!("{} needs the argument {}", function.name, parameter.name),
        )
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
        for (at, (name, _)) in arguments.keywords.iter().enumerate() {
            if arguments.keywords[..at].iter().any(|(k, _)| k == name) {
                return Err(self.error(
                    ErrorKind::Type,
                    &format!("{} got the argument {name} twice", function.name),
                ));
            }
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
                        return Err(self.error(
                            ErrorKind::Type,
                            &format!(
                                "{} got the argument {} twice",
                                function.name, parameter.name
                            ),
                        ));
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
            // A compiled function's defaults are its compiled ones: what
            // the program says of its parameters only repeats them.
            let value = match (value, compiled) {
                (Some(value), _) => value,
                (None, Some(compiled)) => match compiled.defaults.get(at).copied().flatten() {
                    Some(default) => default(self, &code, scope)?,
                    None => return Err(self.missing(function, parameter)),
                },
                (None, None) => match &parameter.default {
                    Some(default) => self.expression(&code, default, scope)?,
                    None => return Err(self.missing(function, parameter)),
                },
            };
            scope.define(&parameter.name, value);
        }
        if positional.next().is_some() {
            return Err(self.error(
                ErrorKind::Type,
                &format!("{} was given too many arguments", function.name),
            ));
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
                if let Some((k, _)) = keywords.first() {
                    return Err(self.error(
                        ErrorKind::Type,
                        &format!("{} has no parameter {k}", function.name),
                    ));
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
        let Value::Map(map) = module else {
            return;
        };
        for (name, scope) in &self.loading {
            if let Some(Value::Map(running)) = self.modules.get(name)
                && Rc::ptr_eq(running, map)
            {
                publish(scope, module);
                return;
            }
        }
    }
}

fn publish(scope: &Scope, module: &Value) {
    if let Value::Map(map) = module {
        let mut map = map.borrow_mut();
        for (name, value) in scope.bindings() {
            map.insert_str(&name, value);
        }
    }
}
