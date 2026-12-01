#!/usr/bin/env bash
# ─── ui_renders.sh ────────────────────────────────────────────────────────
# Draw the screens of the app from sample data, without a phone, and make a
# page to review them: ui-renders/index.html. See docs/ui-renders.md.
#
#   scripts/ui_renders.sh                                  # all the render tests
#   scripts/ui_renders.sh test/celaut_render_test.dart     # one area (path from app/)
#   ARGUS_RENDER_PALETTES=nord,dracula scripts/ui_renders.sh   # other palettes
#
# Without arguments, the script removes ui-renders/ first, so that no old PNG
# stays. With arguments, it keeps the PNGs of the other tests. A layout error
# makes its test fail, but the PNG is saved (with the yellow and black bar),
# and the script makes the page all the same.
#
set -uo pipefail

SCRIPT_DIR="$(cd "$(dirname "$0")" && pwd)"
REPO_ROOT="$(cd "$SCRIPT_DIR/.." && pwd)"
OUT="$REPO_ROOT/ui-renders"

if ! command -v flutter >/dev/null && [ -x "$HOME/development/flutter/bin/flutter" ]; then
  PATH="$HOME/development/flutter/bin:$PATH"
fi

cd "$REPO_ROOT/app"
if [ $# -eq 0 ]; then
  rm -rf "$OUT"
  set -- test/*render_test.dart
fi

ARGUS_UI_RENDERS=1 flutter test "$@"
status=$?

python3 - "$OUT" <<'EOF'
import html, re, sys
from pathlib import Path

out = Path(sys.argv[1])
# <screen>-<palette>-<scale>x[-<variant>]: the variant (an old file name) goes to the screen, -full to the look.
look = re.compile(r'^(?P<screen>.+?)-(?P<look>[a-z0-9_]+-\d+(?:\.\d+)?x)(?P<variant>-.+)?$')
groups = {}
for png in sorted(out.rglob('*.png')):
    rel = png.relative_to(out)
    m = look.match(png.stem)
    if not m:
        screen, tag = png.stem, ''
    elif m['variant'] == '-full':
        screen, tag = m['screen'], m['look'] + '-full'
    else:
        screen, tag = m['screen'] + (m['variant'] or ''), m['look']
    folder = str(rel.parent) if str(rel.parent) != '.' else ''
    groups.setdefault(folder, {}).setdefault(screen, []).append((tag, rel.as_posix()))

sections = []
for folder, screens in groups.items():
    rows = []
    for screen, shots in screens.items():
        shots.sort(key=lambda shot: (shot[0].removesuffix('-full'), shot[0].endswith('-full')))
        cells = ''.join(
            f'<figure><a href="{html.escape(src)}" target="_blank"><img loading="lazy" src="{html.escape(src)}" '
            f'alt="{html.escape(screen)} {html.escape(tag)}"></a><figcaption>{html.escape(tag)}</figcaption></figure>'
            for tag, src in shots)
        rows.append(f'<div class="row" data-name="{html.escape(folder + "/" + screen)}">'
                    f'<h3>{html.escape(screen)}</h3><div class="shots">{cells}</div></div>')
    sections.append(f'<section><h2>{html.escape(folder or "/")}</h2>{"".join(rows)}</section>')

count = sum(len(s) for g in groups.values() for s in g.values())
page = f'''<!doctype html>
<html lang="en"><head><meta charset="utf-8"><meta name="viewport" content="width=device-width, initial-scale=1">
<title>UI renders</title>
<style>
  :root {{ --bg: #f4f1ec; --fg: #1d2b2a; --muted: #6b7472; --card: #fff; --line: #ddd8d0; }}
  @media (prefers-color-scheme: dark) {{ :root {{ --bg: #0f1716; --fg: #ece6dc; --muted: #93a09d; --card: #182321; --line: #2b3a38; }} }}
  body {{ margin: 0; background: var(--bg); color: var(--fg); font: 14px/1.4 system-ui, sans-serif; }}
  header {{ position: sticky; top: 0; z-index: 1; display: flex; gap: 16px; align-items: center; flex-wrap: wrap;
           padding: 12px 16px; background: var(--bg); border-bottom: 1px solid var(--line); }}
  header h1 {{ margin: 0; font-size: 18px; }}
  header input {{ flex: 1; min-width: 160px; max-width: 360px; padding: 6px 10px; border: 1px solid var(--line);
                 border-radius: 6px; background: var(--card); color: var(--fg); font: inherit; }}
  header span {{ color: var(--muted); }}
  section {{ padding: 0 16px; }}
  h2 {{ margin: 24px 0 8px; font-size: 16px; }}
  h3 {{ margin: 0 0 6px; font-size: 13px; font-weight: 600; }}
  .row {{ padding: 12px 0; border-top: 1px solid var(--line); }}
  .shots {{ display: flex; gap: 12px; overflow-x: auto; align-items: flex-start; }}
  figure {{ margin: 0; flex: none; }}
  img {{ display: block; width: 180px; border-radius: 8px; border: 1px solid var(--line); background: var(--card); }}
  figcaption {{ margin-top: 4px; color: var(--muted); font-size: 12px; }}
</style></head>
<body>
<header><h1>UI renders</h1><input type="search" placeholder="Filter: celaut, chat, ledger..." autofocus>
<span>{count} images</span></header>
{"".join(sections)}
<script>
  const input = document.querySelector('input');
  input.addEventListener('input', () => {{
    const words = input.value.toLowerCase().split(/\\s+/).filter(Boolean);
    for (const row of document.querySelectorAll('.row')) {{
      const text = row.dataset.name + ' ' + [...row.querySelectorAll('figcaption')].map(f => f.textContent).join(' ');
      row.hidden = !words.every(w => text.toLowerCase().includes(w));
    }}
    for (const s of document.querySelectorAll('section')) s.hidden = !s.querySelector('.row:not([hidden])');
  }});
</script>
</body></html>
'''
out.mkdir(parents=True, exist_ok=True)
(out / 'index.html').write_text(page)
print(f'{count} images: {out / "index.html"}')
EOF

exit $status
