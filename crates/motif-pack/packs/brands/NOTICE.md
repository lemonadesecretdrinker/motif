# Linux and technology logos

The pictures in `images/` are logos from two sets:

- HashiCorp's Flight icons (npm `@hashicorp/flight-icons` 5.3.0), licensed MPL-2.0 (https://mozilla.org/MPL/2.0/; Copyright (c) 2021 HashiCorp, Inc): the files from `flight/`.
- Simple Icons (npm `simple-icons` 16.41.0, https://simpleicons.org), CC0-1.0, drawn in each brand's colour: the files from `simple/`.

Neither licence grants rights in the brands. Every logo is a trademark of its owner (Linux is a registered trademark of Linus Torvalds; Red Hat, OpenShift and Ansible of Red Hat, Inc.; and so on), shown here to name the product in a diagram. See Simple Icons' DISCLAIMER.md.

The typing (what each icon means in ArchiMate, the core and Motif's other languages) is `crates/motif-infra/packs/icons/brands.json`, written by `tools/icons/type_icons.py`. `pack.json` is generated from it: rebuild with

    motif icons install brands <copy of the set> --into crates/motif-pack/packs
