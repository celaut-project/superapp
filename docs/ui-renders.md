# UI renders: screenshots for a design review

The render tests draw the screens of the app from sample data, on a 390x844 phone, without
a phone or an emulator. They save each screen as a PNG file. A script puts all the PNG files on
one page. Use this page to review the design, and to compare the screens before and after a
change.

## Make the renders

From the root of the repository:

```sh
scripts/ui_renders.sh                                  # all the render tests
scripts/ui_renders.sh test/celaut_render_test.dart     # one area (the path is from app/)
ARGUS_RENDER_PALETTES=nord,dracula scripts/ui_renders.sh   # other palettes
```

Then open `ui-renders/index.html` in a browser. The page shows the screens in rows, one row
for each screen, with the looks side by side. The filter field at the top finds a screen by
its name, its folder or its palette (`chat`, `celaut`, `ledger`). Click an image to see it at
full size.

Without arguments, the script removes `ui-renders/` first. Thus no old PNG stays. With
arguments, the script keeps the PNG files of the other tests.

`ui-renders/` is not in git (`.gitignore`). Do not commit the PNG files.

## The looks

Each screen of the gallery has these looks:

| File name | Palette | Text |
|---|---|---|
| `<screen>-watchful-1x.png` | Celaut Teal (the default dark palette) | normal |
| `<screen>-ledger-1x.png` | Celaut Cream (the default light palette) | normal |
| `<screen>-harbor-1x.png` | Harbor (a teal accent on navy) | normal |
| `<screen>-watchful-1.6x.png` | Celaut Teal | 1.6x, the largest text that the app permits |

A long screen also has a `-full.png` file for each look. This file shows all of the page,
not only the part on the phone screen.

`ARGUS_RENDER_PALETTES` replaces the looks. It is a list of palette ids, separated by commas.
The gallery then shows each palette at normal text. The ids are in
`app/lib/theme/argus_theme.dart` (`id:`). An incorrect id stops the test and shows the list
of the ids.

## The render tests

| Test (in `app/test/`) | Screens | Folder in `ui-renders/` |
|---|---|---|
| `celaut_render_test.dart` | Celaut: chats, services, nodes, cards | `screens/celaut/` |
| `wallet_render_test.dart` | The Ergo and Bitcoin wallets | `screens/wallet/`, `screens/bitcoin/` |
| `settings_render_test.dart` | Settings | `screens/settings/` |
| `home_design_render_test.dart` | The home screens, from sample data | `v3/` |
| `home_hero_render_test.dart` | The home screens, and their motion | `rich/` |
| `home_reference_render_test.dart` | The home screens beside a reference image | `ref/` |
| `ui_render_test.dart` | The home screens as the app wires them | the root of `ui-renders/`, `wired/` |

Without `ARGUS_UI_RENDERS`, the tests write nothing. They are then layout checks and they run
with the other tests.

## A layout error

If a screen overflows (for example at 1.6x text), its test fails. The PNG file is saved
before the check. Thus the image shows the error as a yellow and black bar at the edge that
overflows. The script makes the page, and then it stops with the failure status of the tests.

## Add a screen

Add a `renderScreen` call to the render test of its area. The function is in
`app/test/support/render_harness.dart`:

```dart
renderScreen('celaut/balancer', () => BalancerScreen(weights: _Weights()), fullPage: true);
renderScreen(
  'celaut/balancer-advanced',
  () => BalancerScreen(weights: _Weights()),
  act: (tester) async {
    await tester.scrollUntilVisible(find.byKey(const Key('balancer-advanced')), 300,
        scrollable: find.byType(Scrollable).first);
    await tester.tap(find.byKey(const Key('balancer-advanced')));
  },
);
```

- The name is the path of the file in `ui-renders/screens/`, without the look.
- `build` makes the screen with sample data. Use the fakes of the widget test of the screen.
- `setUp` runs before the screen: use it to give data to stores and fakes.
- `act` runs after the screen is stable: use it to scroll, to type, or to open a sheet.
- `fullPage: true` also saves the `-full.png` file.

A lazy list does not build the rows that are not on the screen. Thus use `scrollUntilVisible`
before a tap on such a row, not `ensureVisible`.

## Compare with a mockup

`saveBesideReference` in `render_harness.dart` saves a screen beside a part of a reference
image, for example a mockup of a new design. `home_reference_render_test.dart` uses it:

```sh
cd app
ARGUS_UI_RENDERS=1 ARGUS_REFERENCE=/path/to/reference.png flutter test test/home_reference_render_test.dart
```
