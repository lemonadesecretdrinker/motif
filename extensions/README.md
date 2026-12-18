# Scene kits and picture packs

Motif draws a view as an operational scene (an OV-1) when a **scene kit** fits
it. Kits are extensions: anyone can write one, and Motif and ArchiSense read the
same files. This guide describes the format. `extensions/insurance` is a full
example.

## A pack

A pack is a folder that holds `pack.json`, an `assets/` folder of SVG pictures
and a `kits/` folder of kits.

```json
{
  "id": "insurance",
  "title": "Insurance: policies and claims",
  "version": "1.0",
  "description": "What the pictures show and where they come from. Pictures only, no code.",
  "requires": [],
  "kits": ["kits/ov1-insurance-claims.json"],
  "assets": {
    "ins_office": {
      "file": "assets/ins-office.svg",
      "width": 180,
      "anchor": [0.5, 0.98],
      "description": "Insurer's head office (insurer)",
      "group": "building"
    }
  }
}
```

- `id` must be letters, digits, `-` or `_`. When two packs have a picture with the
  same name, the pack loaded later wins.
- `assets` names each picture that a kit uses. `width` is the picture's natural
  width on the 1600-wide scene. `anchor` is the point of the picture that sits
  on the item's `x`, `y`. It is a name (`bottom`, the default, `centre`,
  `top-left`, `top`, `left`, `right`, `bottom-left`, `bottom-right`) or `[x, y]`
  as fractions of the picture.
- An SVG in `assets/` that has no entry is named by its file name, for example
  `assets/my-van.svg` becomes `my_van`.
- A pack can hold kits only and draw with the pictures of other packs.
- Pictures are cleaned before they are drawn. Scripts, styles, links, embedded
  images, `foreignObject` and event handlers are removed.
- Optional `archimate` hints on an asset (`[{"type": "Node"}]`) make that picture
  stand for a type in the plain Pictures look.

**Motif never runs code from a pack.** ArchiSense packs can include a
`primitives.py` with drawing code. Motif loads their kits, but `motif kits`
reports any item that needs that code, and Motif does not draw those kits.

## A kit

A kit is one JSON file. These keys are required: `kit`, `title`, `canvas`,
`zones`, `stations`, `paths` and `items`.

| Key | What it holds |
|---|---|
| `kit` | The kit's id, the same as its file name without `.json`. |
| `title`, `description` | Shown to people who choose a kit. |
| `style` | `"ov1"` for an operational concept. An OV-1 kit is only used for a view with 3 or more activities (business processes, functions, interactions, events, services or value streams). |
| `detect` | Lower-case words and phrases from models in this domain. A kit fits a view when 4 or more different words occur in the names and documentation of the view's elements, and the weighted score is 8 or more. A word that many kits use counts for less. |
| `canvas` | `width` (1600), `height` (640), `horizon` (the ground, 450), `top` (the clear band at the top, 40). |
| `zones` | Areas of the scene, left to right: `id`, `label`, `row` (`surface`, `below` or `core`), `x1`, `x2` and `keywords`. Exactly one `core` zone (no x range) holds shared data, applications and hosting. |
| `stations` | Numbered steps of the journey: `id`, `zone`, `label`, `at` `[x, y]` on the path, `path` and `keywords`. Activities are put on stations in the order the model's triggering relationships give, matched by these keywords. |
| `paths` | `id`, `label`, `colour` and `points`, through the stations. |
| `items` | What is drawn, in order. See below. |
| `backdrops`, `backdrop` | Background pictures: `picture`, `setting`, `time` (`day`, `dusk` or `night`), `title`, `keywords` and an optional `halo` colour for text on dark backgrounds. The setting whose keywords occur most in the view is used, then the time of day the view mentions. `backdrop` names the default. |
| `mission_at` | `[x, y, width]` of the purpose box. |
| `focus`, `story` | Optional notes for people and for AI drafting. |

### Items

Each item draws one picture: `{"p": "ins_office", "x": 880, "y": 451, "s": 1.0}`.

- `p` is a picture in a loaded pack, or one of Motif's own drawings: `person`,
  `tree`, `cloud`, `label`, `beam` and `needline`.
- `s` scales the picture, and `flip: true` mirrors it.
- `repeat: {"n": 3, "dx": 40, "dy": 0}` draws the picture more than once.
- `inset: true` with `r` draws the picture as a round inside view. Put these in
  the sky.
- An item with an `id`, `zone`, `keywords` and `label_at` is a **bindable
  object**. Model elements whose names match the keywords are drawn there,
  with a callout that shows their names. The words before "with", "for" and
  similar in an element's name count most. Actors, roles, collaborations,
  application components, nodes, devices, system software, networks,
  equipment and facilities can bind to an object.
- A bindable object is drawn when an element binds to it, or when the
  view's text uses one of the words in its `when` list. An item without an
  id is drawn only when its `when` words are used, unless it has
  `"scenery": true` (always drawn, for trees, people and other decoration).
  Ground, sea, roads, walls and similar drawings are always drawn. A picture drawn because
  of `when` has no callout, because no element of the model stands there.
- A `needline` item (`x1`, `y1`, `x2`, `y2`, `style: "dash"`, `colour`,
  `bend`, `arrow`, `with: [two ids]`) is drawn when both objects in `with`
  are drawn. Flow relationships in the model are drawn as labelled needlines
  too.

Things on the ground stand at `y` = horizon + 1 (451). Things in the
foreground stand at about `y` = 590.

## What gets drawn

Each element in the scene is a real element of the model. A scene draws the
view's own elements. It also draws the actors, systems and equipment that the
model relates directly to them, so a view of activities still shows who and
what does the work. Elements that the scene cannot place are listed under
"Also in the view, not drawn". A view can set the property `motif:scene` to
`off` (plain pictures) or to `pack/kit` (that kit).

## Tools

```sh
motif kits [MODEL] [--pack DIR]...       # every kit, checked; exits with an error if any has problems
motif scene MODEL OUT --view NAME [--pack DIR] [--kit pack/kit]
motif pack-install DIR [--replace]       # check a pack, then copy it into Motif's packs folder
motif kit-draft "a car insurance claim" --model MODEL --view NAME [--save]
```

`kit-draft` asks your default language model (Settings > AI) for a kit that
uses the pictures you already have. It checks each draft and sends the
problems back to the model, up to three times. It writes `kit.json`, and a
preview `kit.svg` when you give a view. With `--save`, it adds the kit to your
own pack (`my-pictures`). If the kit needs a new picture, draw it first with
`motif art`.

Motif's packs folder is `~/Library/Application Support/Motif/Packs` on a Mac.
On other systems it is `$XDG_DATA_HOME/motif/packs` or
`~/.local/share/motif/packs`. You can also put folders of packs in
`MOTIF_PACKS`, separated as in `PATH`. A model folder's own `packs/` folder is
read too.

Motif comes with ArchiSense's own scene packs (NAF, medical, logistics,
space, APP-6 and others; see `crates/motif-pack/scenes`). Your kits can place
their pictures by name. A pack you install with the same id as a bundled one
replaces it.

ArchiSense reads the same packs. Copy a pack folder into
`archisense/scenes/packs`. ArchiSense's `KitEditor.html` can edit kits
visually.
