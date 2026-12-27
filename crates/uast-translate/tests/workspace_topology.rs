use std::collections::{BTreeMap, HashSet};
use std::path::{Path, PathBuf};
use std::process::Command;
use std::sync::Mutex;
use std::time::Duration;
use uast_build::{
    BuildError, BuildGraph, BuildLoader, BuildSelection, BuildSystem, Platform, PlatformNames,
    Target, TargetKind,
};
use uast_core::{ByteOrder, ProgressMark, ProgressPhase, ProgressSink, Span, TaskGuard};
use uast_semantic::{
    BinaryOp, Declaration, DeclarationKind, Expression, ExpressionKind, Field, Function, Global,
    GlobalInit, GlobalMeta, Hold, Implementation, InterfaceMethod, Literal, Member, MemberRole,
    Module, ModuleId, Parameter, Place, Program, Signedness, Statement, TypeDefinition, TypeId,
    TypeMeta, TypedHandler, ValueType, Visibility,
};
use uast_translate::{
    BuildLoaderRegistry, Frontend, FrontendError, FrontendInput, FrontendRegistry, LanguageId,
    LoweredUnit, TranslateRequest, WorkspacePlan, translate,
};

const I32: ValueType = ValueType::Fixed {
    bits: 32,
    signedness: Signedness::Signed,
};
const I64: ValueType = ValueType::Fixed {
    bits: 64,
    signedness: Signedness::Signed,
};
const U8: ValueType = ValueType::Fixed {
    bits: 8,
    signedness: Signedness::Unsigned,
};
const POINTER: ValueType = ValueType::Pointer;

fn temp_dir(name: &str) -> PathBuf {
    Path::new(env!("CARGO_TARGET_TMPDIR"))
        .join("workspace-topology")
        .join(format!("{name}-{}", std::process::id()))
}

fn write(root: &Path, relative: &str, contents: &str) {
    let path = root.join(relative);
    if let Some(parent) = path.parent() {
        std::fs::create_dir_all(parent).unwrap();
    }
    std::fs::write(path, contents).unwrap();
}

fn expression(kind: ExpressionKind) -> Expression {
    Expression::new(kind, Span::EMPTY)
}

fn name(value: &str) -> Expression {
    expression(ExpressionKind::Name(value.into()))
}

fn int(value: i64, bits: u16) -> Expression {
    expression(ExpressionKind::Literal(Literal::Fixed {
        value: value.to_string(),
        bits,
        signedness: Signedness::Signed,
    }))
}

fn binary(op: BinaryOp, left: Expression, right: Expression) -> Expression {
    expression(ExpressionKind::Binary {
        op,
        left: Box::new(left),
        right: Box::new(right),
    })
}

fn call(function: &str, arguments: Vec<Expression>) -> Expression {
    expression(ExpressionKind::Call {
        function: function.into(),
        arguments,
    })
}

fn load(value_type: ValueType, address: Expression) -> Expression {
    expression(ExpressionKind::Load {
        value_type,
        address: Box::new(address),
        order: match value_type {
            ValueType::Fixed { bits: 8, .. } => None,
            _ => Some(ByteOrder::Little),
        },
    })
}

fn address(root: &str) -> Expression {
    expression(ExpressionKind::Address(Place {
        root: root.into(),
        path: vec![],
    }))
}

fn convert(to: ValueType, value: Expression) -> Expression {
    expression(ExpressionKind::Convert {
        to,
        value: Box::new(value),
    })
}

fn bind(bound: &str, value_type: ValueType, value: Expression) -> Statement {
    Statement::Let {
        name: bound.into(),
        value_type: Some(value_type),
        value,
        span: Span::EMPTY,
    }
}

fn assign(bound: &str, value: Expression) -> Statement {
    Statement::Assign {
        name: bound.into(),
        value,
        span: Span::EMPTY,
    }
}

fn ret(value: Expression) -> Statement {
    Statement::Return { value }
}

fn field_of(value: Expression, field: &str) -> Expression {
    expression(ExpressionKind::Field {
        value: Box::new(value),
        field: field.into(),
    })
}

fn record(name: &str, fields: &[&str]) -> TypeDefinition {
    TypeDefinition::Record {
        name: name.into(),
        fields: fields
            .iter()
            .map(|field| Field {
                name: (*field).into(),
                value_type: I32,
            })
            .collect(),
        overlapping: false,
        span: Span::EMPTY,
    }
}

fn tuple_field(value_type: ValueType, fields: &[(&str, i64)]) -> Expression {
    expression(ExpressionKind::Record {
        value_type,
        fields: fields
            .iter()
            .map(|(field, value)| ((*field).into(), int(*value, 32)))
            .collect(),
    })
}

fn function(
    function_name: &str,
    parameters: &[(&str, ValueType)],
    return_type: ValueType,
    body: Vec<Statement>,
) -> Function {
    Function {
        name: function_name.into(),
        parameters: parameters
            .iter()
            .map(|(param, ty)| Parameter::new(*param, *ty, Span::EMPTY))
            .collect(),
        return_type,
        body,
        span: Span::EMPTY,
    }
}

fn target(kind: TargetKind, sources: &[&str], deps: &[&str]) -> Target {
    let mut target = Target::new(kind, "//build/toolchain:host");
    target.sources = sources.iter().map(|source| (*source).to_string()).collect();
    target.deps = deps.iter().map(|dep| (*dep).to_string()).collect();
    target
}

fn build_graph(
    targets: Vec<(&str, TargetKind, &[&str], &[&str])>,
    defaults: &[&str],
) -> BuildGraph {
    let mut map = BTreeMap::new();
    for (label, kind, sources, deps) in targets {
        map.insert(label.to_string(), target(kind, sources, deps));
    }
    BuildGraph {
        system: BuildSystem::Other("synthetic".into()),
        build_dir: String::new(),
        targets: map,
        default_targets: defaults.iter().map(|label| (*label).to_string()).collect(),
        toolchains: BTreeMap::new(),
        platforms: PlatformNames::default(),
        configured: Some(Platform {
            os: "linux".into(),
            cpu: "x86_64".into(),
        }),
        unknown: Vec::new(),
    }
}

fn build_graph_owned(
    targets: Vec<(String, TargetKind, Vec<String>, Vec<String>)>,
    defaults: Vec<String>,
) -> BuildGraph {
    let mut map = BTreeMap::new();
    for (label, kind, sources, deps) in targets {
        let mut target = Target::new(kind, "//build/toolchain:host");
        target.sources = sources;
        target.deps = deps;
        map.insert(label, target);
    }
    BuildGraph {
        system: BuildSystem::Other("synthetic".into()),
        build_dir: String::new(),
        targets: map,
        default_targets: defaults,
        toolchains: BTreeMap::new(),
        platforms: PlatformNames::default(),
        configured: Some(Platform {
            os: "linux".into(),
            cpu: "x86_64".into(),
        }),
        unknown: Vec::new(),
    }
}

struct GraphLoader {
    graph: BuildGraph,
}

impl BuildLoader for GraphLoader {
    fn system(&self) -> BuildSystem {
        BuildSystem::Other("synthetic".into())
    }

    fn detect_root(&self, root: &Path) -> bool {
        root.join("synthetic.build").is_file()
    }

    fn load(
        &self,
        _root: &Path,
        _selection: &BuildSelection,
        _sink: &dyn ProgressSink,
    ) -> Result<BuildGraph, BuildError> {
        Ok(self.graph.clone())
    }
}

#[derive(Default)]
struct Capture {
    events: Mutex<Vec<String>>,
}

impl ProgressSink for Capture {
    fn phase_start(&self, phase: ProgressPhase, detail: &str) {
        self.events
            .lock()
            .unwrap()
            .push(format!("phase {phase:?}: {detail}"));
    }

    fn task_start(&self, phase: ProgressPhase, label: &str) -> TaskGuard<'_> {
        self.events
            .lock()
            .unwrap()
            .push(format!("task {phase:?}: {label}"));
        TaskGuard::new(self, phase, label)
    }

    fn task_end(&self, phase: ProgressPhase, label: &str) {
        self.events
            .lock()
            .unwrap()
            .push(format!("end {phase:?}: {label}"));
    }

    fn ready(&self, count: u64) {
        self.events.lock().unwrap().push(format!("ready {count}"));
    }

    fn outcome(&self, mark: ProgressMark, label: &str, elapsed: Option<Duration>, detail: &str) {
        self.events
            .lock()
            .unwrap()
            .push(format!("outcome {mark:?} {label} {elapsed:?} {detail}"));
    }

    fn warn(&self, message: &str) {
        self.events.lock().unwrap().push(format!("warn {message}"));
    }
}

/// Lowers a synthetic source whose trimmed contents are a function name
/// returning `1`.
struct NamedFunctionFrontend;

impl Frontend for NamedFunctionFrontend {
    fn language(&self) -> LanguageId {
        LanguageId::Other("synthetic".into())
    }

    fn handles_file(
        &self,
        path: &Path,
        _context: &uast_translate::FileContext<'_>,
    ) -> Option<uast_translate::FileRole> {
        (path.extension().and_then(|extension| extension.to_str()) == Some("syn"))
            .then_some(uast_translate::FileRole::CompiledUnit)
    }

    fn lower(
        &self,
        input: &FrontendInput<'_>,
        _sink: &dyn ProgressSink,
    ) -> Result<LoweredUnit, FrontendError> {
        let function_name = input.source.trim().to_string();
        if function_name.is_empty() {
            return Err(FrontendError::new("empty synthetic source"));
        }
        let program = Program {
            functions: vec![function(&function_name, &[], I32, vec![ret(int(1, 32))])],
            ..Program::default()
        };
        Ok(LoweredUnit::new(self.language(), input.path, program))
    }
}

fn sum_body() -> Vec<Statement> {
    let loop_body = vec![
        bind(
            "byte",
            U8,
            load(U8, binary(BinaryOp::Add, name("p"), name("i"))),
        ),
        assign(
            "total",
            binary(BinaryOp::Add, name("total"), convert(I32, name("byte"))),
        ),
        assign("i", binary(BinaryOp::Add, name("i"), int(1, 64))),
    ];
    let mut body = vec![bind("i", I64, int(0, 64)), bind("total", I32, int(0, 32))];
    body.push(Statement::While {
        condition: binary(BinaryOp::Less, name("i"), name("n")),
        body: loop_body,
        label: None,
    });
    body.push(ret(name("total")));
    body
}

fn declaration(function_name: &str) -> Declaration {
    Declaration {
        name: function_name.into(),
        parameters: vec![
            Parameter::new("p", POINTER, Span::EMPTY),
            Parameter::new("n", I64, Span::EMPTY),
        ],
        return_type: I32,
        span: Span::EMPTY,
        kind: DeclarationKind::Function,
    }
}

fn library_program(marker: &str) -> Result<LoweredUnit, FrontendError> {
    match marker {
        "a_lib" => {
            let mut program = Program {
                functions: vec![
                    function("a_sum", &[("p", POINTER), ("n", I64)], I32, sum_body()),
                    function("a_public", &[("p", POINTER), ("n", I64)], I32, sum_body()),
                ],
                ..Program::default()
            };
            program
                .claims
                .targets
                .insert("a_sum".into(), vec![Some(U8), None]);
            program
                .claims
                .targets
                .insert("a_public".into(), vec![Some(U8), None]);
            Ok(LoweredUnit::new(
                LanguageId::Other("synthetic".into()),
                PathBuf::new(),
                program,
            )
            .with_exported(HashSet::from(["a_public".to_string()])))
        }
        "b_lib" => {
            let array = ValueType::Aggregate(TypeId(0));
            let use_body = vec![
                bind("buf", array, expression(ExpressionKind::Zero(array))),
                bind("pbuf", POINTER, address("buf")),
                ret(call("a_sum", vec![name("pbuf"), int(4, 64)])),
            ];
            let public_body = vec![ret(call("a_public", vec![name("p"), name("n")]))];
            let program = Program {
                types: vec![TypeDefinition::Array {
                    element: U8,
                    length: 4,
                }],
                functions: vec![
                    function("b_use", &[], I32, use_body),
                    function("b_public", &[("p", POINTER), ("n", I64)], I32, public_body),
                ],
                declarations: vec![declaration("a_sum"), declaration("a_public")],
                ..Program::default()
            };
            Ok(LoweredUnit::new(
                LanguageId::Other("synthetic".into()),
                PathBuf::new(),
                program,
            )
            .with_exported(HashSet::from(["b_public".to_string()])))
        }
        "member_api" => {
            let widget = ValueType::Aggregate(TypeId(0));
            let program = Program {
                types: vec![record("Widget", &["value"])],
                functions: vec![
                    function(
                        "widget_init",
                        &[],
                        widget,
                        vec![ret(tuple_field(widget, &[("value", 8)]))],
                    ),
                    function(
                        "widget_get",
                        &[("w", widget)],
                        I32,
                        vec![ret(field_of(name("w"), "value"))],
                    ),
                ],
                members: vec![
                    Member {
                        of: TypeId(0),
                        function: "widget_init".into(),
                        name: "create".into(),
                        role: MemberRole::Associated,
                    },
                    Member {
                        of: TypeId(0),
                        function: "widget_get".into(),
                        name: "value_of".into(),
                        role: MemberRole::Associated,
                    },
                ],
                ..Program::default()
            };
            Ok(LoweredUnit::new(
                LanguageId::Other("synthetic".into()),
                PathBuf::new(),
                program,
            )
            .with_exported(HashSet::from([
                "widget_init".to_string(),
                "widget_get".to_string(),
            ])))
        }
        "member_app" => {
            let widget = ValueType::Aggregate(TypeId(0));
            let program = Program {
                types: vec![record("Widget", &["value"])],
                functions: vec![
                    function("widget_extra", &[], I32, vec![ret(int(2, 32))]),
                    function(
                        "app_main",
                        &[],
                        I32,
                        vec![
                            bind("w", widget, call("widget_init", vec![])),
                            bind("v", I32, call("widget_get", vec![name("w")])),
                            bind("e", I32, call("widget_extra", vec![])),
                            ret(binary(BinaryOp::Add, name("v"), name("e"))),
                        ],
                    ),
                ],
                members: vec![Member {
                    of: TypeId(0),
                    function: "widget_extra".into(),
                    name: "extra".into(),
                    role: MemberRole::Associated,
                }],
                ..Program::default()
            };
            Ok(LoweredUnit::new(
                LanguageId::Other("synthetic".into()),
                PathBuf::new(),
                program,
            )
            .with_entry("app_main"))
        }
        "trait_app" => {
            let request = ValueType::Aggregate(TypeId(0));
            let request_ref = ValueType::Reference(TypeId(1));
            let program = Program {
                types: vec![
                    record("Request", &["value"]),
                    TypeDefinition::Access {
                        target: request,
                        hold: Hold::Borrowed { mutable: false },
                        nullable: false,
                    },
                ],
                functions: vec![function(
                    "request_handle",
                    &[("r", request_ref)],
                    I32,
                    vec![ret(field_of(
                        expression(ExpressionKind::Target {
                            reference: Box::new(name("r")),
                        }),
                        "value",
                    ))],
                )],
                members: vec![Member {
                    of: TypeId(0),
                    function: "request_handle".into(),
                    name: "handle".into(),
                    role: MemberRole::Method,
                }],
                ..Program::default()
            };
            Ok(LoweredUnit::new(
                LanguageId::Other("synthetic".into()),
                PathBuf::new(),
                program,
            ))
        }
        "trait_api" => {
            let handler = ValueType::Aggregate(TypeId(1));
            let handler_ref = ValueType::Reference(TypeId(2));
            let program = Program {
                types: vec![
                    record("Request", &["value"]),
                    TypeDefinition::Interface {
                        name: "Handler".into(),
                        methods: vec![InterfaceMethod {
                            name: "handle".into(),
                            function: "handler_handle".into(),
                            parameters: vec![Parameter::new("h", handler_ref, Span::EMPTY)],
                            return_type: I32,
                        }],
                        span: Span::EMPTY,
                    },
                    TypeDefinition::Access {
                        target: handler,
                        hold: Hold::Borrowed { mutable: false },
                        nullable: false,
                    },
                ],
                functions: vec![function(
                    "api_run",
                    &[("h", handler_ref)],
                    I32,
                    vec![ret(call("handler_handle", vec![name("h")]))],
                )],
                implementations: vec![Implementation {
                    interface: TypeId(1),
                    of: TypeId(0),
                    functions: vec!["request_handle".into()],
                }],
                ..Program::default()
            };
            Ok(LoweredUnit::new(
                LanguageId::Other("synthetic".into()),
                PathBuf::new(),
                program,
            )
            .with_exported(HashSet::from(["api_run".to_string()])))
        }
        "module_lib" => {
            let program = Program {
                modules: vec![Module {
                    name: "inner".into(),
                    parent: None,
                    visibility: Visibility::Private,
                    imports: vec![],
                }],
                types: vec![record("Shared", &["value"])],
                type_meta: BTreeMap::from([(
                    TypeId(0),
                    TypeMeta {
                        module: Some(ModuleId(0)),
                        visibility: Visibility::Private,
                        ..TypeMeta::default()
                    },
                )]),
                globals: vec![Global {
                    name: "answer".into(),
                    value_type: I32,
                    value: int(7, 32),
                    span: Span::EMPTY,
                    constant: false,
                }],
                global_meta: BTreeMap::from([(
                    "answer".into(),
                    GlobalMeta {
                        module: Some(ModuleId(0)),
                        visibility: Visibility::Private,
                        linkage: uast_semantic::Linkage::External,
                        init_order: GlobalInit::Runtime { priority: 1 },
                        ..GlobalMeta::default()
                    },
                )]),
                functions: vec![function("inner_value", &[], I32, vec![ret(name("answer"))])],
                function_meta: BTreeMap::from([(
                    "inner_value".into(),
                    uast_semantic::FunctionMeta {
                        module: Some(ModuleId(0)),
                        visibility: Visibility::Private,
                        ..uast_semantic::FunctionMeta::default()
                    },
                )]),
                ..Program::default()
            };
            Ok(LoweredUnit::new(
                LanguageId::Other("synthetic".into()),
                PathBuf::new(),
                program,
            )
            .with_exported(HashSet::from(["inner_value".to_string()])))
        }
        "module_app" => {
            let shared = ValueType::Aggregate(TypeId(0));
            let program = Program {
                types: vec![record("Shared", &["value"])],
                functions: vec![function(
                    "app_run",
                    &[],
                    I32,
                    vec![
                        bind("shared", shared, tuple_field(shared, &[("value", 3)])),
                        bind("a", I32, field_of(name("shared"), "value")),
                        bind("b", I32, call("inner_value", vec![])),
                        bind("ans", I32, name("answer")),
                        ret(binary(
                            BinaryOp::Add,
                            binary(BinaryOp::Add, name("a"), name("b")),
                            name("ans"),
                        )),
                    ],
                )],
                ..Program::default()
            };
            Ok(LoweredUnit::new(
                LanguageId::Other("synthetic".into()),
                PathBuf::new(),
                program,
            )
            .with_entry("app_run"))
        }
        "module_tools" => {
            let program = Program {
                functions: vec![function("tools_run", &[], I32, vec![ret(int(1, 32))])],
                ..Program::default()
            };
            Ok(LoweredUnit::new(
                LanguageId::Other("synthetic".into()),
                PathBuf::new(),
                program,
            )
            .with_exported(HashSet::from(["tools_run".to_string()])))
        }
        "base_lib" => {
            let program = Program {
                functions: vec![function("base_value", &[], I32, vec![ret(int(7, 32))])],
                ..Program::default()
            };
            Ok(LoweredUnit::new(
                LanguageId::Other("synthetic".into()),
                PathBuf::new(),
                program,
            )
            .with_exported(HashSet::from(["base_value".to_string()])))
        }
        "mid_lib" => {
            let program = Program {
                functions: vec![function("mid_value", &[], I32, vec![ret(int(1, 32))])],
                ..Program::default()
            };
            Ok(LoweredUnit::new(
                LanguageId::Other("synthetic".into()),
                PathBuf::new(),
                program,
            )
            .with_exported(HashSet::from(["mid_value".to_string()])))
        }
        "transitive_app" => {
            let program = Program {
                functions: vec![function(
                    "transitive_main",
                    &[],
                    I32,
                    vec![ret(call("base_value", vec![]))],
                )],
                ..Program::default()
            };
            Ok(LoweredUnit::new(
                LanguageId::Other("synthetic".into()),
                PathBuf::new(),
                program,
            )
            .with_entry("transitive_main"))
        }
        "shared_source" => {
            let program = Program {
                functions: vec![function("shared_value", &[], I32, vec![ret(int(4, 32))])],
                ..Program::default()
            };
            Ok(LoweredUnit::new(
                LanguageId::Other("synthetic".into()),
                PathBuf::new(),
                program,
            )
            .with_exported(HashSet::from(["shared_value".to_string()])))
        }
        "one_app" => {
            let program = Program {
                functions: vec![function(
                    "one_main",
                    &[],
                    I32,
                    vec![ret(call("shared_value", vec![]))],
                )],
                ..Program::default()
            };
            Ok(LoweredUnit::new(
                LanguageId::Other("synthetic".into()),
                PathBuf::new(),
                program,
            )
            .with_entry("one_main"))
        }
        "two_app" => {
            let program = Program {
                functions: vec![function(
                    "two_main",
                    &[],
                    I32,
                    vec![ret(call("shared_value", vec![]))],
                )],
                ..Program::default()
            };
            Ok(LoweredUnit::new(
                LanguageId::Other("synthetic".into()),
                PathBuf::new(),
                program,
            )
            .with_entry("two_main"))
        }
        "tool_app" => {
            let program = Program {
                functions: vec![function("tool_main", &[], I32, vec![ret(int(3, 32))])],
                ..Program::default()
            };
            Ok(LoweredUnit::new(
                LanguageId::Other("synthetic".into()),
                PathBuf::new(),
                program,
            )
            .with_entry("tool_main"))
        }
        "data_app" => {
            let program = Program {
                functions: vec![function("data_main", &[], I32, vec![ret(int(5, 32))])],
                ..Program::default()
            };
            Ok(LoweredUnit::new(
                LanguageId::Other("synthetic".into()),
                PathBuf::new(),
                program,
            )
            .with_entry("data_main"))
        }
        "exc_provider" => {
            let program = Program {
                functions: vec![function(
                    "provider_raise",
                    &[("x", I32)],
                    I32,
                    vec![
                        Statement::If {
                            condition: binary(BinaryOp::Equal, name("x"), int(0, 32)),
                            then_body: vec![Statement::TypedRaise { value: int(7, 32) }],
                            else_body: vec![],
                        },
                        ret(name("x")),
                    ],
                )],
                ..Program::default()
            };
            Ok(LoweredUnit::new(
                LanguageId::Other("synthetic".into()),
                PathBuf::new(),
                program,
            )
            .with_exported(HashSet::from(["provider_raise".to_string()])))
        }
        "exc_consumer" => {
            let program = Program {
                functions: vec![
                    function(
                        "consumer_wrap",
                        &[],
                        I32,
                        vec![ret(call("provider_raise", vec![int(0, 32)]))],
                    ),
                    function(
                        "consumer_main",
                        &[],
                        I32,
                        vec![
                            Statement::TypedTry {
                                body: vec![
                                    bind("v", I32, call("consumer_wrap", vec![])),
                                    ret(name("v")),
                                ],
                                handlers: vec![TypedHandler {
                                    exception_type: Some(I32),
                                    name: Some("e".into()),
                                    body: vec![ret(name("e"))],
                                }],
                                finally_body: vec![],
                            },
                            ret(int(0, 32)),
                        ],
                    ),
                ],
                ..Program::default()
            };
            Ok(LoweredUnit::new(
                LanguageId::Other("synthetic".into()),
                PathBuf::new(),
                program,
            )
            .with_entry("consumer_main"))
        }
        "shared_type_provider" => {
            let shared = ValueType::Aggregate(TypeId(0));
            let program = Program {
                types: vec![record("SharedThing", &["value"])],
                functions: vec![function(
                    "make_shared",
                    &[],
                    shared,
                    vec![ret(tuple_field(shared, &[("value", 9)]))],
                )],
                ..Program::default()
            };
            Ok(LoweredUnit::new(
                LanguageId::Other("synthetic".into()),
                PathBuf::new(),
                program,
            )
            .with_exported(HashSet::from(["make_shared".to_string()])))
        }
        "shared_type_consumer" => {
            let shared = ValueType::Aggregate(TypeId(0));
            let program = Program {
                types: vec![record("SharedThing", &["value"])],
                functions: vec![function(
                    "shared_main",
                    &[],
                    I32,
                    vec![
                        bind("thing", shared, call("make_shared", vec![])),
                        ret(field_of(name("thing"), "value")),
                    ],
                )],
                ..Program::default()
            };
            Ok(LoweredUnit::new(
                LanguageId::Other("synthetic".into()),
                PathBuf::new(),
                program,
            )
            .with_entry("shared_main"))
        }
        "runtime_base" => {
            let program = Program {
                globals: vec![Global {
                    name: "log".into(),
                    value_type: I32,
                    value: int(0, 32),
                    span: Span::EMPTY,
                    constant: false,
                }],
                functions: vec![
                    function(
                        "record",
                        &[("digit", I32)],
                        I32,
                        vec![
                            assign(
                                "log",
                                binary(
                                    BinaryOp::Add,
                                    binary(BinaryOp::Multiply, name("log"), int(10, 32)),
                                    name("digit"),
                                ),
                            ),
                            ret(name("log")),
                        ],
                    ),
                    function("read_log", &[], I32, vec![ret(name("log"))]),
                ],
                ..Program::default()
            };
            Ok(LoweredUnit::new(
                LanguageId::Other("synthetic".into()),
                PathBuf::new(),
                program,
            )
            .with_exported(HashSet::from([
                "record".to_string(),
                "read_log".to_string(),
            ])))
        }
        "runtime_provider" => {
            let program = Program {
                globals: vec![Global {
                    name: "P".into(),
                    value_type: I32,
                    value: call("record", vec![int(1, 32)]),
                    span: Span::EMPTY,
                    constant: false,
                }],
                global_meta: BTreeMap::from([(
                    "P".into(),
                    GlobalMeta {
                        init_order: GlobalInit::Runtime { priority: 1 },
                        ..GlobalMeta::default()
                    },
                )]),
                functions: vec![function("provider_ping", &[], I32, vec![ret(int(0, 32))])],
                ..Program::default()
            };
            Ok(LoweredUnit::new(
                LanguageId::Other("synthetic".into()),
                PathBuf::new(),
                program,
            )
            .with_exported(HashSet::from(["provider_ping".to_string()])))
        }
        "runtime_consumer" => {
            let program = Program {
                globals: vec![Global {
                    name: "C".into(),
                    value_type: I32,
                    value: call("record", vec![int(2, 32)]),
                    span: Span::EMPTY,
                    constant: false,
                }],
                global_meta: BTreeMap::from([(
                    "C".into(),
                    GlobalMeta {
                        init_order: GlobalInit::Runtime { priority: 2 },
                        ..GlobalMeta::default()
                    },
                )]),
                functions: vec![function(
                    "runtime_main",
                    &[],
                    I32,
                    vec![ret(call("read_log", vec![]))],
                )],
                ..Program::default()
            };
            Ok(LoweredUnit::new(
                LanguageId::Other("synthetic".into()),
                PathBuf::new(),
                program,
            )
            .with_entry("runtime_main"))
        }
        "shared_owner_provider" => {
            let shared = ValueType::Aggregate(TypeId(0));
            let program = Program {
                types: vec![record("SharedThing", &["value"])],
                functions: vec![function(
                    "make_shared",
                    &[],
                    shared,
                    vec![ret(tuple_field(shared, &[("value", 9)]))],
                )],
                ..Program::default()
            };
            Ok(LoweredUnit::new(
                LanguageId::Other("synthetic".into()),
                PathBuf::new(),
                program,
            )
            .with_exported(HashSet::from(["make_shared".to_string()])))
        }
        "shared_owner_mid" => {
            let program = Program {
                functions: vec![function("mid_value", &[], I32, vec![ret(int(1, 32))])],
                ..Program::default()
            };
            Ok(LoweredUnit::new(
                LanguageId::Other("synthetic".into()),
                PathBuf::new(),
                program,
            )
            .with_exported(HashSet::from(["mid_value".to_string()])))
        }
        "shared_owner_app" => {
            let shared = ValueType::Aggregate(TypeId(0));
            let program = Program {
                types: vec![record("SharedThing", &["value"])],
                functions: vec![
                    function(
                        "shared_use",
                        &[],
                        shared,
                        vec![ret(tuple_field(shared, &[("value", 1)]))],
                    ),
                    function(
                        "shared_app_main",
                        &[],
                        I32,
                        vec![
                            bind("t", shared, call("make_shared", vec![])),
                            bind("v", I32, field_of(name("t"), "value")),
                            bind("m", I32, call("mid_value", vec![])),
                            ret(binary(BinaryOp::Add, name("v"), name("m"))),
                        ],
                    ),
                ],
                function_meta: BTreeMap::from([(
                    "shared_use".into(),
                    uast_semantic::FunctionMeta {
                        linkage: uast_semantic::Linkage::LinkOnce,
                        ..uast_semantic::FunctionMeta::default()
                    },
                )]),
                ..Program::default()
            };
            Ok(LoweredUnit::new(
                LanguageId::Other("synthetic".into()),
                PathBuf::new(),
                program,
            )
            .with_entry("shared_app_main"))
        }
        "shared_owner_other" => {
            let shared = ValueType::Aggregate(TypeId(0));
            let program = Program {
                types: vec![record("SharedThing", &["value"])],
                functions: vec![function(
                    "other_value",
                    &[],
                    I32,
                    vec![
                        bind("t", shared, tuple_field(shared, &[("value", 1)])),
                        ret(field_of(name("t"), "value")),
                    ],
                )],
                ..Program::default()
            };
            Ok(LoweredUnit::new(
                LanguageId::Other("synthetic".into()),
                PathBuf::new(),
                program,
            )
            .with_exported(HashSet::from(["other_value".to_string()])))
        }
        "data_dep_lib" => {
            let program = Program {
                globals: vec![Global {
                    name: "P".into(),
                    value_type: I32,
                    value: int(9, 32),
                    span: Span::EMPTY,
                    constant: false,
                }],
                global_meta: BTreeMap::from([(
                    "P".into(),
                    GlobalMeta {
                        init_order: GlobalInit::Runtime { priority: 1 },
                        ..GlobalMeta::default()
                    },
                )]),
                functions: vec![function("provider_value", &[], I32, vec![ret(int(9, 32))])],
                ..Program::default()
            };
            Ok(LoweredUnit::new(
                LanguageId::Other("synthetic".into()),
                PathBuf::new(),
                program,
            )
            .with_exported(HashSet::from(["provider_value".to_string()])))
        }
        "data_dep_app" => {
            let program = Program {
                functions: vec![function("data_dep_main", &[], I32, vec![ret(int(5, 32))])],
                ..Program::default()
            };
            Ok(LoweredUnit::new(
                LanguageId::Other("synthetic".into()),
                PathBuf::new(),
                program,
            )
            .with_entry("data_dep_main"))
        }
        marker if marker.starts_with("diamond|") => {
            let parts: Vec<&str> = marker.split('|').collect();
            let built = |program: Program| {
                LoweredUnit::new(
                    LanguageId::Other("synthetic".into()),
                    PathBuf::new(),
                    program,
                )
            };
            Ok(match parts.as_slice() {
                ["diamond", "split", child, own] => {
                    let program = Program {
                        functions: vec![function(own, &[], I32, vec![ret(call(child, vec![]))])],
                        ..Program::default()
                    };
                    built(program).with_exported(HashSet::from([(*own).to_string()]))
                }
                ["diamond", "join", left, right, own] => {
                    let program = Program {
                        functions: vec![function(
                            own,
                            &[],
                            I32,
                            vec![
                                bind("a", I32, call(left, vec![])),
                                bind("b", I32, call(right, vec![])),
                                ret(binary(BinaryOp::Add, name("a"), name("b"))),
                            ],
                        )],
                        ..Program::default()
                    };
                    built(program).with_exported(HashSet::from([(*own).to_string()]))
                }
                ["diamond", "raise", own] => {
                    let program = Program {
                        functions: vec![function(
                            own,
                            &[],
                            I32,
                            vec![
                                Statement::TypedRaise { value: int(41, 32) },
                                ret(int(0, 32)),
                            ],
                        )],
                        ..Program::default()
                    };
                    built(program).with_exported(HashSet::from([(*own).to_string()]))
                }
                ["diamond", "consumer", left, right] => {
                    let program = Program {
                        functions: vec![
                            function(
                                "top_call",
                                &[],
                                I32,
                                vec![
                                    bind("a", I32, call(left, vec![])),
                                    bind("b", I32, call(right, vec![])),
                                    ret(binary(BinaryOp::Add, name("a"), name("b"))),
                                ],
                            ),
                            function(
                                "typed_catch",
                                &[],
                                I32,
                                vec![
                                    Statement::TypedTry {
                                        body: vec![ret(call("top_call", vec![]))],
                                        handlers: vec![TypedHandler {
                                            exception_type: Some(I32),
                                            name: None,
                                            body: vec![ret(int(770077, 32))],
                                        }],
                                        finally_body: vec![],
                                    },
                                    ret(int(0, 32)),
                                ],
                            ),
                            function(
                                "catch_all",
                                &[],
                                I32,
                                vec![
                                    Statement::TypedTry {
                                        body: vec![ret(call("top_call", vec![]))],
                                        handlers: vec![TypedHandler {
                                            exception_type: None,
                                            name: None,
                                            body: vec![ret(int(550055, 32))],
                                        }],
                                        finally_body: vec![],
                                    },
                                    ret(int(0, 32)),
                                ],
                            ),
                            function(
                                "consumer_main",
                                &[],
                                I32,
                                vec![
                                    bind("typed", I32, call("typed_catch", vec![])),
                                    bind("caught", I32, call("catch_all", vec![])),
                                    ret(binary(BinaryOp::Add, name("typed"), name("caught"))),
                                ],
                            ),
                        ],
                        ..Program::default()
                    };
                    built(program).with_entry("consumer_main")
                }
                _ => return Err(FrontendError::new("malformed diamond marker")),
            })
        }
        _ => Err(FrontendError::new("unknown library source")),
    }
}

/// Lowers the two `a_lib`/`b_lib` synthetic library sources.
struct LibraryFrontend;

impl Frontend for LibraryFrontend {
    fn language(&self) -> LanguageId {
        LanguageId::Other("synthetic".into())
    }

    fn handles_file(
        &self,
        path: &Path,
        _context: &uast_translate::FileContext<'_>,
    ) -> Option<uast_translate::FileRole> {
        (path.extension().and_then(|extension| extension.to_str()) == Some("syn"))
            .then_some(uast_translate::FileRole::CompiledUnit)
    }

    fn lower(
        &self,
        input: &FrontendInput<'_>,
        _sink: &dyn ProgressSink,
    ) -> Result<LoweredUnit, FrontendError> {
        let mut unit = library_program(input.source.trim())?;
        unit.path = input.path.to_path_buf();
        Ok(unit)
    }
}

fn copy_tree(from: &Path, to: &Path) {
    std::fs::create_dir_all(to).unwrap();
    for entry in std::fs::read_dir(from).unwrap() {
        let entry = entry.unwrap();
        let target = to.join(entry.file_name());
        if entry.file_type().unwrap().is_dir() {
            copy_tree(&entry.path(), &target);
        } else {
            std::fs::copy(entry.path(), target).unwrap();
        }
    }
}

fn run_cargo_check(output: &Path, name: &str, workspace: bool) {
    let scratch = Path::new(env!("CARGO_TARGET_TMPDIR")).join(format!(
        "workspace-topology-check-{name}-{}",
        std::process::id()
    ));
    let _ = std::fs::remove_dir_all(&scratch);
    let package = scratch.join("package");
    copy_tree(output, &package);
    let manifest = package.join("Cargo.toml");
    if !workspace {
        let mut contents = std::fs::read_to_string(&manifest).unwrap();
        contents.push_str("\n[workspace]\n");
        std::fs::write(&manifest, contents).unwrap();
    }
    let mut command = Command::new(env!("CARGO"));
    command.args(["check", "--quiet", "--offline"]);
    if workspace {
        command.arg("--workspace");
    }
    command.arg("--manifest-path").arg(&manifest);
    command.env("CARGO_TARGET_DIR", scratch.join("target"));
    let result = command.output().expect("run cargo check");
    let _ = std::fs::remove_dir_all(&scratch);
    assert!(
        result.status.success(),
        "cargo check failed:\nstdout:\n{}\nstderr:\n{}",
        String::from_utf8_lossy(&result.stdout),
        String::from_utf8_lossy(&result.stderr)
    );
}

fn scratch_package(output: &Path, name: &str) -> PathBuf {
    let scratch = Path::new(env!("CARGO_TARGET_TMPDIR")).join(format!(
        "workspace-topology-run-{name}-{}",
        std::process::id()
    ));
    let _ = std::fs::remove_dir_all(&scratch);
    copy_tree(output, &scratch.join("package"));
    scratch
}

fn run_cargo_binary(output: &Path, name: &str, package: &str, expected: i32) {
    let scratch = scratch_package(output, name);
    let manifest = scratch.join("package").join("Cargo.toml");
    let mut command = Command::new(env!("CARGO"));
    command
        .args([
            "run",
            "--quiet",
            "--offline",
            "-p",
            package,
            "--manifest-path",
        ])
        .arg(&manifest);
    command.env("CARGO_TARGET_DIR", scratch.join("target"));
    let result = command.output().expect("run cargo binary");
    let _ = std::fs::remove_dir_all(&scratch);
    assert_eq!(
        result.status.code(),
        Some(expected),
        "cargo run failed:\nstdout:\n{}\nstderr:\n{}",
        String::from_utf8_lossy(&result.stdout),
        String::from_utf8_lossy(&result.stderr)
    );
}

fn run_cargo_test_workspace(output: &Path, name: &str, extra: &[(&str, &str)]) {
    let scratch = scratch_package(output, name);
    let package = scratch.join("package");
    for (relative, contents) in extra {
        write(&package, relative, contents);
    }
    let manifest = package.join("Cargo.toml");
    let mut command = Command::new(env!("CARGO"));
    command
        .args([
            "test",
            "--workspace",
            "--quiet",
            "--offline",
            "--manifest-path",
        ])
        .arg(&manifest);
    command.env("CARGO_TARGET_DIR", scratch.join("target"));
    let result = command.output().expect("run cargo test");
    let _ = std::fs::remove_dir_all(&scratch);
    assert!(
        result.status.success(),
        "cargo test failed:\nstdout:\n{}\nstderr:\n{}",
        String::from_utf8_lossy(&result.stdout),
        String::from_utf8_lossy(&result.stderr)
    );
}

fn translate_graph(
    root: &Path,
    output: &Path,
    graph: &BuildGraph,
    name: &str,
) -> uast_translate::TranslationOutcome {
    let mut frontends = FrontendRegistry::empty();
    frontends.register(Box::new(LibraryFrontend));
    let mut loaders = BuildLoaderRegistry::empty();
    loaders.register(Box::new(GraphLoader {
        graph: graph.clone(),
    }));
    let request = TranslateRequest::new(root, output, name);
    let capture = Capture::default();
    translate(&request, &frontends, &loaders, &capture).expect("the workspace translates")
}

fn prepare_workspace(root: &Path, output: &Path, files: &[(&str, &str)]) {
    let _ = std::fs::remove_dir_all(root);
    let _ = std::fs::remove_dir_all(output);
    std::fs::create_dir_all(root).unwrap();
    write(root, "synthetic.build", "");
    for (path, marker) in files {
        write(root, path, marker);
    }
}

#[test]
fn cyclic_source_sets_condense_into_single_acyclic_crate() {
    let root = temp_dir("cyclic-root");
    let output = temp_dir("cyclic-out");
    let _ = std::fs::remove_dir_all(&root);
    let _ = std::fs::remove_dir_all(&output);
    std::fs::create_dir_all(&root).unwrap();
    write(&root, "synthetic.build", "");
    write(&root, "a.syn", "a_fn");
    write(&root, "b.syn", "b_fn");

    let graph = build_graph(
        vec![
            ("//:A", TargetKind::SourceSet, &["a.syn"], &["//:B"]),
            ("//:B", TargetKind::SourceSet, &["b.syn"], &["//:A"]),
        ],
        &["//:A"],
    );
    let plan = WorkspacePlan::from_build_graph(&graph);
    assert_eq!(plan.crates.len(), 1, "{plan:?}");
    assert!(plan.crates[0].targets.iter().any(|label| label == "//:A"));
    assert!(plan.crates[0].targets.iter().any(|label| label == "//:B"));
    assert!(
        plan.crates[0].dependencies.is_empty(),
        "{:?}",
        plan.crates[0].dependencies
    );

    let mut frontends = FrontendRegistry::empty();
    frontends.register(Box::new(NamedFunctionFrontend));
    let mut loaders = BuildLoaderRegistry::empty();
    loaders.register(Box::new(GraphLoader {
        graph: graph.clone(),
    }));
    let request = TranslateRequest::new(&root, &output, "cyclic");
    let capture = Capture::default();
    let outcome =
        translate(&request, &frontends, &loaders, &capture).expect("cyclic source sets translate");

    let manifest = outcome
        .contents("Cargo.toml")
        .expect("root Cargo.toml emitted");
    assert!(
        !manifest.contains("[workspace]"),
        "one condensed crate emits no workspace: {manifest}"
    );
    let parsed: toml::Value = toml::from_str(manifest).expect("Cargo.toml is TOML");
    let dependencies = parsed
        .get("dependencies")
        .and_then(toml::Value::as_table)
        .cloned()
        .unwrap_or_default();
    assert!(
        dependencies.is_empty(),
        "the condensed crate has no crate dependency cycle: {dependencies:?}"
    );
    let lib = outcome.contents("src/lib.rs").expect("src/lib.rs emitted");
    assert!(lib.contains("fn a_fn"), "{lib}");
    assert!(lib.contains("fn b_fn"), "{lib}");
    assert_eq!(outcome.emitted.len(), 2);

    run_cargo_check(&output, "cyclic", false);
    std::fs::remove_dir_all(&root).unwrap();
    std::fs::remove_dir_all(&output).unwrap();
}

#[test]
fn whole_workspace_infer_references_narrows_internal_calls_while_freezing_public_exports() {
    let root = temp_dir("workspace-root");
    let output = temp_dir("workspace-out");
    let _ = std::fs::remove_dir_all(&root);
    let _ = std::fs::remove_dir_all(&output);
    std::fs::create_dir_all(&root).unwrap();
    write(&root, "synthetic.build", "");
    write(&root, "a.syn", "a_lib");
    write(&root, "b.syn", "b_lib");

    let graph = build_graph(
        vec![
            ("//:a_lib", TargetKind::StaticLibrary, &["a.syn"], &[]),
            (
                "//:b_lib",
                TargetKind::StaticLibrary,
                &["b.syn"],
                &["//:a_lib"],
            ),
        ],
        &["//:b_lib"],
    );
    let mut frontends = FrontendRegistry::empty();
    frontends.register(Box::new(LibraryFrontend));
    let mut loaders = BuildLoaderRegistry::empty();
    loaders.register(Box::new(GraphLoader {
        graph: graph.clone(),
    }));
    let request = TranslateRequest::new(&root, &output, "workspace");
    let capture = Capture::default();
    let outcome =
        translate(&request, &frontends, &loaders, &capture).expect("the workspace translates");

    let manifest: toml::Value = toml::from_str(
        outcome
            .contents("Cargo.toml")
            .expect("workspace Cargo.toml emitted"),
    )
    .expect("workspace Cargo.toml is TOML");
    let members: Vec<&str> = manifest["workspace"]["members"]
        .as_array()
        .expect("workspace members")
        .iter()
        .filter_map(toml::Value::as_str)
        .collect();
    assert!(members.contains(&"a_lib"), "{members:?}");
    assert!(members.contains(&"b_lib"), "{members:?}");

    let a_manifest: toml::Value = toml::from_str(
        outcome
            .contents("a_lib/Cargo.toml")
            .expect("a_lib Cargo.toml emitted"),
    )
    .expect("a_lib Cargo.toml is TOML");
    assert!(
        a_manifest
            .get("dependencies")
            .and_then(|deps| deps.get("b_lib"))
            .is_none(),
        "a_lib must not depend on b_lib: {a_manifest}"
    );
    let b_manifest: toml::Value = toml::from_str(
        outcome
            .contents("b_lib/Cargo.toml")
            .expect("b_lib Cargo.toml emitted"),
    )
    .expect("b_lib Cargo.toml is TOML");
    assert_eq!(
        b_manifest["dependencies"]["a_lib"]["path"].as_str(),
        Some("../a_lib"),
        "{b_manifest}"
    );

    let a_lib = outcome
        .contents("a_lib/src/lib.rs")
        .expect("a_lib/src/lib.rs emitted");
    assert!(
        a_lib.contains("fn a_sum ( mut p : & [ u8 ] ) -> i32"),
        "the internal call narrowed to a slice with no count:\n{a_lib}"
    );
    assert!(
        !a_lib.contains("fn a_sum ( mut p : & [ u8 ] , mut n"),
        "the count parameter is removed from the internal function:\n{a_lib}"
    );
    assert!(
        a_lib.contains("fn a_public ( mut p : * mut u8 , mut n : i64 ) -> i32"),
        "the public exported ABI keeps its pointer and count:\n{a_lib}"
    );
    assert!(
        !a_lib.contains("fn a_public ( mut p : & [ u8 ]"),
        "the public exported ABI is not narrowed:\n{a_lib}"
    );

    let b_lib = outcome
        .contents("b_lib/src/lib.rs")
        .expect("b_lib/src/lib.rs emitted");
    assert!(
        b_lib.contains("a_lib :: a_sum ( & buf [ .. ] )"),
        "the internal cross-crate call narrows to a slice argument with no count:\n{b_lib}"
    );
    assert!(
        b_lib.contains("a_lib :: a_public ( p , n )"),
        "the public cross-crate call keeps its pointer and count:\n{b_lib}"
    );

    run_cargo_check(&output, "workspace", true);
    std::fs::remove_dir_all(&root).unwrap();
    std::fs::remove_dir_all(&output).unwrap();
}

#[test]
fn cross_crate_member_calls_compile_and_run() {
    let root = temp_dir("member-root");
    let output = temp_dir("member-out");
    let _ = std::fs::remove_dir_all(&root);
    let _ = std::fs::remove_dir_all(&output);
    std::fs::create_dir_all(&root).unwrap();
    write(&root, "synthetic.build", "");
    write(&root, "a_widgets.syn", "member_api");
    write(&root, "b_member_app.syn", "member_app");

    let graph = build_graph(
        vec![
            (
                "//:member_api",
                TargetKind::StaticLibrary,
                &["a_widgets.syn"],
                &[],
            ),
            (
                "//:member_app",
                TargetKind::Executable,
                &["b_member_app.syn"],
                &["//:member_api"],
            ),
        ],
        &["//:member_app"],
    );
    let mut frontends = FrontendRegistry::empty();
    frontends.register(Box::new(LibraryFrontend));
    let mut loaders = BuildLoaderRegistry::empty();
    loaders.register(Box::new(GraphLoader {
        graph: graph.clone(),
    }));
    let request = TranslateRequest::new(&root, &output, "member");
    let capture = Capture::default();
    let outcome = translate(&request, &frontends, &loaders, &capture)
        .expect("the member workspace translates");

    let api = outcome
        .contents("member_api/src/lib.rs")
        .expect("member_api/src/lib.rs emitted");
    assert!(api.contains("pub fn create ( )"), "{api}");
    assert!(api.contains("pub fn value_of ( mut w : Widget )"), "{api}");
    assert!(api.contains("pub fn extra ( )"), "{api}");

    let app = outcome
        .contents("member_app/src/main.rs")
        .expect("member_app/src/main.rs emitted");
    assert!(
        app.contains("member_api :: Widget :: create ( )"),
        "a cross-crate associated member is called through its type:\n{app}"
    );
    assert!(
        app.contains("member_api :: Widget :: value_of ( w )"),
        "a cross-crate associated member taking its type resolves through it:\n{app}"
    );
    assert!(
        app.contains("member_api :: Widget :: extra ( )"),
        "a member of a type in another crate stays on its type:\n{app}"
    );

    run_cargo_binary(&output, "member", "member_app", 10);
    std::fs::remove_dir_all(&root).unwrap();
    std::fs::remove_dir_all(&output).unwrap();
}

#[test]
fn cross_crate_trait_impl_compiles_and_dispatches() {
    let root = temp_dir("trait-root");
    let output = temp_dir("trait-out");
    let _ = std::fs::remove_dir_all(&root);
    let _ = std::fs::remove_dir_all(&output);
    std::fs::create_dir_all(&root).unwrap();
    write(&root, "synthetic.build", "");
    write(&root, "a_app.syn", "trait_app");
    write(&root, "b_api.syn", "trait_api");

    let graph = build_graph(
        vec![
            (
                "//:trait_api",
                TargetKind::StaticLibrary,
                &["b_api.syn"],
                &[],
            ),
            (
                "//:trait_app",
                TargetKind::StaticLibrary,
                &["a_app.syn"],
                &["//:trait_api"],
            ),
        ],
        &["//:trait_app"],
    );
    let mut frontends = FrontendRegistry::empty();
    frontends.register(Box::new(LibraryFrontend));
    let mut loaders = BuildLoaderRegistry::empty();
    loaders.register(Box::new(GraphLoader {
        graph: graph.clone(),
    }));
    let request = TranslateRequest::new(&root, &output, "traits");
    let capture = Capture::default();
    let outcome = translate(&request, &frontends, &loaders, &capture)
        .expect("the trait workspace translates");

    let app = outcome
        .contents("trait_app/src/lib.rs")
        .expect("trait_app/src/lib.rs emitted");
    assert!(
        app.contains("impl trait_api :: Handler for Request"),
        "the record's crate implements the external trait:\n{app}"
    );
    assert!(
        app.contains("fn handle ( & self ) -> i32"),
        "the implementation carries the trait method:\n{app}"
    );
    let api = outcome
        .contents("trait_api/src/lib.rs")
        .expect("trait_api/src/lib.rs emitted");
    assert!(api.contains("pub trait Handler"), "{api}");
    assert!(!api.contains("impl trait_api :: Handler"), "{api}");

    run_cargo_test_workspace(
        &output,
        "trait",
        &[(
            "trait_app/tests/dispatch.rs",
            "#[test]\nfn cross_crate_trait_impl_dispatches() {\n    let request = trait_app::Request { value: 9 };\n    assert_eq!(trait_api::api_run(&request), 9);\n}\n",
        )],
    );
    std::fs::remove_dir_all(&root).unwrap();
    std::fs::remove_dir_all(&output).unwrap();
}

#[test]
fn module_scoped_external_items_and_globals_resolve() {
    let root = temp_dir("module-root");
    let output = temp_dir("module-out");
    let _ = std::fs::remove_dir_all(&root);
    let _ = std::fs::remove_dir_all(&output);
    std::fs::create_dir_all(&root).unwrap();
    write(&root, "synthetic.build", "");
    write(&root, "a_lib.syn", "module_lib");
    write(&root, "b_app.syn", "module_app");
    write(&root, "c_tools.syn", "module_tools");

    let graph = build_graph(
        vec![
            (
                "//:provider",
                TargetKind::StaticLibrary,
                &["a_lib.syn"],
                &[],
            ),
            (
                "//:consumer",
                TargetKind::Executable,
                &["b_app.syn"],
                &["//:provider"],
            ),
            ("//:tools", TargetKind::StaticLibrary, &["c_tools.syn"], &[]),
        ],
        &["//:consumer", "//:tools"],
    );
    let mut frontends = FrontendRegistry::empty();
    frontends.register(Box::new(LibraryFrontend));
    let mut loaders = BuildLoaderRegistry::empty();
    loaders.register(Box::new(GraphLoader {
        graph: graph.clone(),
    }));
    let request = TranslateRequest::new(&root, &output, "modules");
    let capture = Capture::default();
    let outcome = translate(&request, &frontends, &loaders, &capture)
        .expect("the module workspace translates");

    let provider = outcome
        .contents("provider/src/lib.rs")
        .expect("provider/src/lib.rs emitted");
    assert!(provider.contains("pub mod inner"), "{provider}");
    let consumer = outcome
        .contents("consumer/src/main.rs")
        .expect("consumer/src/main.rs emitted");
    assert!(
        consumer.contains("provider :: inner :: Shared"),
        "a module-scoped external type resolves through its public module:\n{consumer}"
    );
    assert!(
        consumer.contains("provider :: inner :: inner_value ( )"),
        "a module-scoped external function resolves:\n{consumer}"
    );
    assert!(
        consumer.contains("provider :: inner :: answer"),
        "a module-scoped external global resolves:\n{consumer}"
    );
    let tools = outcome
        .contents("tools/src/lib.rs")
        .expect("tools/src/lib.rs emitted");
    assert!(
        !tools.contains("answer"),
        "an unrelated crate does not force another crate's runtime global:\n{tools}"
    );

    run_cargo_check(&output, "modules", true);
    run_cargo_binary(&output, "modules", "consumer", 17);
    std::fs::remove_dir_all(&root).unwrap();
    std::fs::remove_dir_all(&output).unwrap();
}

#[test]
fn transitive_public_deps_reach_cargo_manifest() {
    let root = temp_dir("transitive-root");
    let output = temp_dir("transitive-out");
    prepare_workspace(
        &root,
        &output,
        &[
            ("base.syn", "base_lib"),
            ("mid.syn", "mid_lib"),
            ("app.syn", "transitive_app"),
        ],
    );
    let mut graph = build_graph(
        vec![
            ("//:base", TargetKind::StaticLibrary, &["base.syn"], &[]),
            ("//:mid", TargetKind::StaticLibrary, &["mid.syn"], &[]),
            ("//:app", TargetKind::Executable, &["app.syn"], &["//:mid"]),
        ],
        &["//:app"],
    );
    graph
        .targets
        .get_mut("//:mid")
        .unwrap()
        .public_deps
        .push("//:base".into());

    let outcome = translate_graph(&root, &output, &graph, "transitive");
    let manifest: toml::Value = toml::from_str(
        outcome
            .contents("app/Cargo.toml")
            .expect("app Cargo.toml emitted"),
    )
    .expect("app Cargo.toml is TOML");
    assert_eq!(
        manifest["dependencies"]["base"]["path"].as_str(),
        Some("../base"),
        "a crate reachable only through public_deps is in the manifest: {manifest}"
    );
    let main = outcome
        .contents("app/src/main.rs")
        .expect("app/src/main.rs emitted");
    assert!(
        main.contains("base :: base_value"),
        "the app calls the transitively reached crate:\n{main}"
    );
    run_cargo_check(&output, "transitive", true);
    run_cargo_binary(&output, "transitive", "app", 7);
    std::fs::remove_dir_all(&root).unwrap();
    std::fs::remove_dir_all(&output).unwrap();
}

#[test]
fn shared_source_set_becomes_importable_library_crate() {
    let root = temp_dir("shared-set-root");
    let output = temp_dir("shared-set-out");
    prepare_workspace(
        &root,
        &output,
        &[
            ("shared.syn", "shared_source"),
            ("one.syn", "one_app"),
            ("two.syn", "two_app"),
        ],
    );
    let graph = build_graph(
        vec![
            ("//:shared", TargetKind::SourceSet, &["shared.syn"], &[]),
            (
                "//:one",
                TargetKind::Executable,
                &["one.syn"],
                &["//:shared"],
            ),
            (
                "//:two",
                TargetKind::Executable,
                &["two.syn"],
                &["//:shared"],
            ),
        ],
        &["//:one", "//:two"],
    );

    let outcome = translate_graph(&root, &output, &graph, "shared_set");
    let shared = outcome
        .contents("shared/src/lib.rs")
        .expect("the shared source set emits a library crate");
    assert!(shared.contains("pub fn shared_value"), "{shared}");
    for name in ["one", "two"] {
        let main = outcome
            .contents(&format!("{name}/src/main.rs"))
            .unwrap_or_else(|| panic!("{name}/src/main.rs emitted"));
        assert!(main.contains("shared :: shared_value"), "{main}");
        let manifest: toml::Value = toml::from_str(
            outcome
                .contents(&format!("{name}/Cargo.toml"))
                .expect("executable manifest emitted"),
        )
        .expect("executable manifest is TOML");
        assert_eq!(
            manifest["dependencies"]["shared"]["path"].as_str(),
            Some("../shared"),
            "{manifest}"
        );
    }
    run_cargo_check(&output, "shared_set", true);
    run_cargo_binary(&output, "shared-set-one", "one", 4);
    run_cargo_binary(&output, "shared-set-two", "two", 4);
    std::fs::remove_dir_all(&root).unwrap();
    std::fs::remove_dir_all(&output).unwrap();
}

#[test]
fn executable_data_deps_stays_a_binary_root() {
    let root = temp_dir("data-deps-root");
    let output = temp_dir("data-deps-out");
    prepare_workspace(
        &root,
        &output,
        &[("tool.syn", "tool_app"), ("data_app.syn", "data_app")],
    );
    let mut graph = build_graph(
        vec![
            ("//:tool", TargetKind::Executable, &["tool.syn"], &[]),
            (
                "//:data_app",
                TargetKind::Executable,
                &["data_app.syn"],
                &[],
            ),
        ],
        &["//:data_app"],
    );
    graph
        .targets
        .get_mut("//:data_app")
        .unwrap()
        .data_deps
        .push("//:tool".into());

    let outcome = translate_graph(&root, &output, &graph, "data_deps");
    assert!(outcome.contents("tool/src/main.rs").is_some());
    assert!(outcome.contents("data_app/src/main.rs").is_some());
    let manifest: toml::Value = toml::from_str(
        outcome
            .contents("data_app/Cargo.toml")
            .expect("data_app manifest emitted"),
    )
    .expect("data_app manifest is TOML");
    assert!(
        manifest
            .get("dependencies")
            .and_then(|dependencies| dependencies.get("tool"))
            .is_none(),
        "a data dependency on an executable is not a Cargo dependency: {manifest}"
    );
    run_cargo_check(&output, "data_deps", true);
    run_cargo_binary(&output, "data-deps-tool", "tool", 3);
    run_cargo_binary(&output, "data-deps-app", "data_app", 5);
    std::fs::remove_dir_all(&root).unwrap();
    std::fs::remove_dir_all(&output).unwrap();
}

#[test]
fn cross_crate_implicit_exception_propagates_and_is_caught() {
    let root = temp_dir("exception-root");
    let output = temp_dir("exception-out");
    prepare_workspace(
        &root,
        &output,
        &[
            ("a_provider.syn", "exc_provider"),
            ("b_consumer.syn", "exc_consumer"),
        ],
    );
    let graph = build_graph(
        vec![
            (
                "//:exc_provider",
                TargetKind::StaticLibrary,
                &["a_provider.syn"],
                &[],
            ),
            (
                "//:exc_consumer",
                TargetKind::Executable,
                &["b_consumer.syn"],
                &["//:exc_provider"],
            ),
        ],
        &["//:exc_consumer"],
    );

    let outcome = translate_graph(&root, &output, &graph, "exceptions");
    let provider = outcome
        .contents("exc_provider/src/lib.rs")
        .expect("exc_provider/src/lib.rs emitted");
    assert!(provider.contains("pub enum __UastException"), "{provider}");
    assert!(provider.contains("pub fn provider_raise"), "{provider}");
    let consumer = outcome
        .contents("exc_consumer/src/main.rs")
        .expect("exc_consumer/src/main.rs emitted");
    assert!(
        consumer.contains("Foreign_exc_provider"),
        "the consumer nests the provider's exception type:\n{consumer}"
    );
    assert!(
        consumer.contains("exc_provider :: __UastException"),
        "the consumer names the provider's exception enum:\n{consumer}"
    );
    run_cargo_check(&output, "exceptions", true);
    run_cargo_binary(&output, "exception", "exc_consumer", 7);
    std::fs::remove_dir_all(&root).unwrap();
    std::fs::remove_dir_all(&output).unwrap();
}

#[test]
fn shared_type_owner_follows_dependency_order() {
    let root = temp_dir("shared-type-root");
    let output = temp_dir("shared-type-out");
    prepare_workspace(
        &root,
        &output,
        &[
            ("a_consumer.syn", "shared_type_consumer"),
            ("z_provider.syn", "shared_type_provider"),
        ],
    );
    let graph = build_graph(
        vec![
            (
                "//:provider",
                TargetKind::StaticLibrary,
                &["z_provider.syn"],
                &[],
            ),
            (
                "//:consumer",
                TargetKind::Executable,
                &["a_consumer.syn"],
                &["//:provider"],
            ),
        ],
        &["//:consumer"],
    );

    let outcome = translate_graph(&root, &output, &graph, "shared_type");
    let provider = outcome
        .contents("provider/src/lib.rs")
        .expect("provider/src/lib.rs emitted");
    assert!(
        provider.contains("pub struct SharedThing"),
        "the provider owns the shared type:\n{provider}"
    );
    assert!(provider.contains("pub fn make_shared"), "{provider}");
    let consumer = outcome
        .contents("consumer/src/main.rs")
        .expect("consumer/src/main.rs emitted");
    assert!(
        consumer.contains("provider :: SharedThing"),
        "the consumer reaches the type through its dependency:\n{consumer}"
    );
    assert!(
        !provider.contains("consumer :: SharedThing"),
        "the provider does not reach back into its consumer:\n{provider}"
    );
    run_cargo_check(&output, "shared_type", true);
    run_cargo_binary(&output, "shared-type", "consumer", 9);
    std::fs::remove_dir_all(&root).unwrap();
    std::fs::remove_dir_all(&output).unwrap();
}

#[test]
fn dependency_runtime_globals_start_in_priority_order() {
    let root = temp_dir("runtime-deps-root");
    let output = temp_dir("runtime-deps-out");
    prepare_workspace(
        &root,
        &output,
        &[
            ("c_base.syn", "runtime_base"),
            ("p_provider.syn", "runtime_provider"),
            ("a_consumer.syn", "runtime_consumer"),
        ],
    );
    let graph = build_graph(
        vec![
            ("//:base", TargetKind::StaticLibrary, &["c_base.syn"], &[]),
            (
                "//:provider",
                TargetKind::StaticLibrary,
                &["p_provider.syn"],
                &["//:base"],
            ),
            (
                "//:consumer",
                TargetKind::Executable,
                &["a_consumer.syn"],
                &["//:provider"],
            ),
        ],
        &["//:consumer"],
    );

    let outcome = translate_graph(&root, &output, &graph, "runtime_deps");
    let consumer = outcome
        .contents("consumer/src/main.rs")
        .expect("consumer/src/main.rs emitted");
    assert!(
        consumer.contains("provider :: P"),
        "the consumer startup forces the dependency's runtime global:\n{consumer}"
    );
    let base = outcome
        .contents("base/src/lib.rs")
        .expect("base/src/lib.rs emitted");
    assert!(base.contains("pub fn record"), "{base}");
    run_cargo_check(&output, "runtime_deps", true);
    run_cargo_binary(&output, "runtime-deps", "consumer", 12);
    std::fs::remove_dir_all(&root).unwrap();
    std::fs::remove_dir_all(&output).unwrap();
}

#[test]
fn shared_type_owner_moves_only_to_a_dependency() {
    let root = temp_dir("shared-owner-root");
    let output = temp_dir("shared-owner-out");
    prepare_workspace(
        &root,
        &output,
        &[
            ("a_app.syn", "shared_owner_app"),
            ("b_mid.syn", "shared_owner_mid"),
            ("z_other.syn", "shared_owner_other"),
            ("z_provider.syn", "shared_owner_provider"),
        ],
    );
    let graph = build_graph(
        vec![
            (
                "//:shared_owner_provider",
                TargetKind::StaticLibrary,
                &["z_provider.syn"],
                &[],
            ),
            (
                "//:shared_owner_mid",
                TargetKind::StaticLibrary,
                &["b_mid.syn"],
                &["//:shared_owner_provider"],
            ),
            (
                "//:shared_owner_app",
                TargetKind::Executable,
                &["a_app.syn"],
                &["//:shared_owner_mid"],
            ),
            (
                "//:shared_owner_other",
                TargetKind::StaticLibrary,
                &["z_other.syn"],
                &[],
            ),
        ],
        &["//:shared_owner_app", "//:shared_owner_other"],
    );

    let outcome = translate_graph(&root, &output, &graph, "shared_owner");
    let provider = outcome
        .contents("shared_owner_provider/src/lib.rs")
        .expect("provider lib.rs emitted");
    assert!(
        provider.contains("pub struct SharedThing"),
        "the upstream provider owns the shared type:\n{provider}"
    );
    let app = outcome
        .contents("shared_owner_app/src/main.rs")
        .expect("app main.rs emitted");
    assert!(
        app.contains("shared_owner_provider :: SharedThing"),
        "the app reaches the type through its dependency:\n{app}"
    );
    assert!(
        !app.contains("shared_owner_other :: SharedThing"),
        "an unrelated crate does not steal the type:\n{app}"
    );
    let other = outcome
        .contents("shared_owner_other/src/lib.rs")
        .expect("unrelated lib.rs emitted");
    assert!(
        other.contains("pub struct SharedThing"),
        "the unrelated crate gets a local copy of the shared record:\n{other}"
    );
    assert!(
        !other.contains("shared_owner_provider :: SharedThing")
            && !other.contains("shared_owner_app :: SharedThing"),
        "the unrelated crate does not reference a crate it does not depend on:\n{other}"
    );
    let other_manifest: toml::Value = toml::from_str(
        outcome
            .contents("shared_owner_other/Cargo.toml")
            .expect("other manifest emitted"),
    )
    .expect("other manifest is TOML");
    assert!(
        other_manifest
            .get("dependencies")
            .and_then(|dependencies| dependencies.get("shared_owner_provider"))
            .is_none(),
        "the unrelated crate has no Cargo dependency on the owner: {other_manifest}"
    );
    let manifest: toml::Value = toml::from_str(
        outcome
            .contents("shared_owner_app/Cargo.toml")
            .expect("app manifest emitted"),
    )
    .expect("app manifest is TOML");
    assert_eq!(
        manifest["dependencies"]["shared_owner_provider"]["path"].as_str(),
        Some("../shared_owner_provider"),
        "the owner is a crate the app depends on: {manifest}"
    );
    run_cargo_check(&output, "shared_owner", true);
    run_cargo_binary(&output, "shared-owner", "shared_owner_app", 10);
    std::fs::remove_dir_all(&root).unwrap();
    std::fs::remove_dir_all(&output).unwrap();
}

#[test]
fn library_data_dep_is_not_a_code_dependency() {
    let root = temp_dir("data-dep-lib-root");
    let output = temp_dir("data-dep-lib-out");
    prepare_workspace(
        &root,
        &output,
        &[("d_lib.syn", "data_dep_lib"), ("d_app.syn", "data_dep_app")],
    );
    let mut graph = build_graph(
        vec![
            (
                "//:data_dep_lib",
                TargetKind::StaticLibrary,
                &["d_lib.syn"],
                &[],
            ),
            (
                "//:data_dep_app",
                TargetKind::Executable,
                &["d_app.syn"],
                &[],
            ),
        ],
        &["//:data_dep_app"],
    );
    graph
        .targets
        .get_mut("//:data_dep_app")
        .unwrap()
        .data_deps
        .push("//:data_dep_lib".into());

    let outcome = translate_graph(&root, &output, &graph, "data_dep_lib");
    assert!(outcome.contents("data_dep_lib/src/lib.rs").is_some());
    let main = outcome
        .contents("data_dep_app/src/main.rs")
        .expect("app main.rs emitted");
    assert!(
        !main.contains("data_dep_lib :: P") && !main.contains("__uast_startup"),
        "a data-only library's runtime globals are not forced in the app startup:\n{main}"
    );
    let manifest: toml::Value = toml::from_str(
        outcome
            .contents("data_dep_app/Cargo.toml")
            .expect("app manifest emitted"),
    )
    .expect("app manifest is TOML");
    assert!(
        manifest
            .get("dependencies")
            .and_then(|dependencies| dependencies.get("data_dep_lib"))
            .is_none(),
        "a data-only library is not a Cargo dependency: {manifest}"
    );
    run_cargo_check(&output, "data_dep_lib", true);
    run_cargo_binary(&output, "data-dep-lib", "data_dep_app", 5);
    std::fs::remove_dir_all(&root).unwrap();
    std::fs::remove_dir_all(&output).unwrap();
}

#[test]
fn diamond_exception_dispatch_is_linear_in_crates() {
    let depth = 5usize;
    let root = temp_dir("diamond-dispatch-root");
    let output = temp_dir("diamond-dispatch-out");
    let mut files: Vec<(String, String)> = vec![(
        "d_consumer.syn".into(),
        "diamond|consumer|d_left_0_fn|d_right_0_fn".into(),
    )];
    let mut targets: Vec<(String, TargetKind, Vec<String>, Vec<String>)> = Vec::new();
    for stage in 0..depth {
        for side in ["left", "right"] {
            let name = format!("d_{side}_{stage}");
            let own = format!("{name}_fn");
            let child = format!("d_join_{stage}_fn");
            files.push((
                format!("{name}.syn"),
                format!("diamond|split|{child}|{own}"),
            ));
            targets.push((
                format!("//:{name}"),
                TargetKind::StaticLibrary,
                vec![format!("{name}.syn")],
                vec![format!("//:d_join_{stage}")],
            ));
        }
        let join = format!("d_join_{stage}");
        let join_fn = format!("{join}_fn");
        let (marker, deps) = if stage + 1 < depth {
            (
                format!(
                    "diamond|join|d_left_{}_fn|d_right_{}_fn|{join_fn}",
                    stage + 1,
                    stage + 1
                ),
                vec![
                    format!("//:d_left_{}", stage + 1),
                    format!("//:d_right_{}", stage + 1),
                ],
            )
        } else {
            (format!("diamond|raise|{join_fn}"), vec![])
        };
        files.push((format!("{join}.syn"), marker));
        targets.push((
            format!("//:{join}"),
            TargetKind::StaticLibrary,
            vec![format!("{join}.syn")],
            deps,
        ));
    }
    targets.push((
        "//:d_consumer".into(),
        TargetKind::Executable,
        vec!["d_consumer.syn".into()],
        vec!["//:d_left_0".into(), "//:d_right_0".into()],
    ));
    let file_refs: Vec<(&str, &str)> = files
        .iter()
        .map(|(path, marker)| (path.as_str(), marker.as_str()))
        .collect();
    prepare_workspace(&root, &output, &file_refs);
    let graph = build_graph_owned(targets, vec!["//:d_consumer".into()]);

    let outcome = translate_graph(&root, &output, &graph, "diamond");
    let consumer = outcome
        .contents("d_consumer/src/main.rs")
        .expect("consumer main.rs emitted");
    let crate_count = 1 + 3 * depth;
    assert_eq!(graph.targets.len(), crate_count);
    assert_eq!(
        consumer.matches("770077").count(),
        1,
        "the typed handler is emitted once, not cloned per exception path:\n{consumer}"
    );
    assert_eq!(
        consumer.matches("550055").count(),
        1,
        "the catch-all handler is emitted once, not cloned per exception path:\n{consumer}"
    );
    assert!(
        consumer.len() < 120_000,
        "the dispatch is linear in crates, not exponential in paths ({} bytes):\n{consumer}",
        consumer.len()
    );
    run_cargo_check(&output, "diamond", true);
    run_cargo_binary(&output, "diamond", "d_consumer", (770077 + 550055) % 256);
    std::fs::remove_dir_all(&root).unwrap();
    std::fs::remove_dir_all(&output).unwrap();
}

#[test]
fn shared_type_owner_ignores_an_unrelated_first_declaration() {
    let root = temp_dir("shared-first-root");
    let output = temp_dir("shared-first-out");
    prepare_workspace(
        &root,
        &output,
        &[
            ("a_other.syn", "shared_owner_other"),
            ("m_provider.syn", "shared_type_provider"),
            ("z_consumer.syn", "shared_type_consumer"),
        ],
    );
    let graph = build_graph(
        vec![
            (
                "//:provider",
                TargetKind::StaticLibrary,
                &["m_provider.syn"],
                &[],
            ),
            (
                "//:consumer",
                TargetKind::Executable,
                &["z_consumer.syn"],
                &["//:provider"],
            ),
            ("//:other", TargetKind::StaticLibrary, &["a_other.syn"], &[]),
        ],
        &["//:consumer", "//:other"],
    );

    let outcome = translate_graph(&root, &output, &graph, "shared_first");
    let provider = outcome
        .contents("provider/src/lib.rs")
        .expect("provider lib.rs emitted");
    assert!(
        provider.contains("pub struct SharedThing"),
        "the provider owns the shared record even after an unrelated declaration:\n{provider}"
    );
    let consumer = outcome
        .contents("consumer/src/main.rs")
        .expect("consumer main.rs emitted");
    assert!(
        consumer.contains("provider :: SharedThing"),
        "the consumer reaches the provider's record through its dependency:\n{consumer}"
    );
    assert!(
        !consumer.contains("struct SharedThing"),
        "the consumer does not emit a second local record definition:\n{consumer}"
    );
    let other = outcome
        .contents("other/src/lib.rs")
        .expect("unrelated lib.rs emitted");
    assert!(
        other.contains("pub struct SharedThing"),
        "the unrelated crate keeps its own local definition:\n{other}"
    );
    run_cargo_check(&output, "shared_first", true);
    run_cargo_binary(&output, "shared-first", "consumer", 9);
    std::fs::remove_dir_all(&root).unwrap();
    std::fs::remove_dir_all(&output).unwrap();
}
