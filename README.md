# Motif

An agentic, metamodel-driven architecture modelling tool for macOS, written in Rust.

Every element is typed against a metamodel from the moment it is created. Metamodels are
plug-ins: ArchiMate 3.2 comes first (built from [Archi](https://github.com/archimatetool/archi)'s
own MIT-licensed data files), with C4, SysML v2, UML and NAF to follow.

## Workspace

| Crate | What it owns |
| --- | --- |
| `motif-meta` | The meta-metamodel: concept types, relationship rules, viewpoints, packages and the registry |
| `motif-archimate` | The ArchiMate 3.2 package, read from Archi's `archimate.ecore`, `relationships.xml` and `viewpoints.xml`, plus the ArchiMate, sketch and canvas notation types for views |
| `motif-model` | The typed model core: concepts, views, model details and images; command API, undo/redo, validation, security label slot and policy seam |
| `motif-format` | One file per object in a Git-friendly folder (elements, relationships, views, images), through the `ObjectCodec` seam (plain JSON now, ZTDF later) |
| `motif-archi` | Import and export of Archi `.archimate` files, plain or zipped; Archi's own test models import and export back unchanged |
| `motif-render` | Views as a backend-neutral display list (boxes, lines, ArchiMate notation, Archi colours), drawn as deterministic SVG; the app canvas will draw the same list |
| `motif-layout` | Automatic layout behind the `LayoutEngine` seam, using ELK's option names; ships a built-in layered layout until ELK is plugged in |
| `motif-pack` | One `pack.json` manifest for image packs and report templates; image packs change how types look, never what they mean |
| `motif-explore` | Relationship exploration behind Lens: per-element growth by lens and by meaning (needs / needed by), "via" links through hidden layers, impact downstream and upstream, shortest routes, and ArchiMate 3.2 derivation rules (DR 1-8, PDR 1-11) checked against the metamodel |
| `motif-ingest` | Documents to typed model proposals: Markdown, Word, PDF and text read into sections and tables with their places; tables mapped column by column, lists under typed headings and verb-pattern sentences read by rule; prose optionally read by a language model through a types-only tool that must quote the document; candidates merged and matched against the model, checked against ArchiMate, kept with confidence and sources; applied as one edit with starter views and gap findings. Marked documents never reach a provider that may not receive them |
| `motif-cli` | The `motif` command: `validate`, `import`, `export`, `svg` (with `--pack`), `layout`, `explore`, `impact`, `path`, `draft` and `ingest`, on Motif folders or `.archimate` files |
| `motif-ai` | Language-model providers for agents: Claude by default, on-premises models (Ollama, vLLM, LM Studio, llama.cpp) via the OpenAI-compatible API, MCP server config, label-aware send check |
| `motif-app` | The macOS app (AppKit via objc2): open a Motif folder or `.archimate` file and browse its views. The canvas draws the same display list as SVG export, through AppKit drawing for now, ready to move to wgpu/Metal |

Model reads for reports and agents go through `Model::query`, which applies policy for the asking
actor; `motif_format::provenance` reads the branch and commit a model folder was loaded at.

## Building

```sh
cargo test --workspace
cargo run -p motif-cli -- import crates/motif-archi/tests/data/Archisurance.archimate /tmp/archisurance
cargo run -p motif-cli -- svg /tmp/archisurance /tmp/archisurance-svg
# On a Mac:
cargo run -p motif-app --release -- crates/motif-archi/tests/data/Archisurance.archimate
```

The core crates build and test on Linux and macOS. The app crate is macOS only.

## Third-party data

`crates/motif-archimate/data/` and `crates/motif-archi/tests/data/` contain files from Archi, used under the MIT licence in
`ARCHI-LICENSE.txt`; `ARCHI-COMMIT` records the Archi commit they were taken from.
