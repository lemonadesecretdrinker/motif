# Red Hat icons

The pictures in `images/` are icons from Red Hat's standard icon set (Red Hat Design System, npm `@rhds/icons` 2.3.1, https://ux.redhat.com/elements/icon/), licensed CC BY 4.0 (https://creativecommons.org/licenses/by/4.0/). Credit: © Red Hat, Inc. Each SVG was cleaned and cropped; nothing else was changed. Red Hat's product and technology icons and logos are not included (Red Hat keeps those for its own brand use). Red Hat and OpenShift are trademarks of Red Hat, Inc.

The typing (what each icon means in ArchiMate, the core and Motif's other languages) is `crates/motif-infra/packs/icons/redhat.json`, written by `tools/icons/type_icons.py`. `pack.json` is generated from it: rebuild with

    motif icons install redhat <copy of the set> --into crates/motif-pack/packs
