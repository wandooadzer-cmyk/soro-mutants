# Independently labeled source patterns

`corpus.json` contains 24 manually annotated discovery cases separate
from the executable weak/strong SDK fixtures. Labels are defined from
operator contracts and are not extracted from the detector's predictions.

Each case names its family, whether the unique `pattern` span is positive,
its complete inert Rust source, and a rationale. Scope entries identify the
single measured operator per family and list unmeasured forms.

Run the reporter from the repository root:

```bash
cargo test --locked --test semantic_discovery_quality -- --nocapture
```

Expected reference counts are two true positives and two true negatives per
family, with no false positives or false negatives. Actual values are computed
by the CLI-backed test, not stored as measured results here. Adding cases
requires reviewing the labels, updating the reference count assertions and
documentation, and retaining both positive and negative coverage per family.

See [measurement definitions and limitations](../../docs/semantic-discovery-quality.md#independently-labeled-discovery-corpus).
No vulnerability or exploitability claim follows from these annotations.
