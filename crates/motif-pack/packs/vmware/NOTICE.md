# VMware icons

The pictures in `images/` are VMware's diagram icons (the VMware Validated
Design stencils, release 2020-11-20), taken from the `svg` folder of
https://github.com/h0bbel/vmware-stencils, a copy of the stencils VMware
published. That repository has no licence file. VMware, vSphere, vCenter,
NSX, vSAN, Horizon, Workspace ONE, vRealize and the other product names and
logos are trademarks of Broadcom Inc. or its subsidiaries. They are included
at the project owner's choice (2026-12-10); check the terms before
distributing Motif outside the team.

Each SVG was cleaned by `motif_pack::svg::sanitise` and cropped to its
drawing. The typing (what each icon means in ArchiMate, the core and the
infrastructure and VCF languages) is `crates/motif-infra/packs/vmware-icons.json`.
The same file types VMware's colour and box stencil (`vmw_color`): the
dashed box is a grouping, each of the six line styles is a relationship, the
text labels are notes and the 13 colours are appearance only. OmniGraffle
import reads drawings in VMware's colours in that style
(`crates/motif-graffle/packs/rules.json`, `palettes.vmware`).

`pack.json` is generated from it: rebuild with

    motif vmware-icons <copy of the stencil repository> --into crates/motif-pack/packs
