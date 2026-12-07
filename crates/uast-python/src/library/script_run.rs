use crate::library::exception_class::ExceptionClass;
use crate::library::format::py_str;
use crate::library::path_module::{join, normpath, split};
use crate::library::{
    Captured, CompiledModules, Environment, EvaluatedModule, Programs, PythonHost,
    ScriptEnvironment,
};
use std::rc::Rc;
use uast_eval::{Code, Exception, Interpreter, ModuleSource, Value};

/// What running a Python script in-process came to: its exit status and
/// what it printed.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct ScriptRun {
    pub status: i32,
    pub stdout: String,
    pub stderr: String,
}

impl ScriptRun {
    /// Runs the script at `script` with `args`, in working directory `dir`,
    /// as `python3 script args...` would: modules are found beside the
    /// script first. An uncaught exception is status 1 with its message on
    /// standard error; `sys.exit` gives its own status.
    pub fn of(script: &str, args: &[String], dir: &str) -> Result<ScriptRun, String> {
        Self::with_programs(script, args, dir, None)
    }

    /// As [`ScriptRun::of`], with `programs` asked first about each program
    /// the script runs.
    pub fn with_programs(
        script: &str,
        args: &[String],
        dir: &str,
        programs: Option<Rc<dyn Programs>>,
    ) -> Result<ScriptRun, String> {
        let mut environment = ScriptEnvironment::new(dir);
        environment.programs = programs;
        Self::within(script, args, environment)
    }

    /// As [`ScriptRun::of`], in `environment`: its working directory, the
    /// variables the script starts with and the programs asked first.
    pub fn within(
        script: &str,
        args: &[String],
        environment: ScriptEnvironment,
    ) -> Result<ScriptRun, String> {
        // The script's own path is taken from the process's directory, as
        // its caller gave it; the script then runs in `dir`.
        let script = &normpath(&match std::env::current_dir() {
            Ok(here) if !script.starts_with('/') => {
                here.join(script).to_string_lossy().into_owned()
            }
            _ => script.to_string(),
        });
        Self::with(environment, script, args)
    }

    /// Runs the script at `script` with `args` in `environment`, as
    /// [`of`](Self::of) does on the machine: `script` is a path in the
    /// environment's own terms, taken from its working directory when
    /// relative, and its modules are found beside it. This is how a script
    /// runs with its file accesses recorded
    /// ([`TracedEnvironment`](crate::TracedEnvironment)) or in the tree it
    /// was written for while its files are elsewhere
    /// ([`MappedEnvironment`](crate::MappedEnvironment)).
    pub fn with(
        environment: impl Environment + Captured + 'static,
        script: &str,
        args: &[String],
    ) -> Result<ScriptRun, String> {
        Self::with_compiled(environment, script, args, CompiledModules::default())
            .map(|(run, _)| run)
    }

    /// As [`with`](Self::with), with `modules` run in place of the files
    /// they were compiled from. Also gives the files that were read and
    /// evaluated as modules, nothing having been compiled for them or the
    /// file having changed since, in the order they were loaded.
    pub fn with_compiled(
        mut environment: impl Environment + Captured + 'static,
        script: &str,
        args: &[String],
        modules: CompiledModules,
    ) -> Result<(ScriptRun, Vec<EvaluatedModule>), String> {
        let script = &if script.starts_with('/') {
            normpath(script)
        } else {
            normpath(&join(&[environment.current_dir(), script.to_string()]))
        };
        let printed = environment.printed();
        let mut argv = vec![script.to_string()];
        argv.extend(args.iter().cloned());
        // The search path: the script's directory, then what `PYTHONPATH`
        // names, each taken from the working directory, as CPython's
        // `site` makes them absolute.
        let mut search = vec![split(script).0];
        let separator = if cfg!(windows) { ';' } else { ':' };
        if let Some((_, named)) = environment
            .variables()
            .into_iter()
            .find(|(k, _)| k == "PYTHONPATH")
            .filter(|(_, v)| !v.is_empty())
        {
            // An empty entry (`lib:`) is the working directory, as
            // CPython's `site` makes it absolute.
            for entry in named.split(separator) {
                let entry = if entry.starts_with('/') {
                    normpath(entry)
                } else {
                    normpath(&join(&[environment.current_dir(), entry.to_string()]))
                };
                if !search.contains(&entry) {
                    search.push(entry);
                }
            }
        }
        let mut host = PythonHost::new(environment, argv, search);
        host.compiled = modules;
        let code = match host.module_source(script, "__main__", false)? {
            ModuleSource::Program(program) => Code::new(program),
            ModuleSource::Compiled(code) => code,
            ModuleSource::Value(_) => return Err(format!("{script}: not a program")),
        };
        let mut interpreter = Interpreter::new(host);
        // The module the run gives back is let go of before the
        // interpreter, whose collector then frees what the program made:
        // held, it would keep everything it reaches (every module the
        // program imported) alive past the run.
        let outcome = interpreter.run_code(code);
        // A program that ended where it was (another took its place, or it
        // left by `os._exit`) runs none of what it kept for its end.
        let ended = outcome.as_ref().is_err_and(Exception::ends);
        let mut status = match outcome {
            Ok(_) => 0,
            Err(e) => exit_status(&mut interpreter, &e),
        };
        if !ended {
            run_exit_functions(&mut interpreter);
            if let Err(e) = crate::library::ffi_module::finalize(&mut interpreter, true) {
                status = exit_status(&mut interpreter, &e);
            }
        }
        let evaluated = interpreter
            .host_as::<PythonHost>()
            .map(|host| std::mem::take(&mut host.evaluated))
            .unwrap_or_default();
        // Nothing the program made is used after it ends.
        interpreter.discard();
        let (stdout, stderr) = printed.take();
        Ok((
            ScriptRun {
                status,
                stdout,
                stderr,
            },
            evaluated,
        ))
    }
}

/// Runs what the program registered with `atexit`, as the interpreter does
/// when it ends: after the program, however it ended, with its status
/// kept. The module reports a function that raises itself.
fn run_exit_functions(i: &mut Interpreter) {
    let Some(host) = i.host_as::<PythonHost>() else {
        return;
    };
    let module = host.modules.borrow().get_str("atexit");
    let run =
        module.and_then(|module| crate::library::builtins::module_holds(&module, "_run_exitfuncs"));
    if let Some(run) = run {
        // What a function raised was reported by the module already.
        let _ = i.call(&run, uast_eval::Arguments::default());
    }
}

/// The status an uncaught exception exits with, after writing what Python
/// would to standard error.
fn exit_status(i: &mut Interpreter, e: &Exception) -> i32 {
    if e.ends() {
        // The system keeps only the low eight bits of a process's status.
        return match &e.value {
            Value::Int(n) => n.rem_euclid(256) as i32,
            _ => 1,
        };
    }
    let (class, args) = match &e.value {
        Value::Object(o) => (o.class.name.to_string(), o.fields.borrow().get_str("args")),
        _ => (String::new(), None),
    };
    if class != ExceptionClass::SystemExit.name() {
        let shown = if class.is_empty() {
            e.message.clone()
        } else {
            let message = match py_str(i, &e.value) {
                Ok(text) => text,
                Err(_) => e.message.clone(),
            };
            format!("{class}: {message}")
        };
        if let Some(host) = i.host_as::<PythonHost>() {
            let mut frames = String::new();
            let mut last = None;
            for (file, offset) in e.trace.iter().rev() {
                let file = file.as_deref().unwrap_or("<unknown>");
                let line = host.line_of(file, *offset);
                if last != Some((file, line)) {
                    frames.push_str(&format!("  File \"{file}\", line {line}\n"));
                }
                last = Some((file, line));
            }
            host.environment.output(
                true,
                &format!("Traceback (most recent call last):\n{frames}{shown}\n"),
            );
        }
        return 1;
    }
    let code = match args {
        Some(Value::Tuple(t)) => t.first().cloned().unwrap_or(Value::None),
        _ => Value::None,
    };
    match code {
        Value::None => 0,
        Value::Bool(b) => i32::from(b),
        // The system keeps only the low eight bits of a process's status.
        Value::Int(n) => n.rem_euclid(256) as i32,
        other => {
            let shown = py_str(i, &other).unwrap_or_default();
            if let Some(host) = i.host_as::<PythonHost>() {
                host.environment.output(true, &format!("{shown}\n"));
            }
            1
        }
    }
}
