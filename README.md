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
| `motif-core` | The baseline metamodel every language hangs off: 40 concepts (with a junction), 16 relation families, level and mode axes, OWL export (`core.ttl`) |
| `motif-sysml` | A SysML v2 package (the subset architecture work needs), its core mapping and textual notation output |
| `motif-c4` | The C4 model (people, systems, containers and their kinds, components, groups, deployment environments, nodes and instances), the six C4 views as self-filling viewpoints, its core mapping, and Structurizr DSL in and out |
| `motif-infra` | Infrastructure language (regions, sites, platforms, domains, clusters, hosts, VMs, networks, storage, zones) with sizing as quantities; the VMware Cloud Foundation 9 pack and its five design blueprints; the technology catalogue; capacity checks; the RCAR and design decision registers; the infrastructure design scope pack |
| `motif-bpmn` | A BPMN 2.0 package (processes, activities, events, gateways, data, pools and lanes) and its core mapping |
| `motif-ad` | The architecture description layer after ISO/IEC/IEEE 42010 (viewpoints, views, model kinds, frameworks), a clause-by-clause completeness check, and the NAF v4 framework pack |
| `motif-translate` | Translation between languages through the core, with a report of every step and lossless round trips; translation into a stack of languages (`vcf` + `infra` + `core`) |

Planned for milestone 1: `motif-format` (one file per object, `ObjectCodec` seam for ZTDF),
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
