# Lux Renata Toolkit

Start `LR Toolkit.exe`. It reads the Dev mod in about a second. Nothing is written into the mod until you write the list
under **Changes to write**. `F5` reads the mod again.

| Folder | What is in it |
|---|---|
| `projects/` | One JSON file for each mod: folders, calendar, starts, tier names. `lux_renata.json` is the default. |
| `tools/` | Your own tools, one JSON file each |
| `notes/` | Notes, one JSON file each |
| `drafts/` | Bookmarks, characters, moved borders and lists you wrote |
| `crates/` | The program: `core` (reading and rules), `cli` (`lrt`), `app` (the window) |

The toolkit stands in the Dev mod under `Stuff`. Paintings, lore tables, builders and backups stay in the workspace; its folder is
`workspace` in `projects/lux_renata.json`. Programs, cache and drafts are not in Git: on another computer set the folders there
and build the programs first.

## Changing the mod
1. Put changes on the list, from any of these: **To the changes** on the map, **Title history** (click an entry, change it,
   Put on the list), **edit** in History faults, **Change** beside a character, and the character and bookmark drafts.
2. **Changes to write** shows every line that would change and tries it on the whole mod: new faults, later history that
   overrides the change, and what to run afterwards. A red line stops the write.
3. **Write to the mod**, then **Yes, write**. Close the game first. The old files go to
   `mod_backups/_backup_toolkit_<MMDD>_<time>`.
4. **Undo** puts a write back, byte for byte, and its changes back on the list. It refuses if one of the files has changed
   since: undo later writes first.
Only the words that change are touched. A changed line gets a comment with the date and the old value, and an entry that is
taken out stays as a comment. It writes holder, liege, de jure liege and government of titles; name, dates, parents,
dynasty, culture and rite of characters; new characters and new bookmarks. Committing in Git stays with you.

## Every standing check at once
`lrt audit` runs them all in about a second: history, sets, bookmarks, regions, map, roads, arms, districts, text files and the rules
behind faults that reached the game once (`lrt audit --json` or the list in `crates/core/src/audit.rs` names them). Run it after every
change of the mod, before ck3-tiger. It changes nothing in the mod.

- It shows what is **new**. What stood there before is on `projects/lux_renata_audit_known.json`: known does not mean right.
  `--all` shows those too, `lrt audit roads arms` runs only some, `--accept` makes what stands now the known list.
- Accept only what you have looked at. A fault that is mended leaves the list with the next `--accept`.
- `lrt audit --mod <folder>` looks at a copy of the mod, such as the Steam Beta, against the same list.
- It ends with an error code if there is a new error, so a script can stop on it.
- It does not take the place of ck3-tiger, nor of a start of the game.

## Moving borders for a mock-up
1. **Map and borders**, set the date. Right-click the map and choose the duchy, kingdom or empire that takes land.
2. Click the land. A duchy takes counties, a kingdom takes duchies, an empire takes kingdoms.
3. **Save** writes a JSON file to share and the history lines to copy into the mod.
To give a county to another ruler, click one of that ruler's counties, then right-click the county they should get.

## Bookmark maps and portraits

Page **Bookmark maps**. Each map is drawn from the borders of its start, in the style the mod's maps have now.

- Drag a portrait to place it. From then on all portraits of that bookmark stay where you see them. The wheel zooms, the right
  button moves the map. **Let the toolkit choose again** forgets what was set by hand.
- **Compare all** draws every map. Green: the mod has these borders. Gold: borders or rulers changed since the picture was made.
- **Write this map** and **Write ... out of date** put map, realms and places into the mod, with a backup. Undo is under Changes to write.
- **See its map** on the page Bookmarks shows the map of a draft.
- Portraits: only the game can draw a face. Open the start, run `dump_bookmark_portraits` in the console, press F5 here and choose
  **Take in**. A picture is taken only if it was dumped from that very ruler. **Lend a face** sets a stand-in until then.
  **Same face in play** gives a ruler the face of their picture in the game too, unless somebody designed one.
- What is set by hand stands in `projects/lux_renata_bookmark_maps.json`; what the screen covers, marks and lettering in
  `bookmark_maps` of the project file. Not made here: a new bookmark's form (government_forms.py).

Command line: `lrt maps [bookmark ...] [--write --yes]`, `lrt place`, `lrt crop`, `lrt portraits [--take | --faces | --stand-in <ruler>] [--yes]`.

## Tabs and Start buttons

Page **Tabs and buttons**: the picture on a bookmark's tab and the one on its Start button, both cut from a painting.

- Choose a bookmark at the left and a painting at the right. The gold frame is the tab, the blue one the Start button. Drag a frame to
  move it, a corner (or the wheel) to make it larger or smaller. Above you see both as the start screen shows them, beside those in the mod.
- **Right their shape**: the start screen squeezes the tab to three quarters of its width, so people cut in the file's own shape look
  thin. This cuts them in the shape the screen shows. A new choice has it from the start.
- Light, colour and mirrored; **Button as the tab** puts the blue frame on the same spot.
- **Add one**, or a picture dropped on the window, copies a picture into `art_sources/bookmarks` with painter and licence in its CREDITS.md.
- Green: the mod has it as set here. Gold: waits to be written. Red: no picture. Empty ring: made elsewhere, nobody knows from what.
- How each is cut stands in `projects/lux_renata_bookmark_pictures.json`; where paintings lie, in `bookmark_pictures` of the project file.
- Writing makes a backup and can be undone. The game has to be closed.

Command line: `lrt pictures`, `lrt pictures paintings | add | set | right | build [--write --yes]`.

## Painting provinces

Page **Paint provinces**: the province map point for point. Right click chooses the province that takes land, with any tool.

- **Look** (V), **Brush** (B, size with [ and ]), **Fill** (F), **Cut** (C: a line across a province, the smaller side comes off),
  **Outline** (O: draw round a piece). Cut and Outline make a new barony or give the land to the chosen province. *Takes from*
  says what may be painted over; water and wasteland only if you say so. Right or middle button moves the map. Ctrl+Z, Ctrl+Y.
- A new barony needs a name; key, county, terrain and holding are filled in from the land it was cut from and can be changed.
- The list below says what is wrong: land all gone, loose pieces (**Tidy up** takes the small ones), roads whose provinces no
  longer touch, crossings drawn to land that changed hands. Roads stop the writing, because the game can crash on them; mend the
  border, or tick *Take out roads that no longer join*.
- **Photoshop**: take in a whole province map or a layer with only the changes, as PNG without smoothing. Land in a new colour
  becomes a new barony. `provinces.psd` is never changed: save your changes as a layer and lay it over the file, or the next
  picture saved from there undoes them.
- **See what it changes** lists every file with its lines, then **Write to the mod** makes a backup and writes; undo is under
  Changes to write. A repaint moves the places of buildings and armies that lost their ground. A new barony also gets its row in
  definition.csv, its title, name, province history, terrain, winter, places for everything, and its place in lists of provinces.
- Work is kept after every step (Open, What I painted last). A draft is laid on the map as it is when you open it, so it
  survives changes by others. Still, one person should paint at a time: Git cannot merge the picture.
- Not made here: new seas, lakes and wasteland, rivers, heights, roads, and taking a province out of the mod. Restart the game to
  see changes. Redraw the bookmark maps afterwards (`lrt maps` says which).

Command line: `lrt provinces` (faults of the map), `lrt provinces take <picture> [--as name]`, `name`, `layer`, `build [--write --yes]`.

## Changing the lore timeline

Page **Timeline and lore**. Click an entry to read it, **Change this entry** to change it.

- Year, title, text, regions; which entries it takes the place of; why it is set aside; what tells it in the mod. Below the text
  stand the document's own words, and **As in the document** goes back to them. For the two documents the builder guesses
  which entries an Anabasis entry changes: **That is right** makes it so, **It replaces nothing** ends the guess.
- **New entry** is for lore that stands in no document. It is a draft until you take the tick away.
- An entry of a document cannot be deleted, only set aside. What is set aside or replaced no longer counts for bookmark ideas and
  for what the mod still has to tell; the tick *Also what was set aside* shows it.
- *Told in the mod* is found by names. Take the tick from a wrong one, or add a place by name or key.
- Changes wait (drafts/lore.json) until you open **... waiting**, press **Try it on a copy** and then **Write to the timeline**. A
  backup is made; undo is under Changes to write. It writes only `tools/lore_timeline` in the workspace, never the mod, so the
  game may run. If somebody else changed the same entry meanwhile, their change stays wherever yours does not touch it.
- **Look through the mod again** finds anew what tells each entry, after work on texts or history.
- Not done here: the Word documents are never changed, nor the merged Anabasis document (`build_anabasis_timeline.py` has tables of
  its own). The texts in the game have a page of their own; **its text** beside a find leads there.

Command line: `lrt lore [words]`, `lrt lore show | set | link | unlink | new | remove | drop | build [--write --yes]`.

## Lore texts of the game

Page **Lore texts**: title lines, long histories and zone stories, peoples, bloodlines, rulers, bookmarks, introductions and guide,
gods and shrines, faiths, monuments and cities, treasures, situations, formables, loading tips. **Any other text** holds all the rest.

- Choose a text and type. Below the field it stands as the player reads it, as far as that can be known outside the game. Leave
  [...], $...$ and # marks as they are, or move them whole.
- **Those without one yet** lists the great kingdoms, empires or peoples of the chosen date that have none, the largest first. Title
  lines, long histories and peoples can be added and taken out; all others only changed, because the game would not know where to show them.
- Changes wait (drafts/texts.json) until you open **... waiting**, press **See what it changes** and then **Write to the mod**. Close the
  game first. A backup is made; undo is under Changes to write.
- The same words are changed in the tool that wrote the text, so its next run keeps yours. Where that cannot be done, a remark names
  the tool: change it there by hand.
- It warns of American spelling, links that got lost, letters no other text uses (the font may lack them) and texts longer than any of
  their kind. New links need a ck3-tiger run or a look in the game.
- English only, and only this mod: the Steam Beta and the release folder keep their texts until they are copied.

Command line: `lrt text [words]`, `lrt text kinds | show | set | missing | drop | build [--write --yes]`. Kinds stand in `lore_texts` of the
project file.

## Making a title set

Page **Make a title set**: seven steps beside the map, then the builders. Red marks show where something is still missing.

1. **Idea.** Begin empty, from a draft, from the library of historical decisions, or from a set file somebody sent.
2. **Land.** Choose a kingdom, click duchies. Shift and drag paints, a right click sets the seat.
3. to 7. Who has the right and the words for its ranks, the crown, the gift, the arms with a picture of each, the texts.
8. **Check and build** says who could restore each kingdom at the starts, then builds on two copies of the mod (one without the set,
   one with it) in two to three minutes. What differs is the set. Nothing is in the mod before **Write to the mod**, which makes a
   backup; undo is under Changes to write, and takes the workspace's tables back too.

- A set has 3 to 12 kingdoms of whole ordinary duchies, at most 12 duchies each. Fill what is missing gives plain sentences only.
- To change a set made here, open its draft, change it, build again. Taking a kingdom out of a set that is written: undo the write.
- Drafts stand in `drafts/sets`. A written set is a row in `tools/new_sets/wizard/<key>.json` beside table.py, and the usual builders
  (`tools/new_sets/run_all.sh`) read it there. Keep those rows, or the next run of the builders loses the set.
- Afterwards: one ck3-tiger run, `tools/load_order/check_early_triggers.py`, and a look in the game.

Command line: `lrt newset`, `lrt newset from <library id | file> [--as key]`, `lrt newset check <key> [--fill]`,
`lrt newset share <key> <file>`, `lrt newset build <key> [--write --yes]`.

## Making a tool
**Your own tools**, New tool: choose what to look through, add conditions, Run, Save. The file looks like this:

    { "name": "Kings who are made-up lords", "from": "titles",
      "where": [["rank", "matches", "^[keh]$"], ["holder_made_up", "is", "yes"]],
      "show": ["key", "name", "holder_name"] }

## Command line
`lrt` alone lists the commands. Most answer in JSON with `--json`; `lrt export <folder>` writes everything for sharing.

## Another mod
Copy `projects/lux_renata.json`, change the folders and the calendar offset, and start with `--project <name>`.
Mods that keep the base game's map and titles are not supported: the toolkit reads titles and map from the mod alone.

## Building
    cargo build --release
    copy target\release\lr-toolkit.exe "LR Toolkit.exe"
    copy target\release\lrt.exe lrt.exe
On Cameron's computer `.cargo/config.toml` sends the build files to `E:\Lux Renata Backup\lr_toolkit_build`, so that they do not
fill the mod folder: copy the two programs from `release` there.
Tests: `cargo test --release`. `lr-toolkit.exe --shots <folder>` takes a picture of every page; `--act "click 70 245;
shot a.png"` sends real clicks (window points, default size). Their
window opens off every monitor; `--at -2400,0` puts it where it can be watched. The hard test for writing wants a copy of
the mod: `LR_TEST_MOD=<copy> cargo test --release --test live -- --ignored`. The test of the title set wizard
(`title_set_and_back`, about four minutes) wants a copy of the workspace in `LR_TEST_WORKSPACE` too; `provinces_and_back` wants
map_data and gfx/map/map_object_data in the copy.

## How it looks

`crates/app/src/theme.rs` holds colours, fonts and ornament; its pictures are in `crates/app/assets`, cut from the mod's own art (the Twin Suns menu, the marble of the start screen).
Headings: IM Fell English SC (SIL Open Font License, text beside it in `crates/core/assets`). Text: Gitan, read from the installed game and never copied here, since it is not ours to give on; without the game Segoe UI takes its place.
Use `theme::title("...", size)` for a heading.
