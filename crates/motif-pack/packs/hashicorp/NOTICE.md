# HashiCorp product logos

The pictures in `images/` are HashiCorp's product logos from the Flight icon set (npm `@hashicorp/flight-icons` 5.3.0, https://github.com/hashicorp/design-system), licensed MPL-2.0 (https://mozilla.org/MPL/2.0/; Copyright (c) 2021 HashiCorp, Inc). The source form of each file is the cleaned SVG here. The licence grants no rights in HashiCorp's trademarks, service marks or logos (MPL 2.0 section 2.3): Terraform, Vault, Consul, Nomad, Packer, Vagrant, Boundary, Waypoint and HCP are HashiCorp's trademarks.

The typing (what each icon means in ArchiMate, the core and Motif's other languages) is `crates/motif-infra/packs/icons/hashicorp.json`, written by `tools/icons/type_icons.py`. `pack.json` is generated from it: rebuild with

    motif icons install hashicorp <copy of the set> --into crates/motif-pack/packs
