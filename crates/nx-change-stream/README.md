# nx-change-stream

The NX change stream for Rust: a versioned binary format for changes to an NX value, and the
actions a host sends back. A session is one producer talking to one host. The producer sends
batches of little-endian u32 cells that define strings, types and templates and change the host's
value by node and field; the host answers with dispatch batches.

The crate holds:

- `wire`: the batch model, its encoder and its structural decoder;
- `schema`: types and element shapes built from linked IR modules;
- `mirror`: `HostMirror`, a host that validates every batch semantically, refuses a bad batch
  without changing, and reads its value back as an `NxValue` or in the goldens' tagged JSON;
- `producer`: `ReferenceProducer` and `diff_values`, a positional diff of two values;
- `dispatch`: `encode_dispatch`, the host side of dispatch batches;
- `templates`: the derivation of stream templates from IR templates, for phase 3.

```rust,no_run
use nx_change_stream::{HostMirror, ReferenceProducer, Schema};
use nx_value::NxValue;

fn main() -> Result<(), Box<dyn std::error::Error>> {
    let mut producer = ReferenceProducer::new(Schema::new());
    let mut host = HostMirror::new();
    host.apply(&producer.update(&NxValue::from_json_str(r#"{ "label": "a" }"#)?)?)?;
    host.apply(&producer.update(&NxValue::from_json_str(r#"{ "label": "b" }"#)?)?)?;
    assert_eq!(host.read_value(), NxValue::from_json_str(r#"{ "label": "b" }"#)?);
    Ok(())
}
```

The format is documented in [`docs/nx-change-stream.md`](../../docs/nx-change-stream.md), and its
golden streams are in [`specs/change-stream/`](../../specs/change-stream/).
