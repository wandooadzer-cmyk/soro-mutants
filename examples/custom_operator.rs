use std::{env, fs, path::PathBuf, process::ExitCode};

use cargo_soro_mutants::extension::v1::{
    MutationCandidate, OperatorContext, OperatorRegistry, SemanticOperator,
};
use syn::visit::Visit;

struct FlipTrue;

#[derive(Default)]
struct TrueLiterals {
    spans: Vec<proc_macro2::Span>,
}

impl<'ast> Visit<'ast> for TrueLiterals {
    fn visit_lit_bool(&mut self, literal: &'ast syn::LitBool) {
        if literal.value {
            self.spans.push(literal.span);
        }
    }
}

// proc-macro2 columns count Unicode scalar values; candidates use UTF-8 bytes.
fn byte_offset(source: &str, position: proc_macro2::LineColumn) -> Option<usize> {
    let mut offset = 0;
    for (index, line) in source.split_inclusive('\n').enumerate() {
        if index + 1 == position.line {
            return line
                .char_indices()
                .map(|(byte, _)| byte)
                .chain(std::iter::once(line.len()))
                .nth(position.column)
                .map(|byte| offset + byte);
        }
        offset += line.len();
    }
    None
}

impl SemanticOperator for FlipTrue {
    fn id(&self) -> &'static str {
        "CUSTOM-001"
    }

    fn discover(
        &self,
        context: &OperatorContext<'_>,
        syntax: &syn::File,
    ) -> Result<Vec<MutationCandidate>, String> {
        let mut visitor = TrueLiterals::default();
        visitor.visit_file(syntax);
        visitor
            .spans
            .into_iter()
            .map(|span| {
                let start_byte = byte_offset(context.source(), span.start())
                    .ok_or("cannot locate boolean literal start")?;
                let end_byte = byte_offset(context.source(), span.end())
                    .ok_or("cannot locate boolean literal end")?;
                Ok(MutationCandidate {
                    start_byte,
                    end_byte,
                    replacement: "false".into(),
                    description: "replace a true boolean literal with false".into(),
                })
            })
            .collect()
    }
}

fn registry() -> Result<OperatorRegistry, String> {
    let mut registry = OperatorRegistry::default();
    registry.register(FlipTrue)?;
    Ok(registry)
}

fn run() -> Result<(), String> {
    let args: Vec<_> = env::args_os().skip(1).collect();
    let (file, json) = match args.as_slice() {
        [flag] if flag == "--help" || flag == "-h" => {
            println!("usage: custom_operator <source.rs> [--json]");
            return Ok(());
        }
        [file] => (PathBuf::from(file), false),
        [file, flag] if flag == "--json" => (PathBuf::from(file), true),
        _ => return Err("usage: custom_operator <source.rs> [--json]".into()),
    };
    let source = fs::read_to_string(&file)
        .map_err(|error| format!("cannot read {}: {error}", file.display()))?;
    let report = registry()?.discover(&source, file)?;
    if json {
        println!(
            "{}",
            serde_json::to_string_pretty(&report).map_err(|error| error.to_string())?
        );
    } else {
        for mutant in &report.mutants {
            println!(
                "{} {}:{}-{} {:?} -> {:?}",
                mutant.operator,
                report.file.display(),
                mutant.candidate.start_byte,
                mutant.candidate.end_byte,
                mutant.original,
                mutant.candidate.replacement
            );
        }
        println!("{} custom mutation(s)", report.mutants.len());
    }
    Ok(())
}

fn main() -> ExitCode {
    match run() {
        Ok(()) => ExitCode::SUCCESS,
        Err(error) => {
            eprintln!("error: {error}");
            ExitCode::FAILURE
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn registered_operator_reaches_json_reporting() {
        let source = include_str!("fixtures/boolean.rs");
        let report = registry().unwrap().discover(source, "boolean.rs").unwrap();
        let json = serde_json::to_value(report).unwrap();
        assert_eq!(json["operators"], serde_json::json!(["CUSTOM-001"]));
        assert_eq!(json["mutants"].as_array().unwrap().len(), 1);
        assert_eq!(json["mutants"][0]["operator"], "CUSTOM-001");
        assert_eq!(json["mutants"][0]["original"], "true");
        assert_eq!(json["mutants"][0]["replacement"], "false");
    }

    #[test]
    fn ignores_comments_strings_and_identifiers_and_keeps_unicode_offsets() {
        let source = "fn truth() -> bool { let _true_name = \"true 🦀\"; /* true */ true }";
        let report = registry().unwrap().discover(source, "unicode.rs").unwrap();
        assert_eq!(report.mutants.len(), 1);
        let edit = &report.mutants[0].candidate;
        assert_eq!(&source[edit.start_byte..edit.end_byte], "true");
        assert_eq!(edit.start_byte, source.rfind("true").unwrap());
        let mutated = format!(
            "{}{}{}",
            &source[..edit.start_byte],
            edit.replacement,
            &source[edit.end_byte..]
        );
        syn::parse_file(&mutated).unwrap();
    }

    #[test]
    fn false_only_source_has_no_custom_mutations() {
        let report = registry()
            .unwrap()
            .discover("fn disabled() -> bool { false }", "false.rs")
            .unwrap();
        assert!(report.mutants.is_empty());
    }
}
