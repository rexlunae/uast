//! GN's built-in functions (GN reference, "Buildfile functions"), and
//! calls of templates.
use crate::{
    Caller, Error, NodeKind,
    config_def::ConfigDef,
    exec::{kind, parts, text},
    frame::Frame,
    label::Label,
    loader::{BOOTSTRAP, Loader},
    parsed_file::ParsedFile,
    paths, pattern,
    scope::Scope,
    syntax,
    target_def::TargetDef,
    template::Template,
    toolchain_def::ToolchainDef,
    value::{Members, Value},
};
use std::rc::Rc;
use uast_build::TargetKind;
use uast_core::NodeId;

impl Loader<'_> {
    pub(crate) fn call(
        &mut self,
        frame: &Frame,
        scope: &Scope,
        id: NodeId,
    ) -> Result<Value, Error> {
        let file = frame.file.clone();
        let p = parts(&file, id);
        let name = text(&file, p[0]).to_string();
        let args = parts(&file, p[1]);
        let block = p.get(2).copied();
        let result = if self.settings.elsewhere {
            match self.computed_from_unknown(frame, scope, id, &name, &args, block) {
                Ok(Some(unknown)) => Ok(unknown),
                Ok(None) => self.call_named(frame, scope, id, &name, &args, block),
                Err(e) => Err(e),
            }
        } else {
            self.call_named(frame, scope, id, &name, &args, block)
        };
        if self.settings.elsewhere {
            let file_ptr = Rc::as_ptr(&file) as usize;
            for &a in &args {
                self.given.remove(&(file_ptr, a));
            }
        }
        result.map_err(|mut e| {
            if e.trace.len() < 64 && !matches!(name.as_str(), "assert") {
                let start = file.tree.node(id).span.start as usize;
                let place = Error::at(&file.name, &file.source, start, "");
                e.trace.push(format!(
                    "{name}() at {}:{}:{}",
                    place.path, place.line, place.column
                ));
            }
            e
        })
    }

    fn args(&mut self, frame: &Frame, scope: &Scope, args: &[NodeId]) -> Result<Vec<Value>, Error> {
        args.iter().map(|&a| self.eval(frame, scope, a)).collect()
    }

    fn string_arg(
        &self,
        frame: &Frame,
        id: NodeId,
        value: &Value,
        what: &str,
    ) -> Result<String, Error> {
        // What the machine could not say, where only a string will do (a
        // target's name, a path): the machine's answer, noted.
        if let Value::Unknown(u) = value
            && let Some(Value::Str(s)) = &u.machine
        {
            self.note_unknown(
                frame,
                id,
                &format!("{what} taken as this machine has it, {s:?}, for {}", u.why),
            );
            return Ok(s.to_string());
        }
        value.as_str().map(str::to_owned).ok_or_else(|| {
            self.error_at(
                frame,
                id,
                format!("{what} must be a string, not a {}", value.type_name()),
            )
        })
    }

    fn arity(
        &self,
        frame: &Frame,
        id: NodeId,
        name: &str,
        args: &[NodeId],
        min: usize,
        max: usize,
    ) -> Result<(), Error> {
        if args.len() < min || args.len() > max {
            let want = if min == max {
                format!("{min}")
            } else {
                format!("{min} to {max}")
            };
            return Err(self.error_at(
                frame,
                id,
                format!("{name}() takes {want} arguments, not {}", args.len()),
            ));
        }
        Ok(())
    }

    fn need_block(
        &self,
        frame: &Frame,
        id: NodeId,
        name: &str,
        block: Option<NodeId>,
    ) -> Result<NodeId, Error> {
        block.ok_or_else(|| self.error_at(frame, id, format!("{name}() needs a {{ }} block")))
    }

    pub(crate) fn call_named(
        &mut self,
        frame: &Frame,
        scope: &Scope,
        id: NodeId,
        name: &str,
        args: &[NodeId],
        block: Option<NodeId>,
    ) -> Result<Value, Error> {
        // As in GN, a template comes before the function of its name: a
        // build may redefine a target type as a template that adds to
        // every target of that type.
        if TargetKind::from_name(name).is_some()
            && !self.expanding.iter().any(|t| t == name)
            && let Some(template) = scope.template(name)
        {
            self.arity(frame, id, name, args, 1, 1)?;
            let target_name = self.eval(frame, scope, args[0])?;
            let target_name = self.string_arg(frame, args[0], &target_name, "a target's name")?;
            self.invoke(frame, scope, name, template, &target_name, block)?;
            return Ok(Value::None);
        }
        if let Some(kind) = TargetKind::from_name(name) {
            self.arity(frame, id, name, args, 1, 1)?;
            let target_name = self.eval(frame, scope, args[0])?;
            let target_name = self.string_arg(frame, args[0], &target_name, "a target's name")?;
            let block = self.need_block(frame, id, name, block)?;
            self.define_target(frame, scope, kind, name, &target_name, block)?;
            return Ok(Value::None);
        }
        match name {
            "target" => {
                self.arity(frame, id, name, args, 2, 2)?;
                let values = self.args(frame, scope, args)?;
                let kind_name = self.string_arg(frame, args[0], &values[0], "the target type")?;
                let target_name = self.string_arg(frame, args[1], &values[1], "a target's name")?;
                let block = self.need_block(frame, id, name, block)?;
                // As for a direct call: a template of the type's name comes
                // first, except inside that template's own expansion.
                let template = scope
                    .template(&kind_name)
                    .filter(|_| !self.expanding.contains(&kind_name));
                if let Some(template) = template {
                    self.invoke(
                        frame,
                        scope,
                        &kind_name,
                        template,
                        &target_name,
                        Some(block),
                    )?;
                } else if let Some(kind) = TargetKind::from_name(&kind_name) {
                    self.define_target(frame, scope, kind, &kind_name, &target_name, block)?;
                } else if let Some(template) = scope.template(&kind_name) {
                    self.invoke(
                        frame,
                        scope,
                        &kind_name,
                        template,
                        &target_name,
                        Some(block),
                    )?;
                } else {
                    return Err(self.error_at(
                        frame,
                        args[0],
                        format!("{kind_name} is not a target type"),
                    ));
                }
                Ok(Value::None)
            }
            "assert" => {
                self.arity(frame, id, name, args, 1, 2)?;
                match self.eval(frame, scope, args[0])? {
                    Value::Bool(true) => Ok(Value::None),
                    Value::Unknown(u) if u.machine == Some(Value::Bool(true)) => Ok(Value::None),
                    // An assert on what the machine could not say is about
                    // the machine, not the code: noted, not held to.
                    Value::Unknown(u) => {
                        let message = match args.get(1) {
                            Some(&m) => self.eval(frame, scope, m)?.to_interpolated(),
                            None => "assertion failed".into(),
                        };
                        let message = message.lines().next().unwrap_or_default().to_string();
                        self.note_unknown(
                            frame,
                            id,
                            &format!("assert not held to, on {}: {message}", u.why),
                        );
                        Ok(Value::None)
                    }
                    Value::Bool(false) => {
                        let message = match args.get(1) {
                            Some(&m) => self.eval(frame, scope, m)?,
                            None => Value::str("assertion failed"),
                        };
                        // An assert whose own words name what the machine
                        // could not say (an SDK's version, for another
                        // platform) is about the machine too: its condition
                        // was reached through that unknown.
                        if self.settings.elsewhere
                            && let Some(why) = message.unknown_in()
                        {
                            let message = message.to_interpolated();
                            let message = message.lines().next().unwrap_or_default();
                            self.note_unknown(
                                frame,
                                id,
                                &format!("assert not held to, on {why}: {message}"),
                            );
                            return Ok(Value::None);
                        }
                        let message = message.to_interpolated();
                        let error = self.error_at(frame, id, format!("assert: {message}"));
                        if self.settings.elsewhere {
                            self.left_out = Some(format!("stops at {error}"));
                        }
                        Err(error)
                    }
                    other => Err(self.error_at(
                        frame,
                        args[0],
                        format!("assert() needs a boolean, not a {}", other.type_name()),
                    )),
                }
            }
            "defined" => {
                self.arity(frame, id, name, args, 1, 1)?;
                let file = frame.file.clone();
                let arg = args[0];
                match kind(&file, arg) {
                    NodeKind::Identifier => Ok(Value::Bool(
                        self.lookup(frame, scope, text(&file, arg)).is_some(),
                    )),
                    NodeKind::ScopeAccess => {
                        let p = parts(&file, arg);
                        let member = text(&file, p[1]);
                        match self.eval(frame, scope, p[0])? {
                            Value::Scope(m, caller) => {
                                Ok(Value::Bool(self.member(&m, caller, member).is_some()))
                            }
                            Value::Unknown(u) => Ok(Value::unknown(
                                &u.why,
                                match &u.machine {
                                    Some(Value::Scope(m, caller)) => {
                                        Some(Value::Bool(self.member(m, *caller, member).is_some()))
                                    }
                                    _ => None,
                                },
                            )),
                            other => Err(self.error_at(
                                frame,
                                arg,
                                format!("a {} has no members", other.type_name()),
                            )),
                        }
                    }
                    // `defined(scope[key])`, as Chromium's
                    // //build/config/ios/BUILD.gn asks of a CPU's mapping.
                    NodeKind::ArrayAccess => {
                        let p = parts(&file, arg);
                        let of = self.eval(frame, scope, p[0])?;
                        let key = self.eval(frame, scope, p[1])?;
                        let has = |this: &Self, of: &Value, key: &Value| -> Result<bool, Error> {
                            match (of, key) {
                                (Value::Scope(m, caller), Value::Str(name)) => {
                                    Ok(this.member(m, *caller, name).is_some())
                                }
                                (Value::List(items), Value::Int(i)) => {
                                    Ok(usize::try_from(*i).is_ok_and(|i| i < items.len()))
                                }
                                (of, key) => Err(this.error_at(
                                    frame,
                                    arg,
                                    format!(
                                        "a {} cannot be indexed by a {}",
                                        of.type_name(),
                                        key.type_name()
                                    ),
                                )),
                            }
                        };
                        if matches!(of, Value::Unknown(_)) || matches!(key, Value::Unknown(_)) {
                            return Ok(self.unknown_of(&[&of, &key], |this, m| {
                                Ok(Value::Bool(has(this, &m[0], &m[1])?))
                            }));
                        }
                        Ok(Value::Bool(has(self, &of, &key)?))
                    }
                    _ => Err(self.error_at(
                        frame,
                        arg,
                        "defined() takes a name, scope.name or scope[key]",
                    )),
                }
            }
            "declare_args" => {
                let block = self.need_block(frame, id, name, block)?;
                let inner = scope.child();
                self.exec_statements(frame, &inner, block)?;
                let overrides = &self.toolchains[frame.toolchain].overrides;
                let mut set = vec![];
                for (arg, default) in inner.members() {
                    let value = overrides.get(&arg).cloned().unwrap_or(default);
                    set.push((arg, value));
                }
                for (arg, value) in set {
                    scope.set(&arg, value);
                }
                Ok(Value::None)
            }
            "foreach" => {
                self.arity(frame, id, name, args, 2, 2)?;
                let file = frame.file.clone();
                if kind(&file, args[0]) != NodeKind::Identifier {
                    return Err(self.error_at(frame, args[0], "foreach() needs a variable name"));
                }
                let var = text(&file, args[0]).to_string();
                let list = match self.eval(frame, scope, args[1])? {
                    Value::List(items) => items,
                    // Over what the machine could not say: over its
                    // answer, or nothing.
                    Value::Unknown(u) => match &u.machine {
                        // Each item is as unknown as the list.
                        Some(Value::List(items)) => Rc::new(
                            items
                                .iter()
                                .map(|i| Value::unknown(&u.why, Some(i.clone())))
                                .collect(),
                        ),
                        _ => {
                            self.note_unknown(frame, args[1], &format!("foreach() over {}", u.why));
                            Rc::new(vec![])
                        }
                    },
                    other => {
                        return Err(self.error_at(
                            frame,
                            args[1],
                            format!("foreach() needs a list, not a {}", other.type_name()),
                        ));
                    }
                };
                let block = self.need_block(frame, id, name, block)?;
                let saved = scope.get_own(&var);
                self.looping.push(var.clone());
                let mut ran = Ok(());
                for item in list.iter() {
                    scope.set(&var, item.clone());
                    ran = self.exec_statements(frame, scope, block).map(|_| ());
                    if ran.is_err() {
                        break;
                    }
                }
                self.looping.pop();
                ran?;
                match saved {
                    Some(v) => scope.set(&var, v),
                    None => {
                        scope.remove(&var);
                    }
                }
                Ok(Value::None)
            }
            "forward_variables_from" => {
                self.arity(frame, id, name, args, 2, 3)?;
                let values = self.args(frame, scope, args)?;
                let (from, caller) = match &values[0] {
                    Value::Scope(m, caller) => (m.clone(), *caller),
                    Value::None => (Rc::new(Members::new()), Caller::default()),
                    other => {
                        return Err(self.error_at(
                            frame,
                            args[0],
                            format!(
                                "forward_variables_from() reads a scope, not a {}",
                                other.type_name()
                            ),
                        ));
                    }
                };
                let exclude: Vec<String> = match values.get(2) {
                    Some(Value::List(items)) => items
                        .iter()
                        .filter_map(|v| v.as_str().map(str::to_owned))
                        .collect(),
                    Some(other) => {
                        return Err(self.error_at(
                            frame,
                            args[2],
                            format!("the exclusions must be a list, not a {}", other.type_name()),
                        ));
                    }
                    None => vec![],
                };
                match &values[1] {
                    Value::Str(s) if &**s == "*" => {
                        for (k, v) in from.iter() {
                            // As in GN, this clobbers, `target_name` too,
                            // and leaves private (`_`) names behind.
                            if !k.starts_with('_') && !exclude.iter().any(|e| **e == **k) {
                                scope.set(k, v.clone());
                            }
                        }
                    }
                    Value::List(names) => {
                        for n in names.iter() {
                            let n = self.string_arg(frame, args[1], n, "a variable name")?;
                            if let Some(v) = self.member(&from, caller, n.as_str()) {
                                scope.set(&n, v.clone());
                            }
                        }
                    }
                    other => {
                        return Err(self.error_at(
                            frame,
                            args[1],
                            format!("forward_variables_from() takes \"*\" or a list of names, not {other}"),
                        ));
                    }
                }
                Ok(Value::None)
            }
            "template" => {
                self.arity(frame, id, name, args, 1, 1)?;
                let value = self.eval(frame, scope, args[0])?;
                let template_name = self.string_arg(frame, args[0], &value, "a template's name")?;
                let body = self.need_block(frame, id, name, block)?;
                let looped = self
                    .looping
                    .iter()
                    .filter_map(|v| Some((v.clone(), scope.get(v)?)))
                    .collect();
                let template = Rc::new(Template {
                    file: frame.file.clone(),
                    body,
                    closure: Rc::downgrade(&scope.0),
                    looped,
                });
                scope
                    .0
                    .borrow_mut()
                    .templates
                    .insert(Rc::from(template_name.as_str()), template);
                Ok(Value::None)
            }
            "set_defaults" => {
                self.arity(frame, id, name, args, 1, 1)?;
                let value = self.eval(frame, scope, args[0])?;
                let kind_name = self.string_arg(frame, args[0], &value, "a target type")?;
                let block = self.need_block(frame, id, name, block)?;
                let inner = scope.child();
                self.exec_statements(frame, &inner, block)?;
                scope
                    .0
                    .borrow_mut()
                    .defaults
                    .insert(Rc::from(kind_name.as_str()), Rc::new(inner.members()));
                Ok(Value::None)
            }
            "set_default_toolchain" => {
                self.arity(frame, id, name, args, 1, 1)?;
                let value = self.eval(frame, scope, args[0])?;
                let label = self.string_arg(frame, args[0], &value, "a toolchain label")?;
                let label = Label::parse(&label, &frame.dir, "")
                    .map_err(|e| self.error_at(frame, args[0], e))?;
                if self.default_toolchain.is_empty() {
                    self.default_toolchain = label.without_toolchain();
                }
                Ok(Value::None)
            }
            "config" => {
                self.arity(frame, id, name, args, 1, 1)?;
                let value = self.eval(frame, scope, args[0])?;
                let config_name = self.string_arg(frame, args[0], &value, "a config's name")?;
                let block = self.need_block(frame, id, name, block)?;
                let inner = scope.child();
                self.exec_statements(frame, &inner, block)?;
                let label = self.label_here(frame, &config_name);
                let values = self.settle(frame, id, inner.members());
                let configs = self.labels(frame, &values, "configs", id)?;
                for c in &configs {
                    self.request(c, &label);
                }
                let key = label.to_string();
                if self.configs.contains_key(&key) {
                    return Err(self.error_at(frame, id, format!("{key} is defined twice")));
                }
                if let Some(journal) = self.journal() {
                    journal.configs.push(key.clone());
                }
                self.configs.insert(
                    key,
                    ConfigDef {
                        dir: frame.dir.to_string(),
                        values,
                        configs,
                    },
                );
                Ok(Value::None)
            }
            "toolchain" => {
                self.arity(frame, id, name, args, 1, 1)?;
                let value = self.eval(frame, scope, args[0])?;
                let toolchain_name =
                    self.string_arg(frame, args[0], &value, "a toolchain's name")?;
                let block = self.need_block(frame, id, name, block)?;
                // Toolchains are defined in the default toolchain only.
                if self.toolchains[frame.toolchain].label != self.default_toolchain {
                    return Ok(Value::None);
                }
                let outer = self.building_toolchain.replace(ToolchainDef::default());
                let inner = scope.child();
                let ran = self.exec_statements(frame, &inner, block);
                let mut def =
                    std::mem::replace(&mut self.building_toolchain, outer).unwrap_or_default();
                ran?;
                if let Some(Value::Scope(args, _)) = inner.get_own("toolchain_args") {
                    def.args = self.settle(frame, id, (*args).clone());
                }
                let label = Label::parse(&format!(":{toolchain_name}"), &frame.dir, "")
                    .map_err(|e| self.error_at(frame, args[0], e))?;
                let key = label.without_toolchain();
                if let Some(journal) = self.journal() {
                    journal.toolchains.push(key.clone());
                }
                self.toolchain_defs.insert(key, def);
                Ok(Value::None)
            }
            "tool" => {
                self.arity(frame, id, name, args, 1, 1)?;
                let value = self.eval(frame, scope, args[0])?;
                let tool = self.string_arg(frame, args[0], &value, "a tool's name")?;
                let block = self.need_block(frame, id, name, block)?;
                if self.building_toolchain.is_none() {
                    return Err(self.error_at(frame, id, "tool() is only for toolchain() blocks"));
                }
                let inner = scope.child();
                self.exec_statements(frame, &inner, block)?;
                // A tool is defined whatever its command is made of; its
                // command is kept when it is a string.
                if let Some(def) = self.building_toolchain.as_mut() {
                    let command = match inner.get_own("command") {
                        Some(Value::Str(command)) => command.to_string(),
                        _ => String::new(),
                    };
                    def.tools
                        .insert(crate::tool_kind::ToolKind::from_name(&tool), command);
                }
                Ok(Value::None)
            }
            "pool" => {
                let block = self.need_block(frame, id, name, block)?;
                let inner = scope.child();
                self.exec_statements(frame, &inner, block)?;
                Ok(Value::None)
            }
            "import" => {
                self.arity(frame, id, name, args, 1, 1)?;
                let value = self.eval(frame, scope, args[0])?;
                let path = self.string_arg(frame, args[0], &value, "an import's path")?;
                let file = paths::resolve(&frame.dir, &path);
                let imported = self.import(&file, frame.toolchain)?;
                // The machine's own settings describe the machine; for
                // another platform, what they say is the machine's answer.
                let machine =
                    self.settings.elsewhere && self.settings.machine_files.contains(&file);
                let data = imported.0.borrow();
                let mut target = scope.0.borrow_mut();
                for (k, v) in &data.vars {
                    if !k.starts_with('_') {
                        let v = match v {
                            Value::Bool(_) if machine => Value::unknown(
                                &format!("{k}, which {file} sets for this machine's checkout"),
                                Some(v.clone()),
                            ),
                            v => v.clone(),
                        };
                        target.vars.insert(k.clone(), v);
                    }
                }
                for (k, t) in &data.templates {
                    if !k.starts_with('_') {
                        target.templates.insert(k.clone(), t.clone());
                    }
                }
                for (k, d) in &data.defaults {
                    target.defaults.insert(k.clone(), d.clone());
                }
                Ok(Value::None)
            }
            "not_needed" | "print_stack_trace" | "print" => {
                // Evaluated for their errors only; they change nothing.
                if name == "not_needed" {
                    for &a in args {
                        if kind(&frame.file, a) != NodeKind::Identifier {
                            self.eval(frame, scope, a)?;
                        }
                    }
                } else {
                    self.args(frame, scope, args)?;
                }
                Ok(Value::None)
            }
            "getenv" => {
                self.arity(frame, id, name, args, 1, 1)?;
                let value = self.eval(frame, scope, args[0])?;
                let var = self.string_arg(frame, args[0], &value, "a variable's name")?;
                Ok(Value::str(&self.host.getenv(&var)))
            }
            "read_file" => {
                self.arity(frame, id, name, args, 2, 2)?;
                let values = self.args(frame, scope, args)?;
                let path = self.string_arg(frame, args[0], &values[0], "a file")?;
                let conversion =
                    self.string_arg(frame, args[1], &values[1], "an input conversion")?;
                let path = paths::resolve(&frame.dir, &path);
                if let (Some(why), Some(c)) = (
                    self.written_unknown.get(&path).cloned(),
                    self.written.get(&path).cloned(),
                ) {
                    let read = self.convert(frame, id, &c, &conversion)?;
                    return Ok(Value::unknown(&why, Some(read)));
                }
                let contents = match self.written.get(&path) {
                    Some(c) => c.clone(),
                    None => match self.host.read(&self.system_path(&path)) {
                        Ok(c) => c,
                        Err(e) if self.settings.elsewhere => {
                            let why = format!("read_file({path}): {e}");
                            self.note_unknown(frame, id, &why);
                            return Ok(Value::unknown(&why, None));
                        }
                        Err(e) => return Err(self.error_at(frame, id, e)),
                    },
                };
                self.convert(frame, id, &contents, &conversion)
            }
            "write_file" => {
                self.arity(frame, id, name, args, 2, 3)?;
                let values = self.args(frame, scope, args)?;
                let path = self.string_arg(frame, args[0], &values[0], "a file")?;
                let path = paths::resolve(&frame.dir, &path);
                // Written from what the machine could not say: as the
                // machine has it, and read back as unknown.
                let why = values[1].unknown_in();
                let value = match &why {
                    Some(why) => {
                        self.note_unknown(
                            frame,
                            id,
                            &format!("write_file({path}) written as this machine has {why}"),
                        );
                        self.written_unknown.insert(path.clone(), why.clone());
                        self.settled(&values[1]).unwrap_or_else(|| Value::str(""))
                    }
                    None => {
                        self.written_unknown.remove(&path);
                        values[1].clone()
                    }
                };
                let contents = match &value {
                    Value::List(items) => items
                        .iter()
                        .map(|i| format!("{}\n", i.to_interpolated()))
                        .collect(),
                    Value::Str(s) => s.to_string(),
                    other => other.to_string(),
                };
                self.written.insert(path, contents);
                Ok(Value::None)
            }
            "exec_script" => {
                self.arity(frame, id, name, args, 1, 4)?;
                let values = self.args(frame, scope, args)?;
                let script = self.string_arg(frame, args[0], &values[0], "a script")?;
                let script = paths::resolve(&frame.dir, &script);
                let script_args: Vec<String> = match values.get(1) {
                    Some(Value::List(items)) => items.iter().map(Value::to_interpolated).collect(),
                    Some(Value::None) | None => vec![],
                    Some(other) => vec![other.to_interpolated()],
                };
                let conversion = match values.get(2) {
                    Some(Value::Str(s)) => s.to_string(),
                    _ => String::new(),
                };
                let dir = self.system_path(&self.settings.build_dir.clone());
                let output =
                    match self
                        .host
                        .exec_script(&self.system_path(&script), &script_args, &dir)
                    {
                        Ok(output) => output,
                        // A probe of this machine's toolchain for another
                        // platform: the machine has no answer.
                        Err(e) if self.settings.elsewhere => {
                            let first =
                                e.lines().find(|l| !l.trim().is_empty()).unwrap_or_default();
                            let why = format!("exec_script({script}): {first}");
                            self.note_unknown(frame, id, &why);
                            return Ok(Value::unknown(&why, None));
                        }
                        Err(e) => return Err(self.error_at(frame, id, e)),
                    };
                self.convert(frame, id, &output, &conversion)
            }
            "rebase_path" => {
                self.arity(frame, id, name, args, 1, 3)?;
                let values = self.args(frame, scope, args)?;
                let new_base = match values.get(1) {
                    Some(v) => self.string_arg(frame, args[1], v, "the new base")?,
                    None => String::new(),
                };
                let current_base = match values.get(2) {
                    Some(v) => self.string_arg(frame, args[2], v, "the current base")?,
                    None => ".".into(),
                };
                let map = |this: &Self, v: &Value| -> Result<Value, Error> {
                    let s = this.string_arg(frame, args[0], v, "a path")?;
                    Ok(Value::str(&this.rebase(
                        &frame.dir,
                        &s,
                        &new_base,
                        &current_base,
                    )))
                };
                match &values[0] {
                    Value::List(items) => Ok(Value::list(
                        items
                            .iter()
                            .map(|v| map(self, v))
                            .collect::<Result<_, _>>()?,
                    )),
                    v => map(self, v),
                }
            }
            "get_path_info" => {
                self.arity(frame, id, name, args, 2, 2)?;
                let values = self.args(frame, scope, args)?;
                let what = self.string_arg(frame, args[1], &values[1], "what to get")?;
                let map = |this: &Self, v: &Value| -> Result<Value, Error> {
                    let s = this.string_arg(frame, args[0], v, "a path")?;
                    this.path_info(frame, args[1], &s, &what)
                        .map(|s| Value::str(&s))
                };
                match &values[0] {
                    Value::List(items) => Ok(Value::list(
                        items
                            .iter()
                            .map(|v| map(self, v))
                            .collect::<Result<_, _>>()?,
                    )),
                    v => map(self, v),
                }
            }
            "get_label_info" => {
                self.arity(frame, id, name, args, 2, 2)?;
                let values = self.args(frame, scope, args)?;
                let label = self.string_arg(frame, args[0], &values[0], "a label")?;
                let what = self.string_arg(frame, args[1], &values[1], "what to get")?;
                let current = self.toolchains[frame.toolchain].label.clone();
                let label = Label::parse(&label, &frame.dir, &current)
                    .map_err(|e| self.error_at(frame, args[0], e))?;
                let out_dir = self.out_dir_of(&label.toolchain);
                let rel = label.dir.trim_start_matches('/').trim_end_matches('/');
                let under = |base: String| {
                    if rel.is_empty() {
                        base
                    } else {
                        format!("{base}/{rel}")
                    }
                };
                Ok(Value::str(&match what.as_str() {
                    "name" => label.name.clone(),
                    "dir" => paths::label_dir(&label.dir).to_string(),
                    "target_gen_dir" => under(format!("{out_dir}/gen")),
                    "target_out_dir" => under(format!("{out_dir}/obj")),
                    "root_gen_dir" => format!("{out_dir}/gen"),
                    "root_out_dir" => out_dir,
                    "toolchain" => label.toolchain.clone(),
                    "label_no_toolchain" => label.without_toolchain(),
                    "label_with_toolchain" => label.to_string(),
                    other => {
                        return Err(self.error_at(
                            frame,
                            args[1],
                            format!("get_label_info() cannot get {other:?}"),
                        ));
                    }
                }))
            }
            "get_target_outputs" => {
                self.arity(frame, id, name, args, 1, 1)?;
                let value = self.eval(frame, scope, args[0])?;
                let label = self.string_arg(frame, args[0], &value, "a label")?;
                let current = self.toolchains[frame.toolchain].label.clone();
                let label = Label::parse(&label, &frame.dir, &current)
                    .map_err(|e| self.error_at(frame, args[0], e))?;
                let def = self.targets.get(&label.to_string()).ok_or_else(|| {
                    self.error_at(frame, args[0], format!("{label} is not defined yet (get_target_outputs() reads targets defined earlier in the same file)"))
                })?;
                let outputs = self
                    .outputs_of(def)
                    .map_err(|e| self.error_at(frame, id, e))?;
                Ok(Value::strings(outputs))
            }
            "process_file_template" => {
                self.arity(frame, id, name, args, 2, 2)?;
                let values = self.args(frame, scope, args)?;
                let sources = self.string_list(frame, args[0], &values[0])?;
                let templates = match &values[1] {
                    Value::Str(s) => vec![s.to_string()],
                    v => self.string_list(frame, args[1], v)?,
                };
                let toolchain = self.toolchains[frame.toolchain].label.clone();
                let mut out = vec![];
                for source in &sources {
                    let source = paths::resolve(&frame.dir, source);
                    for t in &templates {
                        out.push(
                            self.substitute(t, &source, &frame.dir, &toolchain, false)
                                .map_err(|e| self.error_at(frame, args[1], e))?,
                        );
                    }
                }
                Ok(Value::strings(out))
            }
            "string_join" => {
                self.arity(frame, id, name, args, 2, 2)?;
                let values = self.args(frame, scope, args)?;
                let sep = self.string_arg(frame, args[0], &values[0], "the separator")?;
                let items = self.string_list(frame, args[1], &values[1])?;
                Ok(Value::str(&items.join(&sep)))
            }
            "string_replace" => {
                self.arity(frame, id, name, args, 3, 4)?;
                let values = self.args(frame, scope, args)?;
                let s = self.string_arg(frame, args[0], &values[0], "the string")?;
                let old = self.string_arg(frame, args[1], &values[1], "what to replace")?;
                let new = self.string_arg(frame, args[2], &values[2], "the replacement")?;
                let max = match values.get(3) {
                    Some(Value::Int(n)) => *n as usize,
                    _ => usize::MAX,
                };
                Ok(Value::str(&if old.is_empty() {
                    s
                } else {
                    s.replacen(&old, &new, max)
                }))
            }
            "string_split" => {
                self.arity(frame, id, name, args, 1, 2)?;
                let values = self.args(frame, scope, args)?;
                let s = self.string_arg(frame, args[0], &values[0], "the string")?;
                Ok(match values.get(1) {
                    Some(sep) => {
                        let sep = self.string_arg(frame, args[1], sep, "the separator")?;
                        Value::strings(s.split(sep.as_str()))
                    }
                    None => Value::strings(s.split_whitespace()),
                })
            }
            "len" => {
                // GN's len(): the items of a list, or the bytes of a string.
                self.arity(frame, id, name, args, 1, 1)?;
                let values = self.args(frame, scope, args)?;
                let n = match &values[0] {
                    Value::List(items) => items.len(),
                    Value::Str(s) => s.len(),
                    other => {
                        return Err(self.error_at(
                            frame,
                            args[0],
                            format!(
                                "len() takes a list or a string, not a {}",
                                other.type_name()
                            ),
                        ));
                    }
                };
                Ok(Value::Int(i64::try_from(n).unwrap_or(i64::MAX)))
            }
            "split_list" => {
                self.arity(frame, id, name, args, 2, 2)?;
                let values = self.args(frame, scope, args)?;
                let items = values[0]
                    .as_list()
                    .ok_or_else(|| self.error_at(frame, args[0], "split_list() splits a list"))?
                    .to_vec();
                let n = match values[1] {
                    Value::Int(n) if n > 0 => n as usize,
                    _ => {
                        return Err(self.error_at(
                            frame,
                            args[1],
                            "split_list() needs a positive count",
                        ));
                    }
                };
                let (size, extra) = (items.len() / n, items.len() % n);
                let mut out = vec![];
                let mut at = 0;
                for i in 0..n {
                    let len = size + usize::from(i < extra);
                    out.push(Value::list(items[at..at + len].to_vec()));
                    at += len;
                }
                Ok(Value::list(out))
            }
            "filter_include" | "filter_exclude" => {
                self.arity(frame, id, name, args, 2, 2)?;
                let values = self.args(frame, scope, args)?;
                let items = values[0].as_list().ok_or_else(|| {
                    self.error_at(frame, args[0], format!("{name}() filters a list"))
                })?;
                let patterns = self.string_list(frame, args[1], &values[1])?;
                let include = name == "filter_include";
                let kept = items
                    .iter()
                    .filter(|v| {
                        let s = v.to_interpolated();
                        patterns.iter().any(|p| pattern::matches(p, &s)) == include
                    })
                    .cloned()
                    .collect();
                Ok(Value::list(kept))
            }
            "filter_labels_include" | "filter_labels_exclude" | "label_matches" => {
                self.arity(frame, id, name, args, 2, 2)?;
                let values = self.args(frame, scope, args)?;
                let patterns = self.string_list(frame, args[1], &values[1])?;
                let current = self.toolchains[frame.toolchain].label.clone();
                let matches = |this: &Self, label: &str| -> Result<bool, Error> {
                    let label = Label::parse(label, &frame.dir, &current)
                        .map_err(|e| this.error_at(frame, args[0], e))?;
                    Ok(patterns
                        .iter()
                        .any(|p| label_pattern_matches(p, &frame.dir, &label)))
                };
                if name == "label_matches" {
                    let label = self.string_arg(frame, args[0], &values[0], "a label")?;
                    return Ok(Value::Bool(matches(self, &label)?));
                }
                let include = name == "filter_labels_include";
                let mut kept = vec![];
                for item in self.string_list(frame, args[0], &values[0])? {
                    if matches(self, &item)? == include {
                        kept.push(Value::str(&item));
                    }
                }
                Ok(Value::list(kept))
            }
            "expand_directory" => {
                self.arity(frame, id, name, args, 1, 2)?;
                let values = self.args(frame, scope, args)?;
                let dir = self.string_arg(frame, args[0], &values[0], "a directory")?;
                let recursive = matches!(values.get(1), Some(Value::Bool(true)));
                let dir = paths::resolve_dir(&frame.dir, &dir);
                // For another platform, a directory outside the tree is
                // that platform's (its SDK's or system root's), not this
                // machine's, and one missing here may be in what it has:
                // neither is read.
                // A system-absolute path inside the tree (`rebase_path(dir,
                // "")`) is the tree's.
                if self.settings.elsewhere && !self.in_tree(&dir).starts_with("//") {
                    let why = format!("expand_directory({dir}), outside the tree");
                    self.note_unknown(frame, id, &why);
                    return Ok(Value::unknown(&why, None));
                }
                let mut files = vec![];
                let mut pending = vec![dir];
                while let Some(d) = pending.pop() {
                    let mut entries = match self.host.list_dir(&self.system_path(&d)) {
                        Ok(entries) => entries,
                        Err(e) if self.settings.elsewhere => {
                            let why = format!("expand_directory: {e}");
                            self.note_unknown(frame, id, &why);
                            return Ok(Value::unknown(&why, None));
                        }
                        Err(e) => return Err(self.error_at(frame, id, e)),
                    };
                    entries.sort();
                    for (entry, is_dir) in entries {
                        if is_dir {
                            if recursive {
                                pending.push(format!("{d}{entry}/"));
                            }
                        } else {
                            files.push(format!("{d}{entry}"));
                        }
                    }
                }
                files.sort();
                Ok(Value::strings(files))
            }
            "string_hash" => {
                // GN: the first four bytes of the string's SHA-256, in hex.
                self.arity(frame, id, name, args, 1, 1)?;
                let value = self.eval(frame, scope, args[0])?;
                let s = self.string_arg(frame, args[0], &value, "the string")?;
                let digest = <sha2::Sha256 as sha2::Digest>::digest(s.as_bytes());
                Ok(Value::str(
                    &digest[..4]
                        .iter()
                        .map(|b| format!("{b:02x}"))
                        .collect::<String>(),
                ))
            }
            "path_exists" => {
                self.arity(frame, id, name, args, 1, 1)?;
                let value = self.eval(frame, scope, args[0])?;
                let path = self.string_arg(frame, args[0], &value, "a path")?;
                let path = paths::resolve(&frame.dir, &path);
                let system = self.system_path(&path);
                let exists = self.written.contains_key(&path)
                    || self.host.exists(&system)
                    || self.host.is_dir(&system);
                // For another platform, a file missing here may be one its
                // SDK or sysroot has: the machine says no, but only for
                // itself.
                Ok(if exists || !self.settings.elsewhere {
                    Value::Bool(exists)
                } else {
                    Value::unknown(
                        &format!("whether {path} is there, which this machine does not have"),
                        Some(Value::Bool(false)),
                    )
                })
            }
            _ => match scope.template(name) {
                Some(template) => {
                    self.arity(frame, id, name, args, 0, 1)?;
                    let target_name = match args.first() {
                        Some(&a) => {
                            let v = self.eval(frame, scope, a)?;
                            self.string_arg(frame, a, &v, "a target's name")?
                        }
                        None => String::new(),
                    };
                    self.invoke(frame, scope, name, template, &target_name, block)?;
                    Ok(Value::None)
                }
                None => Err(self.error_at(
                    frame,
                    id,
                    format!("{name}() is not a function or a template"),
                )),
            },
        }
    }

    fn string_list(&self, frame: &Frame, id: NodeId, value: &Value) -> Result<Vec<String>, Error> {
        match value {
            Value::List(items) => items
                .iter()
                .map(|v| self.string_arg(frame, id, v, "each item"))
                .collect(),
            other => Err(self.error_at(
                frame,
                id,
                format!("expected a list, not a {}", other.type_name()),
            )),
        }
    }

    /// The label of `name` in the directory and toolchain running now.
    fn label_here(&self, frame: &Frame, name: &str) -> Label {
        Label {
            dir: frame.dir.to_string(),
            name: name.to_string(),
            toolchain: self.toolchains[frame.toolchain].label.clone(),
        }
    }

    /// The labels in list variable `var` of `values`.
    fn labels(
        &self,
        frame: &Frame,
        values: &Members,
        var: &str,
        id: NodeId,
    ) -> Result<Vec<Label>, Error> {
        let current = self.toolchains[frame.toolchain].label.clone();
        match values.get(var) {
            None => Ok(vec![]),
            Some(Value::List(items)) => items
                .iter()
                .map(|v| {
                    let s = self.string_arg(frame, id, v, var)?;
                    Label::parse(&s, &frame.dir, &current)
                        .map_err(|e| self.error_at(frame, id, format!("{var}: {e}")))
                })
                .collect(),
            Some(other) => Err(self.error_at(
                frame,
                id,
                format!("{var} must be a list, not a {}", other.type_name()),
            )),
        }
    }

    fn define_target(
        &mut self,
        frame: &Frame,
        scope: &Scope,
        kind: TargetKind,
        function: &str,
        name: &str,
        block: NodeId,
    ) -> Result<(), Error> {
        let inner = scope.child();
        if let Some(defaults) = scope.defaults(function) {
            for (k, v) in defaults.iter() {
                inner.set(k, v.clone());
            }
        }
        inner.set("target_name", Value::str(name));
        self.exec_statements(frame, &inner, block)?;
        inner.remove("target_name");
        let values = self.settle(frame, block, inner.members());
        let label = self.label_here(frame, name);
        let id = block;
        let def = TargetDef {
            label: label.clone(),
            kind,
            dir: frame.dir.to_string(),
            deps: self.labels(frame, &values, "deps", id)?,
            public_deps: self.labels(frame, &values, "public_deps", id)?,
            data_deps: self.labels(frame, &values, "data_deps", id)?,
            gen_deps: self.labels(frame, &values, "gen_deps", id)?,
            validations: self.labels(frame, &values, "validations", id)?,
            configs: self.labels(frame, &values, "configs", id)?,
            public_configs: self.labels(frame, &values, "public_configs", id)?,
            all_dependent_configs: self.labels(frame, &values, "all_dependent_configs", id)?,
            values,
        };
        let key = label.to_string();
        if self.targets.contains_key(&key) {
            return Err(self.error_at(frame, block, format!("{key} is defined twice")));
        }
        self.targets.insert(key.clone(), def);
        if let Some(journal) = self.journal() {
            journal.targets.push(key.clone());
        }
        if frame.toolchain != BOOTSTRAP
            && (label.toolchain == self.default_toolchain || self.is_wanted(&key))
        {
            self.want(&label);
        }
        Ok(())
    }

    /// Runs template `template` for a target named `name`.
    fn invoke(
        &mut self,
        frame: &Frame,
        scope: &Scope,
        template_name: &str,
        template: Rc<Template>,
        name: &str,
        block: Option<NodeId>,
    ) -> Result<(), Error> {
        let invoker = scope.child();
        if let Some(defaults) = scope.defaults(template_name) {
            for (k, v) in defaults.iter() {
                invoker.set(k, v.clone());
            }
        }
        // As in GN, the invocation's block knows the name it was called
        // with, and the template reads it as `invoker.target_name`.
        invoker.set("target_name", Value::str(name));
        if let Some(block) = block {
            self.exec_statements(frame, &invoker, block)?;
        }
        let closure = template.closure.upgrade().map(Scope).ok_or_else(|| {
            self.error_at(
                frame,
                template.body,
                format!("{template_name}() was defined in a scope that is gone"),
            )
        })?;
        let body_scope = closure.child();
        for (name, value) in &template.looped {
            if closure.get(name).is_none() {
                body_scope.set(name, value.clone());
            }
        }
        let id = self.next_invoker;
        self.next_invoker += 1;
        body_scope.set(
            "invoker",
            Value::Scope(Rc::new(invoker.members()), Caller(Some(id))),
        );
        body_scope.set("target_name", Value::str(name));
        let body_frame = Frame {
            file: template.file.clone(),
            dir: frame.dir.clone(),
            toolchain: frame.toolchain,
        };
        self.invokers.push((id, scope.clone(), frame.clone()));
        self.expanding.push(template_name.to_string());
        let result = self.exec_statements(&body_frame, &body_scope, template.body);
        self.expanding.pop();
        self.invokers.pop();
        result
    }

    /// Reads `text` as `exec_script` and `read_file` are told to.
    fn convert(
        &mut self,
        frame: &Frame,
        id: NodeId,
        text: &str,
        conversion: &str,
    ) -> Result<Value, Error> {
        let (trim, conversion) = match conversion.strip_prefix("trim ") {
            Some(rest) => (true, rest),
            None => (false, conversion),
        };
        let text = if trim { text.trim() } else { text };
        Ok(match conversion {
            "" => Value::None,
            "string" => Value::str(text),
            "list lines" => {
                let mut lines: Vec<&str> = text.split('\n').collect();
                if lines.last() == Some(&"") {
                    lines.pop();
                }
                Value::strings(lines.into_iter().map(|l| if trim { l.trim() } else { l }))
            }
            "value" => {
                let source = format!("_ = {text}\n");
                let scope = self.run_snippet(frame, id, source)?;
                scope.get_own("_").unwrap_or_default()
            }
            "scope" => {
                let scope = self.run_snippet(frame, id, text.to_string())?;
                Value::scope(scope.members())
            }
            "json" => {
                let json: serde_json::Value = serde_json::from_str(text)
                    .map_err(|e| self.error_at(frame, id, format!("not JSON: {e}")))?;
                from_json(&json).map_err(|e| self.error_at(frame, id, e))?
            }
            other => {
                return Err(self.error_at(
                    frame,
                    id,
                    format!("{other:?} is not an input conversion"),
                ));
            }
        })
    }

    /// Runs `source` as GN in a scope of its own.
    fn run_snippet(&mut self, frame: &Frame, id: NodeId, source: String) -> Result<Scope, Error> {
        let name = format!("{} (converted input)", frame.file.name);
        let tree =
            syntax::parse(&source, &name).map_err(|e| self.error_at(frame, id, e.to_string()))?;
        let file = Rc::new(ParsedFile { name, source, tree });
        let scope = Scope::new(None);
        self.exec_file(&file, &frame.dir.clone(), frame.toolchain, &scope)?;
        Ok(scope)
    }

    /// `rebase_path(input, new_base, current_base)` run in directory `dir`.
    pub(crate) fn rebase(
        &self,
        dir: &str,
        input: &str,
        new_base: &str,
        current_base: &str,
    ) -> String {
        let current = paths::resolve_dir(dir, current_base);
        let path = paths::resolve(&current, input);
        let root = self.root_string();
        let system = |p: &str| -> String {
            match p.strip_prefix("//") {
                Some(rest) => paths::normalize(&format!("{root}/{rest}")),
                None => p.to_string(),
            }
        };
        if new_base.is_empty() {
            let mut out = system(&path);
            if out.len() > 1 && out.ends_with('/') && !paths::ends_with_slash(input) {
                out.pop();
            }
            return out;
        }
        let base = paths::resolve_dir(dir, new_base);
        let (from, to) = if base.starts_with("//") == path.starts_with("//") {
            (base, path)
        } else {
            (system(&base), system(&path))
        };
        let mut out = paths::relative(&from, &to);
        if out.ends_with('/') && !paths::ends_with_slash(input) && out != "./" {
            out.pop();
        }
        if out == "./" && !paths::ends_with_slash(input) {
            out = ".".into();
        }
        out
    }

    fn path_info(
        &self,
        frame: &Frame,
        id: NodeId,
        input: &str,
        what: &str,
    ) -> Result<String, Error> {
        let file = paths::file_part(input);
        let (stem, ext) = match file.rfind('.') {
            Some(i) => (&file[..i], &file[i + 1..]),
            None => (file, ""),
        };
        let out_dir = self.toolchains[frame.toolchain].out_dir.clone();
        let abs_dir = || -> String {
            let p = paths::resolve(&frame.dir, input);
            let d = if paths::ends_with_slash(input) {
                p.as_str()
            } else {
                paths::dir_of(&p)
            };
            d.trim_start_matches('/').trim_end_matches('/').to_string()
        };
        Ok(match what {
            "file" => file.to_string(),
            "name" => stem.to_string(),
            "extension" => ext.to_string(),
            "dir" => {
                let d = paths::dir_of(input);
                match d.trim_end_matches(paths::is_slash) {
                    "" if d.is_empty() => ".".into(),
                    // A root keeps its separators: `//`, or `/` however
                    // the system root is written.
                    "" if d.starts_with("//") => "//".into(),
                    "" => "/".into(),
                    trimmed => trimmed.to_string(),
                }
            }
            "abspath" => paths::resolve(&frame.dir, input),
            "gen_dir" | "out_dir" => {
                let sub = if what == "gen_dir" { "gen" } else { "obj" };
                let rel = abs_dir();
                if rel.is_empty() {
                    format!("{out_dir}/{sub}")
                } else {
                    format!("{out_dir}/{sub}/{rel}")
                }
            }
            other => {
                return Err(self.error_at(
                    frame,
                    id,
                    format!("get_path_info() cannot get {other:?}"),
                ));
            }
        })
    }

    /// The output directory of toolchain `label` (`//out/Default/name` for a
    /// toolchain other than the default).
    pub(crate) fn out_dir_of(&self, label: &str) -> String {
        let build = paths::label_dir(&self.settings.build_dir).to_string();
        if label.is_empty() || label == self.default_toolchain {
            build
        } else {
            let name = label.rsplit(':').next().unwrap_or("");
            format!("{build}/{name}")
        }
    }

    /// `template` with GN's `{{source...}}` placeholders filled for `source`
    /// (source-absolute), for a target in `dir`. For a `bundle_data`
    /// target, `bundle` keeps the bundle placeholders
    /// (`{{bundle_resources_dir}}` and the like) as they are: GN fills
    /// them from the `create_bundle` that takes the data, so such an
    /// output names no file by itself.
    pub(crate) fn substitute(
        &self,
        template: &str,
        source: &str,
        dir: &str,
        toolchain: &str,
        bundle: bool,
    ) -> Result<String, String> {
        let out_dir = self.out_dir_of(toolchain);
        let file = paths::file_part(source);
        let (stem, ext) = match file.rfind('.') {
            Some(i) => (&file[..i], &file[i + 1..]),
            None => (file, ""),
        };
        let source_dir = paths::label_dir(paths::dir_of(source)).to_string();
        let rel = paths::dir_of(source)
            .trim_start_matches('/')
            .trim_end_matches('/')
            .to_string();
        let under = |sub: &str| {
            if rel.is_empty() {
                format!("{out_dir}/{sub}")
            } else {
                format!("{out_dir}/{sub}/{rel}")
            }
        };
        let mut out = String::new();
        let mut rest = template;
        while let Some(open) = rest.find("{{") {
            out.push_str(&rest[..open]);
            let close = rest[open..]
                .find("}}")
                .ok_or_else(|| format!("{template:?} has \"{{{{\" with no \"}}}}\""))?
                + open;
            let name = &rest[open + 2..close];
            out.push_str(&match name {
                "source" => source.to_string(),
                "source_file_part" => file.to_string(),
                "source_name_part" => stem.to_string(),
                "source_extension" => ext.to_string(),
                "source_dir" => source_dir.clone(),
                "source_root_relative_dir" => rel.clone(),
                "source_gen_dir" => under("gen"),
                "source_out_dir" => under("obj"),
                "source_target_relative" => paths::relative(dir, source),
                "bundle_root_dir"
                | "bundle_contents_dir"
                | "bundle_resources_dir"
                | "bundle_executable_dir"
                    if bundle =>
                {
                    format!("{{{{{name}}}}}")
                }
                other => return Err(format!("{{{{{other}}}}} is not a source placeholder")),
            });
            rest = &rest[close + 2..];
        }
        out.push_str(rest);
        if bundle && out.starts_with("{{") {
            return Ok(out);
        }
        Ok(paths::resolve(dir, &out))
    }

    /// `path` (resolved) made source-absolute when it is a system-absolute
    /// path inside the tree, as GN reads such a path.
    pub(crate) fn in_tree(&self, path: &str) -> String {
        if path.starts_with("//") {
            return path.to_string();
        }
        let root = self.root_string();
        match path.strip_prefix(&root).and_then(|r| r.strip_prefix('/')) {
            Some(rest) => format!("//{rest}"),
            None => path.to_string(),
        }
    }

    /// The files a target writes, source-absolute.
    pub(crate) fn outputs_of(&self, def: &TargetDef) -> Result<Vec<String>, String> {
        let strings = |var: &str| -> Vec<String> {
            match def.values.get(var) {
                Some(Value::List(items)) => items
                    .iter()
                    .filter_map(|v| v.as_str().map(str::to_owned))
                    .collect(),
                Some(Value::Str(s)) => vec![s.to_string()],
                _ => vec![],
            }
        };
        let outputs = strings("outputs");
        Ok(match def.kind {
            TargetKind::Action | TargetKind::GeneratedFile => outputs
                .iter()
                .map(|o| paths::resolve(&def.dir, o))
                .collect(),
            TargetKind::ActionForEach | TargetKind::Copy | TargetKind::BundleData => {
                let mut out = vec![];
                for source in strings("sources") {
                    let source = self.in_tree(&paths::resolve(&def.dir, &source));
                    let bundle = def.kind == TargetKind::BundleData;
                    for o in &outputs {
                        out.push(self.substitute(
                            o,
                            &source,
                            &def.dir,
                            &def.label.toolchain,
                            bundle,
                        )?);
                    }
                }
                out
            }
            _ => vec![],
        })
    }
}

/// Whether `label` matches label pattern `pattern` (`*`, `//dir/*`,
/// `//dir:*`, `//dir:name`, each with an optional `(toolchain)`), read
/// relative to `dir`.
fn label_pattern_matches(pattern: &str, dir: &str, label: &Label) -> bool {
    let (pattern, toolchain) = match pattern.find('(') {
        Some(open) => (
            &pattern[..open],
            Some(pattern[open + 1..].trim_end_matches(')')),
        ),
        None => (pattern, None),
    };
    if let Some(tc) = toolchain {
        match Label::parse(tc, dir, "") {
            Ok(tc) if tc.without_toolchain() == label.toolchain => {}
            _ => return false,
        }
    }
    if pattern == "*" {
        return true;
    }
    if let Some(prefix) = pattern.strip_suffix("/*") {
        let prefix = paths::resolve_dir(dir, if prefix.is_empty() { "/" } else { prefix });
        return label.dir.starts_with(&prefix);
    }
    if let Some(prefix) = pattern.strip_suffix(":*") {
        let prefix = paths::resolve_dir(dir, if prefix.is_empty() { "." } else { prefix });
        return label.dir == prefix;
    }
    match Label::parse(pattern, dir, &label.toolchain) {
        Ok(p) => p.dir == label.dir && p.name == label.name,
        Err(_) => false,
    }
}

/// A JSON value as a GN value: objects become scopes.
fn from_json(json: &serde_json::Value) -> Result<Value, String> {
    Ok(match json {
        serde_json::Value::Null => Value::None,
        serde_json::Value::Bool(b) => Value::Bool(*b),
        serde_json::Value::Number(n) => {
            Value::Int(n.as_i64().ok_or_else(|| format!("{n} is not an integer"))?)
        }
        serde_json::Value::String(s) => Value::str(s),
        serde_json::Value::Array(items) => {
            Value::list(items.iter().map(from_json).collect::<Result<_, _>>()?)
        }
        serde_json::Value::Object(map) => {
            let mut members = Members::new();
            for (k, v) in map {
                members.insert(Rc::from(k.as_str()), from_json(v)?);
            }
            Value::scope(members)
        }
    })
}
