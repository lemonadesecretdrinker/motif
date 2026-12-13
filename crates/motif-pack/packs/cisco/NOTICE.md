# Cisco network topology icons

The pictures in `images/` are Cisco's network topology icons (the classic set in Cisco blue, PMS 3015), from https://www.cisco.com/c/en/us/about/brand-center/network-topology-icons.html, as SVG conversions of Cisco's EPS files made by https://github.com/rjrivero/CiscoIcons. Cisco says: "You may use them freely, but you may not alter them." It gives no terms on redistribution. Each SVG was only cleaned (scripts and the document type removed) and cropped to its drawing; the drawing is unchanged. Cisco and the Cisco logo are trademarks of Cisco Systems, Inc. They are included at the project owner's choice (2026-12-13); check the terms before distributing Motif outside the team.

The typing (what each icon means in ArchiMate, the core and Motif's other languages) is `crates/motif-infra/packs/icons/cisco.json`, written by `tools/icons/type_icons.py`. `pack.json` is generated from it: rebuild with

    motif icons install cisco <copy of the set> --into crates/motif-pack/packs
