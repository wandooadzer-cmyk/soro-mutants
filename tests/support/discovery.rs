use std::{
    fs,
    path::PathBuf,
    process::Command,
    sync::atomic::{AtomicU64, Ordering},
    time::{SystemTime, UNIX_EPOCH},
};

static NEXT_PROJECT: AtomicU64 = AtomicU64::new(0);

struct Project(PathBuf);

impl Project {
    fn new(source: &str) -> Self {
        let nonce = SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .unwrap()
            .as_nanos();
        let sequence = NEXT_PROJECT.fetch_add(1, Ordering::Relaxed);
        let project = Self(std::env::temp_dir().join(format!(
            "soro-discovery-source-{}-{nonce}-{sequence}",
            std::process::id()
        )));
        fs::create_dir_all(project.0.join("src")).unwrap();
        fs::write(
            project.0.join("Cargo.toml"),
            concat!(
                "[package]\n",
                "name = \"discovery_source_fixture\"\n",
                "version = \"0.1.0\"\n",
                "edition = \"2021\"\n\n",
                "[workspace]\n",
            ),
        )
        .unwrap();
        fs::write(project.0.join("src/lib.rs"), source).unwrap();
        project
    }
}

impl Drop for Project {
    fn drop(&mut self) {
        let _ = fs::remove_dir_all(&self.0);
    }
}

/// Runs the shipped discovery CLI on inert source without compiling the source fixture.
pub fn discover_source(source: &str, operator: &str) -> Vec<serde_json::Value> {
    let project = Project::new(source);
    let output = Command::new(env!("CARGO_BIN_EXE_cargo-soro-mutants"))
        .arg("list")
        .arg(&project.0)
        .args(["--operator", operator, "--json"])
        .output()
        .unwrap();
    assert!(
        output.status.success(),
        "{operator} discovery failed: {}",
        String::from_utf8_lossy(&output.stderr)
    );
    let report: serde_json::Value = serde_json::from_slice(&output.stdout).unwrap();
    report["mutants"].as_array().unwrap().clone()
}

/// Checks the report's 1-based UTF-8 byte coordinates against its original source.
pub fn byte_range(source: &str, mutant: &serde_json::Value) -> (usize, usize) {
    let span = &mutant["span"];
    let offset = |line: &str, column: &str| {
        let line = span[line].as_u64().unwrap() as usize;
        let column = span[column].as_u64().unwrap() as usize;
        assert!(line > 0 && column > 0, "report coordinates must be 1-based");
        source
            .split_inclusive('\n')
            .take(line - 1)
            .map(str::len)
            .sum::<usize>()
            + column
            - 1
    };
    let start = offset("line", "column");
    let end = offset("end_line", "end_column");
    assert_eq!(
        source.get(start..end),
        mutant["original"].as_str(),
        "report range must identify the original source"
    );
    (start, end)
}
