# Bundled scene packs

These are ArchiSense's scene packs (`archisense/scenes/packs`, ArchiSense
commit 5f75e2e), copied as they are so every Motif build can draw a view as
an OV-1 style scene with no setup. The APP-6 symbols come from ArchiSense's
port of Spatial Illusions' milsymbol (MIT licence).

`c2-isr` is left out: its kit needs ArchiSense's Python drawing code.

These packs are for scenes. Their picture rules do not apply to a view's
plain pictures unless the view names the pack, so they do not change how
other models look. A copy of the same pack in a shared packs folder (a newer
ArchiSense, say) replaces the bundled one.

To update: copy the pack folders again from ArchiSense and run
`cargo test -p motif-pack -p motif-render`.
