#!/bin/bash
# Drives the app headless against a throwaway copy of the fixtures and checks what landed on disk.
set -eu
cd "$(dirname "$0")/.."
BIN=${BIN:-target/debug/notati}
WORK=$(mktemp -d)
trap 'rm -rf "$WORK"' EXIT
fail() { echo "FAIL: $*"; exit 1; }

# 1. ⌘N, type, ⌘E: the new note is written to disk by autosave.
cp -R tests/fixtures/notes "$WORK/write"
touch "$WORK/write/Groceries.md"  # newest note: a top-level one
NOTATI_DIR="$WORK/write" "$BIN" --script tests/scripts/write.json --snap target/snaps/script-write.png --size 1180x780 >/dev/null 2>&1 || fail "write script crashed"
[ -f "$WORK/write/Shopping.md" ] || fail "new note not named after its title: $(ls "$WORK/write")"
[ ! -e "$WORK/write/Untitled.md" ] || fail "Untitled.md left behind"
grep -q "^# Shopping" "$WORK/write/Shopping.md" || fail "title not saved"
grep -q "milk and \*\*bread\*\*" "$WORK/write/Shopping.md" || fail "body not saved"
echo "ok: typing autosaves, and the file takes the title (Shopping.md)"

# 2. Dropping a file whose name is taken imports it as "Groceries 2.md" and leaves the original.
cp -R tests/fixtures/notes "$WORK/drop"
touch "$WORK/drop/Groceries.md"  # newest note: a top-level one
sed "s#IMPORT_SRC#$PWD/tests/fixtures/import-src#g" tests/scripts/drop.json > "$WORK/drop.json"
NOTATI_DIR="$WORK/drop" "$BIN" --script "$WORK/drop.json" --snap target/snaps/script-drop.png --size 1180x780 >/dev/null 2>&1 || fail "drop script crashed"
[ -f "$WORK/drop/Groceries 2.md" ] || fail "drop did not import as 'Groceries 2.md': $(ls "$WORK/drop")"
cmp -s "$WORK/drop/Groceries.md" tests/fixtures/notes/Groceries.md || fail "existing note was changed"
echo "ok: drop imports without overwriting"

# 3. Ticking a task in Read view writes [x] back into the file.
cp -R tests/fixtures/notes "$WORK/task"
touch "$WORK/task/Groceries.md"  # newest note: a top-level one
NOTATI_DIR="$WORK/task" "$BIN" --scene read --script tests/scripts/task.json --snap target/snaps/script-task.png --size 1180x780 >/dev/null 2>&1 || fail "task script crashed"
grep -q "^- \[x\] Ship the app" "$WORK/task/Field notes on rendering.md" || fail "task tick not saved: $(grep Ship "$WORK/task/Field notes on rendering.md")"
grep -q "^- \[ \] Tell a friend" "$WORK/task/Field notes on rendering.md" || fail "a different task changed"
echo "ok: ticking a task saves it to the file"

# 4. ⌘O imports both picked files; ⌘⇧S exports the open note to the picked path.
cp -R tests/fixtures/notes "$WORK/dialogs"
touch "$WORK/dialogs/Groceries.md"  # newest note: a top-level one
mkdir -p "$WORK/export"
sed -e "s#IMPORT_SRC#$PWD/tests/fixtures/import-src#g" -e "s#EXPORT_DIR#$WORK/export#g" tests/scripts/dialogs.json > "$WORK/dialogs.json"
NOTATI_DIR="$WORK/dialogs" "$BIN" --script "$WORK/dialogs.json" --snap target/snaps/script-dialogs.png --size 1180x780 >/dev/null 2>&1 || fail "dialog script crashed"
[ -f "$WORK/dialogs/log.txt" ] || fail "⌘O did not import log.txt"
[ -f "$WORK/dialogs/Groceries 2.md" ] || fail "⌘O did not import Groceries.md as a copy"
[ -f "$WORK/export/exported.md" ] || fail "⌘⇧S did not export"
cmp -s "$WORK/export/exported.md" "$WORK/dialogs/Groceries 2.md" || fail "export is not the open note"
echo "ok: import and export dialogs"

# 5. A new note whose title is taken settles on one numbered name and stays there across saves.
cp -R tests/fixtures/notes "$WORK/dup"
touch "$WORK/dup/Groceries.md"  # newest note: a top-level one
NOTATI_DIR="$WORK/dup" "$BIN" --script tests/scripts/dup-title.json --snap target/snaps/script-dup.png --size 1180x780 >/dev/null 2>&1 || fail "dup script crashed"
[ -f "$WORK/dup/Groceries 2.md" ] || fail "expected 'Groceries 2.md': $(ls "$WORK/dup")"
[ "$(ls "$WORK/dup" | grep -c '^Groceries')" = 2 ] || fail "file moved more than once: $(ls "$WORK/dup")"
grep -q "more and more" "$WORK/dup/Groceries 2.md" || fail "later text not saved"
cmp -s "$WORK/dup/Groceries.md" tests/fixtures/notes/Groceries.md || fail "the existing Groceries note changed"
echo "ok: a taken title gets one numbered name"

# 6. Finder's "Open With → Notati" imports the file and opens it.
cp -R tests/fixtures/notes "$WORK/openwith"
touch "$WORK/openwith/Groceries.md"  # newest note: a top-level one
sed "s#IMPORT_SRC#$PWD/tests/fixtures/import-src#g" tests/scripts/open-with.json > "$WORK/open-with.json"
NOTATI_DIR="$WORK/openwith" "$BIN" --script "$WORK/open-with.json" --tree "$WORK/openwith-tree.json" --size 1180x780 >/dev/null 2>&1 || fail "open-with script crashed"
[ -f "$WORK/openwith/log.txt" ] || fail "Open With did not import log.txt"
grep -q "From another app" "$WORK/openwith-tree.json" || fail "Open With did not show the file"
echo "ok: Open With imports and shows the file"

# 7. Read view: clicking a paragraph edits it in place (rich text); typing saves; Esc closes.
cp -R tests/fixtures/notes "$WORK/inline"
touch "$WORK/inline/Groceries.md"  # newest note: a top-level one
NOTATI_DIR="$WORK/inline" "$BIN" --scene read --script tests/scripts/inline.json --tree "$WORK/inline-tree.json" --size 1180x780 >/dev/null 2>&1 || fail "inline script crashed"
grep -q "and \[links\](https://github.com/anomalyco/rune). Edited in place.$" "$WORK/inline/Field notes on rendering.md" || fail "inline edit not saved: $(sed -n 3p "$WORK/inline/Field notes on rendering.md")"
! grep -q '"inline-edit"' "$WORK/inline-tree.json" || fail "Esc did not close the inline editor"
[ "$(diff <(sed 3d tests/fixtures/notes/'Field notes on rendering.md') <(sed 3d "$WORK/inline/Field notes on rendering.md"))" = "" ] || fail "editing one paragraph changed other lines"
cp -R tests/fixtures/notes "$WORK/dbl"
touch "$WORK/dbl/Groceries.md"  # newest note: a top-level one
NOTATI_DIR="$WORK/dbl" "$BIN" --scene read --script tests/scripts/dblclick.json --tree "$WORK/dbl-tree.json" --size 1180x780 >/dev/null 2>&1 || fail "double-click script crashed"
grep -q '"inline-edit"' "$WORK/dbl-tree.json" || fail "double-click did not open the inline editor"
echo "ok: double-click edits in place"

# 7b. The formatting bar: select a word, press B, the word is saved as **word**.
cp -R tests/fixtures/notes "$WORK/bold"
touch "$WORK/bold/Groceries.md"  # newest note: a top-level one
NOTATI_DIR="$WORK/bold" "$BIN" --scene read --script tests/scripts/bold.json --size 1180x780 >/dev/null 2>&1 || fail "bold script crashed"
before=$(sed -n 3p tests/fixtures/notes/'Field notes on rendering.md' | grep -o '\*\*' | wc -l)
after=$(sed -n 3p "$WORK/bold/Field notes on rendering.md" | grep -o '\*\*' | wc -l)
[ "$after" -gt "$before" ] || fail "bold not applied: $(sed -n 3p "$WORK/bold/Field notes on rendering.md")"
echo "ok: formatting bar bolds the selection"

# 7c. Selecting text by dragging, or ticking a task, doesn't open the editor.
cp -R tests/fixtures/notes "$WORK/noopen"
touch "$WORK/noopen/Groceries.md"  # newest note: a top-level one
NOTATI_DIR="$WORK/noopen" "$BIN" --scene read --script tests/scripts/no-open.json --tree "$WORK/noopen-tree.json" --size 1180x780 >/dev/null 2>&1 || fail "no-open script crashed"
! grep -q '"inline-edit"' "$WORK/noopen-tree.json" || fail "a single click or drag-select opened the editor"
cp -R tests/fixtures/notes "$WORK/task2"
touch "$WORK/task2/Groceries.md"  # newest note: a top-level one
NOTATI_DIR="$WORK/task2" "$BIN" --scene read --script tests/scripts/task.json --tree "$WORK/task2-tree.json" --size 1180x780 >/dev/null 2>&1 || fail "task script crashed"
! grep -q '"inline-edit"' "$WORK/task2-tree.json" || fail "ticking a task opened the editor"
echo "ok: single clicks, drag-select and ticking tasks leave the page as it is"

# 8. Dragging the dividers resizes the sidebar and the split.
cp -R tests/fixtures/notes "$WORK/handles"
touch "$WORK/handles/Groceries.md"  # newest note: a top-level one
NOTATI_DIR="$WORK/handles" "$BIN" --script tests/scripts/handles.json --tree "$WORK/handles-tree.json" --size 1180x780 >/dev/null 2>&1 || fail "handles script crashed"
python3 - "$WORK/handles-tree.json" <<'PY' || fail "dividers did not move"
import json, sys
def find(n, key):
    if isinstance(n, dict):
        if n.get("key") == key: return n
        n = list(n.values())
    if isinstance(n, list):
        for v in n:
            r = find(v, key)
            if r: return r
t = json.load(open(sys.argv[1]))
side = find(t, "sidebar")["bounds"][2]
split = find(t, "split-handle")["bounds"][0] + 5
assert abs(side - 354) < 1, f"sidebar width {side}, want 354"
assert abs(split - (354 + (1180 - 354) / 2 - 120)) < 2, f"split at {split}"
PY
echo "ok: sidebar and split dividers drag"

# 9. Clicking the toolbar title renames the note: its heading changes and the file follows.
cp -R tests/fixtures/notes "$WORK/rename"
touch "$WORK/rename/Groceries.md"  # newest note: a top-level one
NOTATI_DIR="$WORK/rename" "$BIN" --scene read --script tests/scripts/rename.json --size 1180x780 >/dev/null 2>&1 || fail "rename script crashed"
[ -f "$WORK/rename/Rendering notes.md" ] || fail "renamed file missing: $(ls "$WORK/rename")"
[ ! -e "$WORK/rename/Field notes on rendering.md" ] || fail "old file left behind"
head -1 "$WORK/rename/Rendering notes.md" | grep -qx "# Rendering notes" || fail "heading not updated: $(head -1 "$WORK/rename/Rendering notes.md")"
echo "ok: renaming from the title"

# 10. Sticky note: ⌘⇧P hides the main window and shows the note on top; typing there saves;
#     ⌘↩ hides the sticky and brings the main window back on the same note.
cp -R tests/fixtures/notes "$WORK/sticky"
touch "$WORK/sticky/Groceries.md"
NOTATI_DIR="$WORK/sticky" "$BIN" --desktop tests/fixtures/notes/images/screenshot.png --size 1440x900 --scale 1 \
    --script tests/scripts/sticky.json --snap target/snaps/script-sticky.png --window notes --tree "$WORK/sticky-tree.json" >/dev/null 2>&1 || fail "sticky script crashed"
tail -1 "$WORK/sticky/Groceries.md" | grep -qx "Written on the sticky" || fail "sticky edit not saved: $(tail -2 "$WORK/sticky/Groceries.md")"
python3 - "$WORK/sticky-tree.json" <<'PY' || fail "windows not swapped back after Done"
import json, sys
t = json.load(open(sys.argv[1]))
vis = {w["key"]: w["visible"] for w in t["windows"]}
assert vis["notes"] and not any(v for k, v in vis.items() if k.startswith("sticky")), vis
assert "Written on the sticky" in json.dumps(t), "main window didn't reload the note"
PY
echo "ok: pin as sticky, edit there, Done returns to the app"

# 11. Folders: ⌘⇧N makes a folder (name typed in place), ⌘N then writes a note inside it.
cp -R tests/fixtures/notes "$WORK/folders"
touch "$WORK/folders/Groceries.md"  # newest note: a top-level one
NOTATI_DIR="$WORK/folders" "$BIN" --script tests/scripts/new-folder.json --snap target/snaps/script-folder.png --size 1180x780 >/dev/null 2>&1 || fail "new-folder script crashed"
[ -d "$WORK/folders/Ideas" ] || fail "folder not created: $(ls "$WORK/folders")"
[ -f "$WORK/folders/Ideas/First idea.md" ] || fail "note not created inside the new folder: $(ls -R "$WORK/folders/Ideas")"
echo "ok: new folder, and a new note inside it"

# 12. Double-clicking a folder renames it on disk, notes and all.
cp -R tests/fixtures/notes "$WORK/rnfolder"
touch "$WORK/rnfolder/Groceries.md"  # newest note: a top-level one
NOTATI_DIR="$WORK/rnfolder" "$BIN" --script tests/scripts/rename-folder.json --size 1180x780 >/dev/null 2>&1 || fail "rename-folder script crashed"
[ -f "$WORK/rnfolder/Home/Journal.md" ] && [ ! -e "$WORK/rnfolder/Personal" ] || fail "folder not renamed: $(ls "$WORK/rnfolder")"
echo "ok: renaming a folder"

# 13. Dragging a note onto a folder moves it there.
cp -R tests/fixtures/notes "$WORK/dragmove"
touch "$WORK/dragmove/Groceries.md"  # newest note: a top-level one
NOTATI_DIR="$WORK/dragmove" "$BIN" --tree "$WORK/dm-tree.json" --size 1180x780 >/dev/null 2>&1
python3 - "$WORK/dm-tree.json" "$WORK/dragmove" > "$WORK/dragmove.json" <<'PY'
import json, sys
t = json.load(open(sys.argv[1]))
def find(n, key):
    if isinstance(n, dict):
        if n.get("key") == key: return n
        n = list(n.values())
    if isinstance(n, list):
        for v in n:
            r = find(v, key)
            if r: return r
src = find(t, "note:" + sys.argv[2] + "/Trip to Lisbon.md")["bounds"]
dst = find(t, "folder:Personal")["bounds"]
dy = (dst[1] + dst[3] / 2) - (src[1] + src[3] / 2)
print(json.dumps([
    {"t": 0.3, "type": "drag", "key": "note:" + sys.argv[2] + "/Trip to Lisbon.md", "dx": 0, "dy": dy, "dur": 0.6},
    {"t": 1.6, "type": "mark", "name": "end"}]))
PY
NOTATI_DIR="$WORK/dragmove" "$BIN" --script "$WORK/dragmove.json" --size 1180x780 >/dev/null 2>&1 || fail "drag-move script crashed"
[ -f "$WORK/dragmove/Personal/Trip to Lisbon.md" ] && [ ! -e "$WORK/dragmove/Trip to Lisbon.md" ] || fail "drag did not move the note: $(ls "$WORK/dragmove" "$WORK/dragmove/Personal")"
echo "ok: dragging a note onto a folder moves it"

# 14. A note forced right-to-left still ticks the right task (offsets mapped past direction marks).
cp -R tests/fixtures/notes "$WORK/rtltask"
NOTATI_DIR="$WORK/rtltask" "$BIN" --scene read-rtl --script tests/scripts/task.json --size 1180x780 >/dev/null 2>&1 || fail "rtl task script crashed"
grep -q "^- \[x\] Ship the app" "$WORK/rtltask/Field notes on rendering.md" || fail "rtl task tick not saved: $(grep -n 'Ship\|Write the\|Tell' "$WORK/rtltask/Field notes on rendering.md")"
grep -q "^- \[ \] Tell a friend" "$WORK/rtltask/Field notes on rendering.md" || fail "rtl tick changed the wrong task"
! grep -q $'‏' "$WORK/rtltask/Field notes on rendering.md" || fail "a direction mark leaked into the file"
echo "ok: forced direction keeps task ticks on the right line, file untouched by marks"

# 15. The outline: hovering the rail lists the sections; clicking one jumps there.
cp -R tests/fixtures/notes "$WORK/toc"
printf '[{"t":0.4,"type":"move","key":"outline"},{"t":1.0,"type":"click","key":"toc-14"},{"t":1.8,"type":"move","key":"outline"},{"t":2.6,"type":"mark","name":"end"}]' > "$WORK/toc.json"
NOTATI_DIR="$WORK/toc" "$BIN" --scene diagrams --script "$WORK/toc.json" --tree "$WORK/toc-tree.json" --size 1180x780 >/dev/null 2>&1 || fail "outline script crashed"
python3 - "$WORK/toc-tree.json" <<'PY' || fail "outline did not jump to Quadrant"
import json, sys
t = json.load(open(sys.argv[1]))
def walk(n, out):
    if isinstance(n, dict):
        if (n.get("key") or "").startswith("toc-"): out.append(n)
        for v in n.values():
            if isinstance(v, (list, dict)): walk(v, out)
    elif isinstance(n, list):
        for v in n: walk(v, out)
rows = []; walk(t, rows)
assert len(rows) >= 8, f"panel shows {len(rows)} sections"
s = json.dumps(t)
assert "Quadrant" in s
PY
echo "ok: outline lists sections and jumps"

# 16. Settings (⌘,): appearance, reading font and size are picked from the sheet.
cp -R tests/fixtures/notes "$WORK/settings"
NOTATI_DIR="$WORK/settings" "$BIN" --scene read --script tests/scripts/settings.json --tree "$WORK/settings-tree.json" --snap target/snaps/script-settings.png --theme light --size 1180x860 >/dev/null 2>&1 || fail "settings script crashed"
python3 - "$WORK/settings-tree.json" <<'PY' || fail "settings did not apply"
import json, sys
t = json.load(open(sys.argv[1]))
def find(n, key):
    if isinstance(n, dict):
        if n.get("key") == key: return n
        n = list(n.values())
    if isinstance(n, list):
        for v in n:
            r = find(v, key)
            if r: return r
for key in ["set-appearance-Dark", "set-font-Georgia", "set-size-Large"]:
    n = find(t, key)
    assert n and "checked" in n.get("states", []), f"{key} not picked: {n}"
PY
echo "ok: settings sheet picks appearance, font and size"

# 17. Canvases: draw a box and an ellipse, connect them with an arrow, label the box, Esc to
#     close. The drawing lands in the .canvas.svg file, the arrow attached at both ends.
cp -R tests/fixtures/notes "$WORK/canvas"
NOTATI_DIR="$WORK/canvas" "$BIN" --scene canvas-new --script tests/scripts/canvas-draw.json --tree "$WORK/canvas-tree.json" --size 1180x780 >/dev/null 2>&1 || fail "canvas draw script crashed"
F="$WORK/canvas/Work/Release flow.canvas.svg"
grep -q '^<svg ' "$F" || fail "canvas is not an SVG"
grep -qE "$(printf '^rect\t1\t.*\tStart$')" "$F" || fail "labelled box not saved: $(grep -a '^rect' "$F")"
grep -qE "$(printf '^ellipse\t2\t')" "$F" || fail "ellipse not saved"
grep -qE "$(printf '^line\t3\t[^\t]*\t[^\t]*\tarrow-end\t[^ ]+ [^ ]+ 1 [^ ]+ [^ ]+ 2 0\t')" "$F" || fail "arrow not attached to both shapes: $(grep -a '^line' "$F")"
! grep -q '"canvas-sheet"' "$WORK/canvas-tree.json" || fail "Esc did not close the canvas"
echo "ok: drawing on a canvas, arrows attach to shapes, the file is an SVG"

# 18. ⇧⌘D in a note: a canvas is made beside it and embedded; what's drawn is saved.
cp -R tests/fixtures/notes "$WORK/insert"
NOTATI_DIR="$WORK/insert" "$BIN" --scene formatting --script tests/scripts/canvas-insert.json --size 1180x780 >/dev/null 2>&1 || fail "canvas insert script crashed"
[ -f "$WORK/insert/Formatting canvas.canvas.svg" ] || fail "no canvas made beside the note: $(ls "$WORK/insert")"
grep -qx '!\[Formatting canvas\](Formatting%20canvas.canvas.svg)' "$WORK/insert/Formatting.md" || fail "canvas not embedded: $(tail -3 "$WORK/insert/Formatting.md")"
grep -qE "$(printf '^diamond\t1\t.*\tDecide$')" "$WORK/insert/Formatting canvas.canvas.svg" || fail "drawing not saved"
echo "ok: inserting a canvas into a note"

# 19. Renaming a canvas in its sheet renames the file and the note's link follows.
cp -R tests/fixtures/notes "$WORK/canvasname"
NOTATI_DIR="$WORK/canvasname" "$BIN" --scene canvas-embed --script tests/scripts/canvas-rename.json --size 1180x780 >/dev/null 2>&1 || fail "canvas rename script crashed"
[ -f "$WORK/canvasname/Work/Shipping flow.canvas.svg" ] && [ ! -e "$WORK/canvasname/Work/Release flow.canvas.svg" ] || fail "canvas not renamed: $(ls "$WORK/canvasname/Work")"
grep -qx '!\[Shipping flow\](Shipping%20flow.canvas.svg)' "$WORK/canvasname/Work/Release plan.md" || fail "link didn't follow the rename"
echo "ok: renaming a canvas keeps its embed working"

# 20. Quick sticky notes: ⇧⌘Y opens one ready to type, ⌘N on it opens another beside it, ⌘W
#     closes one and keeps its note; a quick note closed empty leaves nothing behind.
cp -R tests/fixtures/notes "$WORK/quick"
NOTATI_DIR="$WORK/quick" "$BIN" --desktop tests/fixtures/notes/images/screenshot.png --size 1440x900 --scale 1 \
    --script tests/scripts/quick-stickies.json --snap target/snaps/script-quick.png --window notes --tree "$WORK/quick-tree.json" >/dev/null 2>&1 || fail "quick sticky script crashed"
[ -f "$WORK/quick/Sticky Notes/First thought.md" ] || fail "first quick note not saved: $(ls "$WORK/quick/Sticky Notes" 2>&1)"
[ -f "$WORK/quick/Sticky Notes/Second thought.md" ] || fail "second quick note not saved: $(ls "$WORK/quick/Sticky Notes")"
[ "$(ls "$WORK/quick/Sticky Notes" | wc -l | tr -d ' ')" = 2 ] || fail "an empty quick note was kept: $(ls "$WORK/quick/Sticky Notes")"
python3 - "$WORK/quick-tree.json" <<'PY' || fail "sticky windows not as expected"
import json, sys
t = json.load(open(sys.argv[1]))
vis = {w["key"]: w["visible"] for w in t["windows"]}
assert vis["notes"] and vis["sticky"] and not vis["sticky-2"], vis
PY
echo "ok: quick sticky notes open side by side and save as notes"

# 21. Closing the notes window keeps Notati in the Dock; clicking the Dock icon brings the notes
#     window back, not a sticky that was closed earlier.
cp -R tests/fixtures/notes "$WORK/reopen"
NOTATI_DIR="$WORK/reopen" "$BIN" --desktop tests/fixtures/notes/images/screenshot.png --size 1440x900 --scale 1 \
    --script tests/scripts/reopen.json --window notes --tree "$WORK/reopen-tree.json" >/dev/null 2>&1 || fail "reopen script crashed"
python3 - "$WORK/reopen-tree.json" <<'PY' || fail "the Dock icon didn't bring the notes window back"
import json, sys
t = json.load(open(sys.argv[1]))
vis = {w["key"]: w["visible"] for w in t["windows"]}
assert vis["notes"] and not any(v for k, v in vis.items() if k.startswith("sticky")), vis
PY
echo "ok: closing the window and clicking the Dock icon brings the notes back"

# 22. Tabs: a double-click opens a note in a tab (the open note becomes the first), a click shows
#     one in a preview tab, ⌘W closes it, ⌘1 picks the first, ⌘T writes a new note in a tab
#     beside it, and dragging a tab moves it.
cp -R tests/fixtures/notes "$WORK/tabs"
sed "s#DIR#$WORK/tabs#g" tests/scripts/tabs.json > "$WORK/tabs.json"
NOTATI_DIR="$WORK/tabs" "$BIN" --scene read --script "$WORK/tabs.json" --tree "$WORK/tabs-tree.json" --size 1180x780 >/dev/null 2>&1 || fail "tabs script crashed"
python3 - "$WORK/tabs-tree.json" <<'PY' || fail "tabs not as expected"
import json, sys
t = json.load(open(sys.argv[1]))
tabs = {}
def walk(n):
    if isinstance(n, dict):
        k = n.get("key") or ""
        if k.startswith("tab-") and k[4:].isdigit() and n.get("label"):
            tabs[int(k[4:])] = n["label"]
        for v in n.values():
            if isinstance(v, (dict, list)): walk(v)
    elif isinstance(n, list):
        for v in n: walk(v)
walk(t)
order = [tabs[i] for i in sorted(tabs)]
assert order == ["Field notes on rendering", "Release flow", "Tabbed idea", "Groceries"], order
PY
[ -f "$WORK/tabs/Tabbed idea.md" ] || fail "the new tab's note wasn't saved"
echo "ok: tabs open, preview, close, switch, make new notes and reorder"
