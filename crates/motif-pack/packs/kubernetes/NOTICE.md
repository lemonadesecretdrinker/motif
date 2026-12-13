# Kubernetes icons

The pictures in `images/` are the Kubernetes project's icons (https://github.com/kubernetes/community/tree/master/icons), licensed Apache-2.0 or CC BY 4.0 at the user's choice; this pack uses them under CC BY 4.0 (https://creativecommons.org/licenses/by/4.0/). Credit: the Kubernetes Authors. Each SVG was cleaned and cropped; nothing else was changed. Kubernetes is a registered trademark of the Linux Foundation.

The typing (what each icon means in ArchiMate, the core and Motif's other languages) is `crates/motif-infra/packs/icons/kubernetes.json`, written by `tools/icons/type_icons.py`. `pack.json` is generated from it: rebuild with

    motif icons install kubernetes <copy of the set> --into crates/motif-pack/packs
