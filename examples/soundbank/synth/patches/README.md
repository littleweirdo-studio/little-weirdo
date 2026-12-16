# Little Weirdo example patches

Example patches are provided in two formats:

- **JSON** (`original/*.json`) — for development, inspection and the terminal app.
- **Postcard** (`src/*.lpw`) — compact binary patches for embedded targets.

Load a Postcard patch with `Patch::from_postcard`, which also accepts patches written
before newer fields were added:

```rust,ignore
use little_weirdo::synth::patch::Patch;

let bytes: &[u8] = include_bytes!("src/bass.lwp");
let patch = Patch::from_postcard(bytes)?;
```

The full patch field reference is in [docs/patch.adoc](../../../../docs/patch.adoc),
and the JSON schema is in [`original/schema/lw_patch.json`](original/schema/lw_patch.json).
