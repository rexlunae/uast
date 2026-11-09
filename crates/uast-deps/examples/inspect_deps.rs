use anyhow::{Context, Result, bail, ensure};
use serde_json::{Value, json};
use std::{collections::BTreeMap, env, fs};
use uast_deps::{DepsEnvironment, DepsValue, evaluate_deps, parse_deps};

fn variables(value: Option<&Value>) -> Result<BTreeMap<String, DepsValue>> {
    let Some(value) = value else {
        return Ok(BTreeMap::new());
    };
    value
        .as_object()
        .context("expected variable map")?
        .iter()
        .map(|(key, value)| {
            let value = match value {
                Value::Bool(value) => DepsValue::Bool(*value),
                Value::String(value) => DepsValue::String(value.clone()),
                _ => bail!("variable {key} must be a string or boolean"),
            };
            Ok((key.clone(), value))
        })
        .collect()
}

fn main() -> Result<()> {
    let args: Vec<_> = env::args().collect();
    let source = fs::read_to_string(
        args.get(1)
            .context("usage: inspect_deps DEPS environment.json")?,
    )?;
    let environment: Value = serde_json::from_str(&fs::read_to_string(
        args.get(2).context("missing environment JSON")?,
    )?)?;
    let environment = DepsEnvironment {
        inherited: variables(environment.get("inherited"))?,
        builtins: variables(environment.get("builtins"))?,
        overrides: variables(environment.get("overrides"))?,
    };
    let syntax = parse_deps(&source)?;
    syntax.check()?;
    ensure!(
        uast_treesitter::leaf_text(&syntax, &source) == source,
        "syntax must reconstruct source exactly"
    );
    let mut doc = evaluate_deps(&source, &environment)?;
    let expressions: Vec<String> = doc
        .statements
        .get("deps")
        .map(DepsValue::dict)
        .transpose()?
        .into_iter()
        .flat_map(|deps| deps.values())
        .filter_map(|value| match value {
            DepsValue::Dict(values) => values.get("condition"),
            _ => None,
        })
        .map(|value| value.string().map(str::to_owned))
        .collect::<Result<_, _>>()?;
    let mut conditions = BTreeMap::new();
    for expression in expressions {
        conditions.insert(expression.clone(), doc.condition(&expression)?);
    }
    let statements: BTreeMap<_, _> = doc
        .statements
        .iter()
        .map(|(key, value)| (key, value.json()))
        .collect();
    let variables: BTreeMap<_, _> = doc
        .variables
        .iter()
        .map(|(key, value)| (key, value.json()))
        .collect();
    println!(
        "{}",
        serde_json::to_string_pretty(
            &json!({"statements":statements,"variables":variables,"conditions":conditions})
        )?
    );
    Ok(())
}
