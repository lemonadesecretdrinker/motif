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
| `motif-render` | Views as a backend-neutral display list (boxes, lines, ArchiMate notation, Archi colours), drawn as deterministic SVG; the app canvas draws the same list. A view shown as pictures draws pack pictures in place of figures, with the same typed shapes underneath |
| `motif-layout` | Automatic layout behind the `LayoutEngine` seam, using ELK's option names; ships a built-in layered layout until ELK is plugged in |
| `motif-pack` | One `pack.json` manifest for image packs and report templates; image packs change how types look, never what they mean. Picture rules by type, specialisation and property; built-in pack `everyday` (every ArchiMate element type); reads ArchiSense picture packs, including its APP-6 military symbols |
| `motif-explore` | Relationship exploration behind Lens: per-element growth by lens and by meaning (needs / needed by), "via" links through hidden layers, impact downstream and upstream, shortest routes, and ArchiMate 3.2 derivation rules (DR 1-8, PDR 1-11) checked against the metamodel |
| `motif-ingest` | Documents to typed model proposals: Markdown, Word, PDF and text read into sections and tables with their places; tables mapped column by column, lists under typed headings and verb-pattern sentences read by rule; prose optionally read by a language model through a types-only tool that must quote the document; candidates merged and matched against the model, checked against ArchiMate, kept with confidence and sources; applied as one edit with starter views and gap findings. Marked documents never reach a provider that may not receive them |
| `motif-cli` | The `motif` command: `validate`, `import`, `export`, `svg` (with `--pictures` and `--pack`), `pictures`, `packs`, `layout`, `explore`, `impact`, `path`, `draft` and `ingest`, on Motif folders or `.archimate` files |
| `motif-ai` | Language-model providers for agents: Claude by default, on-premises models (Ollama, vLLM, LM Studio, llama.cpp) via the OpenAI-compatible API, MCP server config, label-aware send check |
| `motif-app` | The macOS app (AppKit via objc2): open a Motif folder or `.archimate` file and browse its views. The canvas draws the same display list as SVG export, through AppKit drawing for now, ready to move to wgpu/Metal |
| `motif-core` | The baseline metamodel every language hangs off: 43 concepts (with a junction), 16 relation families, level, mode and grain axes, OWL export (`core.ttl`) |
| `motif-sysml` | A SysML v2 package (the subset architecture work needs), its core mapping and textual notation output |
| `motif-c4` | The C4 model (people, systems, containers and their kinds, components, groups, deployment environments, nodes and instances), the six C4 views as self-filling viewpoints, its core mapping, and Structurizr DSL in and out |
| `motif-infra` | Infrastructure language (regions, sites, platforms, domains, clusters, hosts, VMs, networks, storage, zones) with sizing as quantities; the VMware Cloud Foundation 9 pack and its five design blueprints; the technology catalogue; capacity checks; the RCAR and design decision registers; the infrastructure design scope pack |
| `motif-bpmn` | A BPMN 2.0 package (processes, activities, events, gateways, data, pools and lanes) and its core mapping |
| `motif-ad` | The architecture description layer after ISO/IEC/IEEE 42010 (viewpoints, views, model kinds, frameworks), a clause-by-clause completeness check, and the NAF v4 framework pack |
| `motif-translate` | Translation between languages through the core, with a report of every step and lossless round trips; translation into a stack of languages (`vcf` + `infra` + `core`) |
| `motif-test` | Model tests in five layers (legal, domain, consistency, completeness, fit): relationships and viewpoints against the language, rule packs as JSON (built in: good practice and infrastructure), nesting, duplicates, orphans and whole-part loops, the guided design's owed sections, the technology catalogue and cluster sizing. `motif test` prints text, JSON or JUnit and fails on errors (or gaps with `--fail-on gap`), for CI on merge requests |
| `motif-report` | Publish a model as one HTML report: every view drawn with words that say what it shows (viewpoint purpose, contents, layers it joins, its centre, nesting, what the model holds but the view does not draw), and every matrix the model gives: relationship matrices per type and layer pair (application support, CRUD, responsibility, traceability, deployment, decomposition, N² interaction...), derived matrices by the ArchiMate derivation rules, coverage and property matrices, each with findings. `motif publish model --out report.html`; in the app, File > Publish Model (Option-Cmd-P) |
| `motif-graffle` | OmniGraffle documents in and out (flat, package or zipped): every shape and line typed through the baseline core, drawing rules for drawings Motif never saw, typed stencils for each language |

Model reads for reports and agents go through `Model::query`, which applies policy for the asking
actor; `motif_format::provenance` reads the branch and commit a model folder was loaded at.

## Building

```sh
cargo test --workspace
cargo run -p motif-cli -- import crates/motif-archi/tests/data/Archisurance.archimate /tmp/archisurance
cargo run -p motif-cli -- svg /tmp/archisurance /tmp/archisurance-svg
cargo run -p motif-cli -- svg /tmp/archisurance /tmp/archisurance-pictures --pictures
# On a Mac:
cargo run -p motif-app --release -- crates/motif-archi/tests/data/Archisurance.archimate
```

The core crates build and test on Linux and macOS. The app crate is macOS only.

## Pictures

Any view can be shown as pictures instead of ArchiMate notation, and back. Pictures are appearance only: every shape still
shows its typed element, and the model does not change. A view keeps its representation and the packs it draws from
(`motif pictures <folder> on --view "Layered View" --packs everyday,app6`); a shape can override its view. The picture
for a shape is, in order: the shape's own choice, an image Archi fills the shape with (`imagePosition` 9), then the
narrowest matching pack rule (property, then specialisation, then type, later packs winning). With nothing matching, a
token naming the type is drawn. Packs come built in, from the shared packs folders, from a model folder's `packs/`, or from
`--pack`. Settings travel through Archi as `motif:` features, which Archi keeps.

Military pictures come from ArchiSense, which reads the same way: its picture packs load as they are. Point
`MOTIF_PACKS` at ArchiSense's `archisense/scenes/packs` (or link that folder into
`~/Library/Application Support/Motif/Packs`) and its `app6` pack draws APP-6 / MIL-STD-2525 symbols. An element gets its
symbol by type and specialisation (Equipment specialised as Tank, Business Actor as Infantry, Location as Forward
base), its hostile, neutral or unknown form through an `Affiliation` property, or exactly the symbol a `SIDC` property
names, whatever its type.

ArchiSense's scene packs (medical, logistics, space, defence and the rest) choose pictures the way ArchiSense's scenes
do: by words in the element's name, from the keywords in each pack's kits. An actor, role, application, node, device,
equipment, facility or location named "NHS ambulance trust" shows the ambulance; the head of the name decides ("A330
Voyager with satellite communications" is a tanker). A specialisation or property still wins over the name.

Packs grow as they are needed. Select an element and choose Edit ▸ New Picture… (or `motif art "a fuel tanker lorry"
--type Equipment --specialisation Tanker --save`): the language model chosen in Settings, local or frontier, draws an SVG
in the house style, the picture is cleaned (drawing only: no scripts, styles or outside links, by ArchiSense's rules) and,
once you keep it, it joins the `my-pictures` pack in Motif's packs folder, tied to the element's type and
specialisation. The pack is written in ArchiSense's format, so ArchiSense draws with it too. Elements also show their
picture outside views: on guided pages, in the model workspace and on the strategy boards.

## OmniGraffle

OmniGraffle draws; Motif says what each drawing means. Out, every view becomes a canvas drawn as Motif draws it
(ArchiMate or C4), and every shape and line carries its element's id, type, core meaning, properties and documentation
in OmniGraffle's own Object Data and Notes, so people can read and edit them there. Elements and relationships on no
view go on a last canvas, so nothing is lost. In, a shape gets its type from, in order: the type Motif wrote on it, a
`type` its author gave it in Object Data (`Node`, `c4:Container`, `application component`), words on it
(`[Container: Java]`, `«Node»`), then the drawing rules: Archi's layer colours, shapes (cylinders, clouds, circles,
rounded corners) and arrow heads, and words on lines (`reads`, `runs on`). Free text becomes a note on the view, never an
element. The drawing is put together in the baseline core, relationships are checked against its rules (a line the rules
do not allow is kept as an association and listed, with what it was drawn as, so a later trip restores it), a shape
inside another stands for a real relationship, and then the whole is translated into the language asked for. The report
lists every shape and line typed by reading the drawing, for review.

```sh
motif graffle export crates/motif-archi/tests/data/Archisurance.archimate Archisurance.graffle
motif graffle import Archisurance.graffle /tmp/archisurance-c4 --language c4
motif graffle stencils stencils/   # typed shapes for each language; open one in OmniGraffle to add it
motif graffle rules > my-rules.json   # then: motif graffle import drawing.graffle out --rules my-rules.json
```

Archisurance goes to OmniGraffle and back unchanged, and through the core and back to ArchiMate with every type kept.
Every command that reads a model also reads `.graffle` files, the app opens them (File > Open) and writes them
(File > Export > OmniGraffle).

## Third-party data

`crates/motif-archimate/data/` and `crates/motif-archi/tests/data/` contain files from Archi, used under the MIT licence in
`ARCHI-LICENSE.txt`; `ARCHI-COMMIT` records the Archi commit they were taken from.
