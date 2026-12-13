# AWS architecture icons

The pictures in `images/` are Amazon Web Services' architecture icons (Asset Package 01/30/2026, https://aws.amazon.com/architecture/icons/), as SVGs in the npm package `aws-icons` 3.3.0 (https://github.com/MKAbuMattar/aws-icons). AWS offers the icons for architecture diagrams; AWS and the service names and logos are trademarks of Amazon.com, Inc. or its affiliates (https://aws.amazon.com/trademark-guidelines/). They are included at the project owner's choice (2026-12-13); check the terms before distributing Motif outside the team.

The typing (what each icon means in ArchiMate, the core and Motif's other languages) is `crates/motif-infra/packs/icons/aws.json`, written by `tools/icons/type_icons.py`. `pack.json` is generated from it: rebuild with

    motif icons install aws <copy of the set> --into crates/motif-pack/packs
