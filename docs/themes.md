# Themes: the format of an imported theme (format 1)

A theme is a file that adds palettes to the app. The user imports it in
Settings › Display › Import a theme, or with the import button of the palette picker. The
app keeps the theme until the user removes it.

A theme has no code. It gives colours, it selects a look and a drawing that the app already
has, and it can put its own images (still or animated) in some places of the app: behind
the home scene, in the place of the rocket, and round the cards. Thus a theme cannot run
code, read files or change the behavior of the app.

The code of the format is in `app/lib/theme/theme_package.dart`. The example theme is
[`themes/example/theme.json`](themes/example/theme.json). Keep this document, the code and
the example the same: `app/test/theme_package_test.dart` checks that.

## The file

The app imports one of these two files:

- A `.zip` file with `theme.json` at its root. If the `.zip` has one folder with
  `theme.json` in it (`dusk/theme.json`), the app also reads it. This is what a "compress
  folder" command makes.
- The `theme.json` file alone. It cannot have images.

The app reads `theme.json` and the images that `theme.json` names. The path of an image is
relative to the folder of `theme.json` (`images/sky.jpg`). The app ignores the other files
in the `.zip` (a `README`, a `LICENSE`, the `__MACOSX/` folder). The app reads the `.zip` in
memory. When all of it is correct, the app keeps `theme.json` and the named images in a
folder of its own, `themes/<id>/`. It keeps no other file.

```
dusk.zip
├── theme.json
└── images/
    ├── sky.jpg
    ├── ufo.webp
    ├── spark.png
    ├── burst.gif
    └── frame.png
```

| Limit | Value |
|---|---|
| The size of the file (`.zip` or `theme.json`) | 8 MiB or less |
| The size of `theme.json` | 64 KiB or less, UTF-8 (a byte order mark is permitted) |
| The compression of a file in the `.zip` | stored or deflate; no encryption, no Zip64 |
| Palettes in one theme | 1 to 16 |
| Image files in one theme | 32 or fewer, each 2 MiB or less |
| Imported themes in the app | 32 or fewer |

## theme.json

`theme.json` is one JSON object. The app ignores a field that this document does not
specify. Thus a newer theme can add fields, and an older app still reads it.

### The theme

| Field | Type | Required | What it is |
|---|---|---|---|
| `format` | integer | yes | The version of this format: `1`. The app refuses a theme with a larger number. |
| `id` | id | yes | The id of the theme. A theme with the id of an imported theme replaces it. |
| `name` | text, 40 | yes | The name of the theme: the name of its folder in the picker. |
| `names` | translations, 40 | no | The name in other languages. |
| `author` | text, 80 | no | Who made the theme. |
| `version` | text, 20 | no | The version of the theme, for the user (`"1.2.0"`). The app does not compare it. |
| `description` | text, 280 | no | One line about the theme. |
| `palettes` | list of palettes | yes | 1 to 16 palettes. |

The types:

- **id**: 1 to 64 characters of `a-z`, `0-9`, `.`, `_` and `-`. The first character is `a-z`
  or `0-9`. Use a reverse domain name to make it unique: `org.example.dusk`.
- **text, N**: a string of one line, not empty, of N characters or fewer. The app removes the
  spaces at the two ends.
- **translations, N**: an object from a language code (`"es"`, 2 or 3 of `a-z`) to a text of N
  characters or fewer. The app shows the text of its language. If there is no text for its
  language, the app shows the field without the "s" (`name`, `hint`).
- **colour**: a string `"#RRGGBB"` (hexadecimal, upper or lower case). A colour has no alpha.

### A palette

A palette is for a dark page or for a light page. The user selects one dark palette and one
light palette. A theme can have palettes of the two kinds, or palettes of one kind only.

| Field | Type | Required | What it is |
|---|---|---|---|
| `id` | id | yes | The id of the palette, unique in the theme. |
| `brightness` | `"dark"` or `"light"` | yes | The kind of page. |
| `name` | text, 40 | yes | The name of the palette on its tile in the picker. |
| `names` | translations, 40 | no | The name in other languages. |
| `hint` | text, 80 | no | What the palette looks like (`"Plum, amber accent"`). |
| `hints` | translations, 80 | no | The hint in other languages. |
| `colors` | object | yes | The colours (see the next section). |
| `sceneGlow` | number, 0 to 1 | no | How much the accent tints the home scene. The default is `1`. |
| `look` | look id | no | The look of the palette. The default is `"rounded"`. |
| `art` | art id | no | The drawing over the home scene. The default is `"none"`. |
| `images` | object | no | The images of the palette (see "Images"). Only in a `.zip`. |

The app gives the palette the id `theme:<theme id>/<palette id>`. The app keeps this id for
the selection of the user. If the user removes the theme, the app shows the default palette.
If the user imports the theme again, the app shows the palette again.

### The colours

| Key | Required | Where the app uses it |
|---|---|---|
| `background` | yes | The page. |
| `surface` | yes | Cards, sheets, dialogs and fields. |
| `surfaceHigh` | yes | A raised part on a surface. |
| `ink` | yes | The text. |
| `muted` | yes | The secondary text and the icons that are not selected. |
| `outline` | yes | The borders of fields and the dividers on a dark page. |
| `cardBorder` | yes | The hairline round a card, and the dividers on a light page. |
| `chip` | yes | Small tinted containers: icon wells and badges. |
| `accent` | yes | The fill of buttons, selected states and marks. Decoration only, not text. |
| `onAccent` | yes | The text and the icons on the accent. |
| `accentText` | yes | The accent as text or as an icon: links and the selected tab. |
| `heading` | no | The serif titles. The default is `ink`. |
| `trim` | no | The second colour of a look: the edges and ornaments. Decoration only. The default is `accent`. |

### Contrast

The app refuses a palette that does not have the contrast of the palettes of the app. The
error tells which colours and the ratio. The rules use the WCAG contrast ratio:

- 4.5:1 for `ink`, `muted` and `accentText` on `background`, on `surface`, on glass and on
  each part of the home scene that text can be on (the sky, the haze and the ridges).
- 4.5:1 for the two colours of states of the app on these grounds too. On a dark page they are
  `#4CC38A` (an incoming amount) and `#FF8A9A` (a fault). On a light page they are `#1A7A47`
  and `#B42335`.
- 4.5:1 for `onAccent` on `accent`, and for `heading` on `background`.
- 3:1 for `accentText` on the selected tab, and for the mark on the Send button.
- 1.6:1 for the Send button on the scene, and 2:1 for the glow of the scene on `background`.
- 1.8:1 for `trim` on `background`, if the look is not `"rounded"`, or if the palette has a
  `rocket`, `trail`, `burst` or `frame` image.

The app makes the home scene from `background`, `surface`, `accent` and `sceneGlow`. If text
on the scene does not have its contrast, make `sceneGlow` smaller.

### Looks

A look changes the shape of buttons, cards and dialogs, the font of the button labels, the
edges in `trim`, the ornaments of the cards and the rocket. The looks are those of the groups
of palettes of the app:

| Look id | The look |
|---|---|
| `rounded` | The rounded look of the app. No edges and no ornaments. |
| `harryPotter` | Cut corners like a plaque, serif labels, ornaments in the corners. |
| `christmas` | Soft rounded panels, a broad edge like a ribbon, holly and a bow on the cards. |
| `gta` | Hard corners with one corner cut, a thick edge, heavy labels, tape and stars on the cards. |
| `marvel` | Comic panels: cut corners, a thick edge, slanted labels, halftone dots. |
| `cyberpunk` | Cut corners like a HUD, a neon edge, mono labels, brackets on the cards. |

### Drawings

A drawing goes over the home scene and over the "theme" background of the chat. It uses the
colours of the palette. The art id is `<group>.<scene>`:

| Group | Art ids |
|---|---|
| — | `none` |
| Harry Potter | `harryPotter.greatHall`, `harryPotter.castle`, `harryPotter.forest`, `harryPotter.patronus`, `harryPotter.phoenix`, and the Great Hall with the shield of a house: `harryPotter.lionCrest`, `harryPotter.serpentCrest`, `harryPotter.ravenCrest`, `harryPotter.badgerCrest` |
| Christmas | `christmas.village`, `christmas.snow`, `christmas.gingerbread`, `christmas.tree` |
| Grand Theft Auto | `gta.vice`, `gta.santos`, `gta.liberty`, `gta.wanted` |
| Marvel | `marvel.ironMan`, `marvel.spiderMan`, `marvel.hulk`, `marvel.thor` |
| Cyberpunk | `cyberpunk.nightCity`, `cyberpunk.neonNoir`, `cyberpunk.netrunner`, `cyberpunk.bladeRain` |

## Images

The `images` object of a palette has one field for each place in the app. Each field is
optional, and each is an object with the path of its image in `image`:

```json
"images": {
  "scene": { "image": "images/sky.jpg", "opacity": 0.8, "align": "top" },
  "rocket": { "image": "images/ufo.webp", "motion": "hover" },
  "trail": { "image": "images/spark.png", "size": 10 },
  "burst": { "image": "images/burst.gif", "size": 72 },
  "frame": { "image": "images/frame.png", "slice": 40, "border": 20 }
}
```

| Place | Animation | Fields | Where the app shows it |
|---|---|---|---|
| `scene` | no | `opacity` (0 to 1, default `0.5`), `align` (`"top"`, `"center"` or `"bottom"`, default `"top"`) | Behind the ridges of the home scene, and behind the "theme" background of the chat. The image covers the scene and the app cuts what is out of it. It is under the `art` drawing. |
| `rocket` | yes | `motion`: `"hover"` (default) or `"still"` | In the place of the rocket of a launch and of an import. With `"hover"`, the image moves up and down and lifts off as the rocket of the app does. With `"still"`, it stays in its place and fades out at the lift-off. |
| `trail` | yes | `size` (4 to 32 logical pixels, default `12`) | Three copies fall under the rocket while it hovers, and fade, in the place of the smoke. |
| `burst` | yes | `size` (16 to 128 logical pixels, default `64`) | At the lift-off, under the rocket: it grows and fades. At the end of an import, round the nose. |
| `frame` | no | `slice` (1 to 1024 pixels, required), `border` (1 to 20 logical pixels, default `16`) | Round the cards of the deck, and round the cards of a launch and of an import, in the place of the ornaments of the look. |

The formats and the sizes:

- PNG, JPEG, GIF or WebP. The app looks at the first bytes of the file, not at its extension.
  The extension is `.png`, `.jpg`, `.jpeg`, `.gif` or `.webp`.
- A still image is 2048 × 2048 pixels or smaller.
- An animation is an animated GIF or an animated WebP. It loops. Its frames are 512 × 512
  pixels or smaller, it has 120 frames or fewer, and all its frames together have 8 M
  pixels or fewer. A frame of 10 ms or less shows for 100 ms, as in a browser. If "remove
  animations" is on in the system, the app shows the first frame.
- `scene` and `frame` are still images. If you give an animation, the app refuses it.
- Use a transparent background (PNG, GIF or WebP) for `rocket`, `trail`, `burst` and `frame`.

The sizes in the app:

- `rocket`: the app draws the image in a box of 72 × 114 logical pixels, with the aspect of
  the image. Put the nose at the top and the flame at the bottom. For a sharp image on a
  phone, use 2 or 3 times that size (144 × 228 px).
- `trail` and `burst`: `size` is the longer side of the image in the app.
- `frame`: the image is cut in nine parts. `slice` is the width in pixels of each side of
  the image: the four corners are `slice` × `slice`, and the four edges stretch between
  them. The app draws them `border` logical pixels wide. It does not draw the middle of the
  image, so the card shows through it. The texts of a card are 20 logical pixels or more
  from its edge, thus `border` is 20 or less. `slice` is half of the shorter side of the
  image or less.
- `frame`: the app clips the frame to the outline of the card. With the look `"rounded"`,
  the corners of a card are round with a radius of 20 logical pixels; the other looks cut
  their corners. Thus put the drawing of a corner inside that outline. The example frame is
  128 × 128 px with `slice` 40 and `border` 20: a corner of it covers the round corner.

The contrast of `scene`: the app makes a small copy of the image (32 pixels wide) and puts
it with its `opacity` over the sky, over the sky as it settles into the page, and in the
haze. `ink`, `muted`, `accentText` and the two colours of states must have 4.5:1 on each
pixel of it. If not, the app refuses the theme and the error gives the worst ratio. Make
the image darker (a dark palette) or paler (a light palette), or make `opacity` smaller.

The app decodes the images of a palette only when it shows the palette. If an image
cannot be read at that time, the app shows its own drawing in that place.

## Make a theme

1. Copy the folder [`themes/example/`](themes/example/) (`theme.json` and `images/`).
2. Change `id`, `name`, the palettes and the images.
3. Put the files in a `.zip` file: `cd example && zip -r ../dusk.zip theme.json images`.
   Without images, you can also use `theme.json` alone.
4. In the app, open Settings › Display › Import a theme, and select the file.
5. If the app shows an error, read the text under "For the author of the theme". It gives
   the path in `theme.json` (`$.palettes[0].colors.ink`) and the problem. Correct it and
   import the file again.

To update a theme, import a new file with the same `id`. The app replaces the old theme.

## Change this format

- If a change keeps the old themes correct (a new optional field, a new look, a new art id,
  a new place for an image), keep `format` 1. An older app refuses a new look or art id with
  an error that names it. An older app ignores a new place for an image, and shows its own
  drawing there.
- If a change makes old themes incorrect, or changes the meaning of a field, increase
  `format` and the `themeFormatVersion` constant. An older app then refuses the theme and
  tells the user to update the app.
- The app keeps the text of each imported `theme.json`, and reads it again at each start. If
  a newer app refuses a theme that it kept, the theme goes out of the list.
