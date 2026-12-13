# Microsoft Azure icons

The pictures in `images/` are Microsoft's Azure architecture icons (https://learn.microsoft.com/en-us/azure/architecture/icons/), as published in draw.io's `azure2` library (https://github.com/jgraph/drawio). Microsoft's terms: "Microsoft permits the use of these icons in architectural diagrams, training materials, or documentation. You can copy, distribute, and display the icons only for the permitted use unless granted explicit permission by Microsoft. Microsoft reserves all other rights." Azure and the product names are Microsoft trademarks. They are included at the project owner's choice (2026-12-13), for drawing architecture diagrams; check the terms before distributing Motif outside the team.

The typing (what each icon means in ArchiMate, the core and Motif's other languages) is `crates/motif-infra/packs/icons/azure.json`, written by `tools/icons/type_icons.py`. `pack.json` is generated from it: rebuild with

    motif icons install azure <copy of the set> --into crates/motif-pack/packs
