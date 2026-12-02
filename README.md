# Motif

An agentic, metamodel-driven architecture modelling tool for macOS, written in Rust.

Every element is typed against a metamodel from the moment it is created. Metamodels are
plug-ins: ArchiMate 3.2 comes first (built from [Archi](https://github.com/archimatetool/archi)'s
own MIT-licensed data files), with C4, SysML v2, UML and NAF to follow.

## Workspace

| Crate | What it owns |
| --- | --- |
| `motif-meta` | The meta-metamodel: concept types, relationship rules, viewpoints, packages and the registry |
| `motif-archimate` | The ArchiMate 3.2 package, read from Archi's `archimate.ecore`, `relationships.xml` and `viewpoints.xml` |
| `motif-model` | The typed model core: command API, undo/redo, validation, security label slot and policy seam |
| `motif-format` | One file per object in a Git-friendly folder, through the `ObjectCodec` seam (plain JSON now, ZTDF later) |
| `motif-ai` | Language-model providers for agents: Claude by default, on-premises models (Ollama, vLLM, LM Studio, llama.cpp) via the OpenAI-compatible API, MCP server config, label-aware send check |

Planned for milestone 1:
`motif-layout` (`LayoutEngine` seam for ELK), `motif-archi` (lossless `.archimate` import/export),
`motif-cli`, and `motif-app` (AppKit via objc2 with a wgpu/Metal canvas).

## Building

```sh
cargo test --workspace
```

The core crates build and test on Linux and macOS. The app crate is macOS only.

## Third-party data

`crates/motif-archimate/data/` contains files from Archi, used under the MIT licence in
`ARCHI-LICENSE.txt`; `ARCHI-COMMIT` records the Archi commit they were taken from.
