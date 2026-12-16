# Lux Renata Title History Editor

A local web tool for viewing and editing the mod's title history (made 2026-11-22 from the Frankish world map).

Start it from the Claude app's browser pane (`.claude/launch.json` → `title-history-editor`), or:

    python title_history_editor/server.py 8772

and open http://localhost:8772. The first start builds a province raster cache (about 85 MB in `cache/`).

**In the mod** (`Stuff/Title History Editor`): double-click `Title History Editor.exe`. No Python is needed.

**New window: the Mod Workbench (2026-12-08).** The exe now opens a native window instead of the web page. A bar on the
left switches between workspaces: Title history, Title sets, Characters, Cultures, Faiths, Governments, Name lists,
Localization, Tiger, Events and Lore Timeline. Every edit waits in **Changes** (button on the bar) until you press **Write to the mod** and
confirm; files are backed up first and **Undo** is there too. **Ctrl+K** searches everything. **Cultures**, **Faiths**
and **Governments** are new: pick an entry, change its fields, queue the change (only entries the mod itself defines can
be edited). The window keeps its settings in `qt_state.json` and its queued changes in `qt_queue.json` beside the exe.
The previous editor is still inside for now: the **Old editor** button opens it, or start the exe with `--browser`
(browser tab) or `--old-editor --window`. The rest of this README describes the previous editor; the workbench has the
same features. No console window opens any more.
Since 2026-12-08 the editor opens in **its own window**, not a browser tab. It shows "Loading the mod..." for a few
seconds, then the editor. A small console window also opens and shows progress and errors. Close the editor window to
stop the editor. The window uses Microsoft Edge WebView2, which comes with Windows 10 and 11. If it's missing, or you
start the exe with `--browser`, the editor opens in your browser at http://localhost:8773 as before, and closing the
console window stops it. Port 8773 is the exe's own, so it can run beside a workspace editor on 8772. The window keeps
its settings (welcome screen seen, tracked characters, remembered menus) in `window_data/` beside the exe.
Use the **Folders** button if the editor can't find your CK3 game or mod
folder. Only the title-set generators (Create/regenerate) need Python and the LR workspace `tools/` folder.
The exe is rebuilt and copied in with `python tools/sync_editor_to_mod.py --write` (needs `pip install pyinstaller pywebview`).
From the workspace, `python title_history_editor/server.py --window` opens the same window.

## Map drawn by the graphics card (2026-12-15)

The map in Title history, Title sets and History timeline is now coloured by the graphics card (a shader in
`qt_map_shader.py`), so changing the date, colour mode or selection redraws it in about 1–2 ms instead of 50–90 ms.
It looks the same as before. Title sets' zone outlines are drawn through `MapView.set_overlay`, and PNG export puts
the picture together from the same image, labels and pins.

If a computer's graphics driver can't run the shader, the Workbench switches to the old way by itself (and says so in
the log). To force the old way: set `LR_NUMPY_MAP=1` (or `LR_NO_GL=1`, which also turns off OpenGL for the map).
Plan and measurements: `LR_title_history_editor_engine_plan_2026-12-15.md`.

## Guided edits (2026-12-10)

The **Guided edits** workspace (second button on the left) has step-by-step helpers. Each one ends with the same
page: a plain-words summary, the exact lines that change, then **Write to the mod** (asks once more; every file is
backed up first) and **Undo this write**. "Add to the Changes list instead" keeps the old route. The map in the middle
is for picking; its date is the date bar above it.

- **Change who holds a county**: click the county (Shift+click for several), pick the date, then a person (search) or
  a new lord (made for you from the county's culture), optionally their liege.
- **Copy, move or swap history**: pick FROM and TO (click a county, then choose it or the duchy/kingdom over it, or
  search), tick what goes across (holders, lieges, government and laws, de jure liege, everything else), an optional
  date range, then Copy / Move / Swap. Each title keeps its one history block, and a county never gets `holder = 0`
  (such lines are left out). To move a realm to a new place, Swap each old county with the new one.
- **Make a new title**: rank, set (or none), name and colour, the title above it and its land (click on the map).
  Outside a set it goes to `common/landed_titles/zz_LR_editor_titles.txt` with loc in
  `localization/english/titles/zz_LR_editor_titles_l_english.yml` and `de_jure_liege` lines from the chosen date.
- **Make a new title set**: age → set name → who may use it → top title → kingdoms and duchies (pick a
  duchy, click counties; "whole duchy" mode adds a duchy at once) → optional rank words → preview. It writes what
  tools/register_lore_sets.py writes for a set (titles, triggers, Establish decisions and effects, loc, debug
  decisions, shared hooks, Title Set Map entries, registry). The answers are kept in `set_wizard_specs/<id>.json`;
  open the set again from step 1 to change it (its own files are rewritten).
- **Title lineage**: links "A became B" in `<mod>/Stuff/title_lineage.json`, drawn as a tree; "Suggest from
  history" finds titles whose first holder held the picked title. Links found in the mod are drawn dashed
  (`guided.lineage_auto`, cached until decisions/effects/history change): formation decisions (titles in
  `has_title` / `destroy_title` → titles the decision creates by `get_title`, an "is_title_created = no" or
  "no holder" check; one level of scripted effects followed; debug ones skipped; more than 8 sources skipped),
  `OLD = x NEW = y` effect parameters (decayed → successor empires, Republic twins), and rulers who left one
  big title and began another the same year. The caption lists "Came from" / "Led to" with end/begin dates
  from history. Removing a found link saves a `kind: hide` entry; hand links win over found ones.
- **Compare titles (layers)** (read-only): click a county → every title that ever covers it, grouped by collection,
  with years (`guided.land_ever`: chains at every de jure change date + static set_de_jure_liege_title effect branches
  marked "by a decision", ~1 s, cached). "Show:" filters the list by age and set. "Land shown: at the map date" uses `guided.layer_index` (`core.set_scout`
  for every collection, ~6 s, one chain per county per set, cached per region+date) instead. Layers
  (bottom → top) each have show, colour (distinct palette), opacity and order; the map blends them over a faded base,
  outlines each, labels each, and borders follow layer combinations. Uses the new optional `map_paint(h, col, dim, gid)`
  workspace hook in `qt_ws_history.render` (edit colours in place; may return labels / outline / outline_cols).
  A set title's land is its set-scout land; other titles use de jure (or realm) at the map date.

Code: qt_ws_guided.py (UI), guided.py (ops hist_import, title_new, guided_edit), guided_sets.py (op set_wizard).

## First-run screen and search (2026-12-08)
- **First-run screen:** shown the first time the editor is opened in a browser, and whenever the game or mod folder is missing; the **Help** button brings it back. It shows:
  - the game folder, mod folder and profile in use, and how each was found;
  - the map's build progress;
  - a few tips.

  **Change folders** opens the Folders dialog.
- **Search** (header box, **Ctrl+K**): titles, characters, cultures, faiths, name lists and geographical regions, grouped by type. Arrow keys and Enter pick a result; `/api/search?q=` is `core.search_all`. What a pick does:
  - a title or character opens it;
  - a culture or faith switches to that map mode and selects its counties on the current map (Escape clears);
  - a name list opens in the Names tab;
  - a region loads as the map region.

  It replaces the old separate title and character boxes.

## Mod profiles (2026-12-08)
The editor's code is general CK3; what it assumes about one mod lives in a profile, `profiles/<id>.json`:
- the date shift and date label;
- the default and Checks dates;
- the bookmarks and the de jure eras (each `[date, name, short name]`);
- the tier names;
- the focus regions and world situations for the Region list;
- the files it writes new characters, dynasties, houses, filler lords and provinces into;
- `features`: `title_sets` (the Title sets workspace), `generators` (the title-set generators) and `frankish_regions`.

**Profiles:**
- `lux_renata.json` holds everything Lux Renata had before the split (1066 = 6066, 936/1020/1066, eras, Great kingdom/Empire, LR_editor_* files).
- `vanilla.json` is plain CK3:
  - no date shift;
  - bookmarks 867/1066/1178;
  - no eras and no title sets;
  - zz_editor_* files.

Any field a profile leaves out keeps the plain CK3 value (`title_set_app/profiles.py` DEFAULTS).

**Which profile is used:** the first of these that gives one:
1. the LR_PROFILE environment variable;
2. the profile chosen in **Folders**;
3. the first profile whose `match` words are in the mod's name (Lux Renata: "lux renata");
4. otherwise `vanilla`.

Tier names are saved per profile (Lux Renata keeps `tier_names.json`). To make a profile for another mod, copy `vanilla.json` to `profiles/<id>.json` beside the editor (or beside the exe) and change what differs.

**Limits:** the editor still reads landed titles, title history and the map only from the mod folder. It works with total conversions like Lux Renata; it doesn't yet work with mods that use the base game's titles and map.

## Tiger tab (2026-12-08)

The **Tiger** tab (beside Changes) shows the last ck3-tiger report as a list you can filter by:

- severity: errors, warnings or tips;
- kind of report;
- folder;
- text.

**Only new** shows just the reports that weren't in the run before. Each report has an ↗ button that opens the file at that line.

**Run tiger** asks you to click a second time before it starts. It won't start when:

- a run is already going;
- another ck3-tiger is running anywhere on the PC;
- the tiger exe can't be found;
- less than 8 GB of memory is free.

A run uses low priority and the normal stack size. Each run is saved to `reports/tiger_last.json`, and the run before it moves to `tiger_prev.json`. Run tiger once per change, never back to back.

## Loc tab (2026-12-08)

The **Loc** tab reads the mod's `localization/<language>/`, `localization/replace/<language>/` and `localization/<language>/replace/` in all nine languages, and checks them against the base game. The first read takes about half a minute. Base-game files that a mod file replaces by using the same path are left out.

- **Checks** (matched against the game's error.log "Duplicate localization key" lines):
  - files the game may skip (no BOM, wrong first line, or a bad file name). Empty files and comments above `l_english:` are fine;
  - **Keys defined twice in the mod** (error): a key outside replace/ that is in two files, or twice in one file;
  - **Mod keys that repeat a base-game key outside replace/** (error): the game logs these even when a replace/ copy also exists. Fix: delete the mod line if the text is the same, or move it into replace/;
  - **Keys defined twice inside replace/** (tip only): the game doesn't log these, but only one copy is used;
  - landed titles with no English name;
  - lines that aren't loc entries.
  - When two copies differ, the game shows the first one it reads, so check which text you mean to keep before deleting.
- **Languages**: for each language, the files, the mod's keys, how much of the English is covered, and how many mod keys also exist in the base game outside replace/.
- **Find a key**: search by key or text. Open a key to see its value in every language. You can edit a value and click **Queue** to add the edit to Changes, where it gets the usual preview, backup and Undo:
  - a key the mod already has is changed in place, in its own file;
  - a key only the base game has goes to `localization/replace/<language>/zz_editor_overrides_l_<language>.yml`;
  - a new key goes to `localization/<language>/zz_editor_l_<language>.yml`, which is created with a BOM.

## Events workspace (2026-12-08)

The **Events** workspace edits the mod's events and their English localization. Only events the mod itself defines are
listed (base-game events aren't).

- **List**: every event under `events/`, grouped by file, with its title (the English text of its title key), its id,
  how many of its loc keys are missing, and its file. The filter matches the title, the id or the file name. **Missing
  loc** shows only events naming loc keys that exist nowhere, in the mod or the base game. The line under the list
  counts the events shown and those with missing loc.
- **Localization**: every loc key the picked event names, in order: title, desc (including its `first_valid`,
  `random_valid` and `triggered_desc` branches), option names and custom tooltips. Each row shows the English text,
  which you can edit, and where the key lives (a link to it in Localization), or that it's in the base game or missing.
  - a key the mod already has is changed in its own file;
  - a missing key is added to the loc file the event's other keys use most, else the one the other events in its file
    use, else `localization/english/<event file>_l_english.yml`. The form names that file;
  - **Add row** adds a key the event doesn't name yet, for example a new option's name.
- **Script**: the event's whole block, editable. It can be queued only while it stays one block, `<id> = { … }`, with
  balanced braces; a message under it says why when it can't.
- **Queue all changes** queues every changed row and the script at once; **Reset all** drops the unqueued edits. Queued
  changes get the usual preview, backup and Undo in **Changes**.
- **New** and **Copy** make an event (id `namespace.0001`). A new event gets a working skeleton (a character event with
  a title, a desc and one option), and its keys show as missing until you fill them in; the English title you type goes
  in as its `.t` key. **Copy** copies the picked event under the new id. If the file doesn't declare the namespace yet,
  `namespace = <name>` is added to it.

## Lore Timeline (2026-12-09)

The **Lore Timeline** workspace shows where the written lore (the Katabasis and the Anabasis) lives in the game. It is
read-only. Its data, `lore_timeline.json`, is written by `python tools/lore_timeline/build_lore_timeline.py` (about 20
seconds), which also writes the page `LR_lore_timeline.html`. Both are copied beside the exe when it is shipped. The tab
reads the newest copy it finds, so after rerunning the generator press **Reload**. The format is in
`tools/lore_timeline/SCHEMA.md`.

- **Header**: counts (entries, told in game, untold, tags, off timeline), **Reload**, **Open JSON**, **Open HTML page**
  and **Off timeline**.
- **Filters**:
  - search across titles, summaries, tag keys and the names that linked a tag (all words must match);
  - Region, Era and Source (Katabasis / Anabasis);
  - told and untold: entries with an in-game home, or none yet;
  - one coloured chip per tag type, with **All** and **None**. An entry shows if it has a tag of a chip that is on.
    Bloodlines (trait tags with a `bloodline_*` key) have their own **Bloodline** chip. **Legend** tags are legend
    seeds (`common/legends/`) whose legend text matches the entry; the key is the seed's name, such as `yazdagird_iii`.
- **Timeline strip**: era bands with a dot per entry, coloured by its first tag. The mouse wheel zooms, dragging pans,
  a double-click fits everything, and clicking a dot selects the entry.
- **List and details**: the list sorts by real year (BCE first). The details show the summary (marked when it is only an
  excerpt from the document), the source and section, links between an Anabasis entry and the Katabasis entry it changes,
  and each tag with how it was linked (shared names, title holder that year, born or died that year, or set by hand) and
  its loc keys.
- **Clicking a tag**:
  - events, loc keys, titles, characters, faiths and religions open in their own workspaces;
  - decisions, bloodlines and other traits, buildings, artifacts and great projects open their file at the definition;
  - battlefields open the points-of-interest file at the line naming the battle;
  - legends open their seed in `common/legends/legend_seeds/` at its definition;
  - a tag with no file opens its loc key (for example bookmark texts).
- **Off timeline**: in-game lore texts that name a battle, a year or a dynasty but match no timeline entry. Pick one to
  read it, or open it in Localization.

Back and forward work across selected entries.

## Main menu
Two workspaces over the same map, picked under the title (remembered, and kept in the address as `ws=`):
- **Title history**: colour by realms/lieges/rulers/holders/de jure/notes; tabs Title, Changes, Legend, Notes.
- **Title sets**: the map shows a title set (set, age, title group filter, tier pickers); tabs Title, Scout, Create, Sets, Changes, Notes.
A link with `mode=set` opens Title sets; switching back to Title history returns to the last history colour mode.

## Viewing
- **Region** (default: the whole map): the Frankish world, the Roman World and the Hellenistic World (whole, or one sub-region; read from the sub_regions of the LR_roman_world and LR_hellenistic_world situations, see `WORLD_SITUATIONS` in core.py), the whole map (at reduced detail), or any empire (h_) or great kingdom (e_) de jure in 1066. Neighbours of the region are shown dimmed. A title outside the region offers "open a region around it". The **Geographical region** box picks any of the mod's geographical regions (map_data/geographical_regions, about 1080 with counties): click it for the list grouped by file, or type to filter by name or file; Enter takes the first match. Several can be joined in the address bar: `#region=geo:a+b`.
- **Date**: slider, year/month/day, era and bookmark chips; the arrow keys step a year (Shift: ten). LR years: 1066 = 6066.
- **Colour by**: realms (top liege), lieges, rulers (holder's highest title), holders (dead/unborn/unknown holders hatched red), de jure duchy/kingdom/great kingdom/empire.
- **Selecting on the map**: click a county to select it (the rest of the map is greyed out), shift-click to pick several, and **right-click** anywhere on the map to clear the selection so nothing is greyed (12-09). When another workspace (Characters, Cultures, Faiths, Governments…) colours the map, right-click switches off its greying instead and leaves its entry open; picking another entry or clicking the map brings the greying back. Esc clears a shift-selection.
- **Title panel**: holder, other titles, de facto and de jure chains, province culture/faith, the history block's file and line, and the full dated history. Click a date to jump to it.

## Tier names
The words for each tier (Lux Renata: e_ = great kingdom, h_ = empire) are set in the **Tier names** dialog and saved to `tier_names.json` (only differences from the defaults). They change this editor's labels only, so a shared copy can use other words.

## Title set scout
Colour by **Title set** and pick a set (the sets of the workbench model, from `LR_title_set_*_title_trigger`). The set's layout is read from history `de_jure_liege` entries and static `title:X = { set_de_jure_liege_title = title:Y }` effects; a county with no set edge climbs through effect moves and its de jure liege at the map date (so the German regna over Frankish missatica are found). The map shows the set's kingdom-tier titles; the Legend tab reports:
- counties in the set, those that **stop short** of its top tier (orange hatching), and those reached **only through the top title** (grey: outside the set's own layout);
- **holes**: counties outside the set whose border is at least half with set counties (red hatching), each a link;
- set titles with **two different set lieges**, **never placed under anything**, **nothing ever placed under them**, or a top title **attached only by decision**.

Moves made by loops or saved scopes are not seen.

**Adding a county to the set.** Each hole (and any county outside the set, in the Title tab while scouting) has **Add → <set title> like <neighbour>** buttons, one per set title among its in-set neighbours. The change is queued like any other and previewed as a diff:
- history-based sets (Roman, Hellenistic, Themes): the neighbour's set `de_jure_liege` entry is copied, plus the neighbour's next entry when the county would otherwise stay in the layout;
- effect-based sets: a line is added after each of the neighbour's `set_de_jure_liege_title` lines, marked `# LR <date>: like <neighbour> (title history editor)`;
- sets that move whole duchies (e.g. Punic: `title:d_alger = { set_de_jure_liege_title = title:k_mauretania }`): by default only the county goes **into the neighbour's duchy** (`title:c_yalala = { set_de_jure_liege_title = title:d_alger }`, added after that duchy's move), as Lux Renata puts counties into duchies. The smaller **whole <duchy>** button instead moves the county's whole 1066 duchy the same way as the neighbour's (the preview lists every county that comes along). Multi-line placement blocks are handled;
- the Frankish, German and missatica sets: the county's whole 1066 duchy is added to the neighbour's regnum and missaticum in `tools/register_frankish_sets.py`, `tools/german_set_map.py` and the counties json, then the generator is rerun on write (its outputs are backed up first).

## Title collections and the Sets tab
**Words (12-10, Cameron): Age → Title group → Set → Reform.** An **age** (registry `eras`) is when a layout belongs and has a **base** collection. A **title group** (registry `groups`) is one tradition and all its sets across ages: Roman, Hellenistic, Persian, Egyptian, Hebrew, Frankish, Celtic, Caliphal, Punic, Gothic, Norse, Slavic. Every set is in one, even when it is alone. A **set** is a title set; history layers belong to no title group. A **reform** is a collection with `reform_of` (and `reform_kind`: consolidation, expansion, founding, merge): a later change the player makes inside that set, listed under it (Epikrateiai, Graeco-India, Hellenic China, Hellenistic dreams, Magisteria militum, Roman dreams). Families and the Roman lineage were retired the same day; collections marked `whole` (Roman, Hellenistic) are a group's full view. Mod triggers: `LR_title_age_*`, `LR_title_group_<group>_trigger`, `LR_title_reform_<id>_trigger`; key-based, so a destroyed or land-less title still counts.

Every title-set menu (the scout's set picker, the Create tab, the overlay) lists **collections**, grouped by **age** with each age's base collection first (★):
- the mod's title sets (Hellenistic, Roman, Hebrew, Persian, Brythonic, Galatian, Punic, Themes, Frankish, German, missatica);
- the history layers (each layer's own `LR_is_<layer>_title_trigger`, without the title sets of its age; until 12-10 the mod's `LR_title_group_*` lists, which also swallowed the sets): **base list**, **bronze**, **classical**, **medieval** and **warlord**. Scouting one reads its history, so use the scout's **go to <era date>** button;
- **layers** of a set by key prefix: Roman provinciae (`k_provincia_*`, 4974) and Roman dioceses (`d_roman_province_*`, `k_diocese_*`, `e_praetorian_*`, 5286).

In front of the set picker, the **age** menu (All ages, Base, Bronze Age … Warlord, No age) narrows the set menu to one age and scouts that age's base set. Beside the set picker, a **filter** narrows it further to one title group; reforms are listed indented under their set, with their kind. Both are remembered per browser.

**Checks** (Legend tab): **Base set at 100.1.1** lists every county on the map whose de jure duchy, or a title above it, is not a base-list title at 100.1.1 (the Primordial era, from 100.1.1 so characters can have a sensible age; the slider starts at 100). Landless county titles (no province, e.g. the merchant families) are counted, not checked.

The **Sets** tab edits the classification in `title_set_registry.json`: ages (name, date, base), title groups, and each collection's age, title group, “reform of” and reform kind; new collections (a set or history group, optionally narrowed by key prefixes) can be added. **Queue save** goes through Changes and writes:
- `title_set_registry.json`;
- `common/scripted_triggers/LR_title_classification_triggers.txt` (generated): `LR_title_age_<age>_trigger`, `LR_title_family_<family>_trigger` (renamed 12-10 from LR_title_era_* / LR_title_set_group_*; nothing else in the mod used them), `LR_title_lineage_<lineage>_trigger` and `..._stage_<n>_trigger`, built from the set and group triggers (title scope);
- the "Title classification" table in `LR_title_set_rules.md` (between generated markers).

**Zones.** Each collection can have a **homeland**, a **height of power** and **hypothetical** lands (lands it never held), each a list of geographical regions (Sets tab → a collection's Zones). They are generated as province-scope triggers `LR_title_zone_<collection>_<homeland|height|hypothetical>_trigger`, listed in the rules doc, and outlined when scouting the collection (gold homeland, white height, violet hypothetical; a checkbox in the scout report turns them off). A collection can also be narrowed to the titles **under** given top titles (at its era date) and marked **future** (no titles yet).

The **Hellenistic** group (since 2026-11-22): **Alexander's Empire** (under `h_hellenistic_empire`, the Hellenistic era's prime), **Graeco-India** (under `h_greek_india`) and **Hellenic China** (future). Their zones are first drafts; the game's single Hellenistic title set is unchanged.

Note (12-10): the hand-written `LR_title_group_*` triggers were folded into the generated ages. `LR_title_group_triggers.txt` left the mod (copy in `backups/fold_title_group_20261210/`); nothing in the mod used them except the classification file. History layers are `LR_is_<layer>_title_trigger`, ages `LR_title_age_*`, title groups `LR_title_group_*` (new meaning since 12-10: every set of one tradition). The set wizard no longer hooks a group file: the registry entry regenerates the age trigger. The older one-off `tools/register_*_set.py` scripts still try to hook `LR_title_group_triggers.txt`; don't rerun them as they are.

## New title set (Sets tab, 2026-11-24)
**New title set** at the top of the Sets tab makes the skeleton of a new set in the mod in one queued change (preview, backup, undo like any other):
- `common/scripted_triggers/LR_title_set_<id>_triggers.txt` (new): `_title_trigger` (its titles), `_native_trigger` (who may use it: anyone, or heritages / cultures / faiths / religions, checked against the mod and the game), `_outsider_trigger`, and `_unlocked_trigger` when an unlock global variable is given;
- a line in `LR_is_set_title_trigger` and a `trigger_if` in `LR_may_use_title_set_trigger` (`LR_title_set_triggers.txt`), and a creation gate in `LR_title_creation_rules_trigger` (native, plus unlocked);
- `localization/english/titles/LR_<id>_title_set_l_english.yml` (new): the gate tooltip and the top title's name;
- the top title: a new hegemony/empire/kingdom/duchy in `common/landed_titles/02_LR_<id>_title_set.txt` (new; same gate in `can_create`), or existing titles named as the set's top;
- the registry entry (age, title group (or a new title group), administrative = no dynasty-named realms; `tools/title_types_from_registry.py` reads the `admin` flag) and the regenerated classification triggers; the type generators then run as after any registry save.

The entry also records the set's **layout**, which the Create tab uses to place the first titles under the top title (later titles copy a sibling as usual):
- **switchable effect** (default): `LR_title_set_<id>_layout_effect` in `common/scripted_effects/LR_title_set_<id>_layout_effects.txt`, written with the first title; nothing calls it until a decision or event does (like the Pontic layout);
- **history at a date**: de jure entries at that date (new titles go into the parent's history file, else `history/titles/Age 1 De Jure Base List/LR_title_set_<id>_dejure.txt`). At the era's own date this replaces the era's prime layout for those counties.

A new set is not on the Title Set Map: add it to `tools/gen_title_set_map.py` (which now prints a note and treats its titles as foreign instead of failing), the situation, the GUI legend and `gen_title_set_preview.py`.

## Create tab: new titles for a set
Make a new duchy, kingdom or empire inside a title set (not the Frankish/German/missatica sets, which `tools/register_frankish_sets.py` builds). Pick the set, the tier, a sibling to copy (**Like**), the parent (**Under**), the name, adjective, key (prefilled from the set's prefix, e.g. `d_medinah_`), colour and capital, and the titles that go in: shift-click counties and press **Use the map selection** (for a kingdom or empire, while scouting the set, their set duchies or kingdoms are taken), or type keys. Each hole row in the scout also has **new duchy…**, which opens the tab with that county and the neighbouring set duchy as the sibling.

**Overlay to draw by** (bottom of the Create tab): draws another layer's borders in yellow and its names in italic yellow over the map, at the map date: another title set at any tier, the de jure duchies/kingdoms/empires/hegemonies, or realms. It stays on in other tabs; the chip on the map shows it and × turns it off.

Queued like any change; the preview shows every file. Writing:
- adds the landed_titles block: a copy of the sibling's (with the set's creation gate), or, for a set with no titles of that tier (Punic duchies), a gate built from `LR_title_set_<set>_native_trigger` / `_creation_tooltip`, next to the parent;
- lists the title wherever the sibling is listed (list-like triggers with 5+ `this = title:` lines, Themes-style variables); without a sibling, in `LR_title_set_<set>_title_trigger`;
- adds name and adjective loc next to the sibling's (or the parent's);
- places it under the parent the way the sibling is placed: history entries at the set's dates (a new block next to the sibling's) and/or a line after the sibling's placement in each layout effect;
- moves the chosen titles in: their placement lines get the new parent, or new lines are added; history entries at the set's dates point to it;
- then reruns `tools/gen_title_set_map.py` and `tools/gen_title_set_preview.py` (their outputs are backed up; Undo restores them too).

## Holders over time and characters
- Every title's panel has **Holders over time**: each tenure (from its holder entry to the next), the holder's name and id, life dates and age at the start, a timeline bar (the map date marked), and flags: unknown character, not born yet, already dead, dies before the next holder entry (the game then passes the title by succession), a child holder. Unheld gaps (holder = 0) show hatched. Click a date to go there, a holder to open them.
- Clicking a holder, or finding a character id, opens the **character view**: born, died, dynasty, culture, faith, where they are defined (↗ opens the file), and **every title they hold anywhere in history** with tenure dates and the same flags; titles held at the map date are highlighted.
- **Track on the map** adds a character to the tracked list at the top of the Title tab; while the map date moves, their land (titles they hold and their realms) is outlined in their colour. Kept per browser.

## Notes and pins
Leave notes on any title, counties included: **note**, **idea**, **reminder**, **link** or **to do**. The Title panel has a Notes card (add, edit, mark done, pin, delete; text with a URL becomes a Link note). Links open in your normal browser. Pinned notes show on the map as coloured markers (on the county, or a higher title's capital); hover for the text, click to open the title; the 📌 button in the map controls shows or hides pins. Colour by **Notes** paints each county by its most pressing open note (reminder, to do, idea, link, note), paler where the note is on a title above it (its de jure duchy/kingdom/empire/hegemony or realm); hover shows the note. The **Notes** tab lists every note with search and filters (kind, open/done, tier). Notes are saved at once in `notes.json` (editor data, not the mod).

## Buttons and tools
- **Title set by tier**: in Title set mode, the tier buttons under the set picker colour the map by the set's duchy, kingdom, great kingdom... layer (a chain without that tier shows its nearest lower title).
- **◀ change / change ▶** (by the date): jump to the selected title's previous or next history entry.
- **Reload mod**: re-read the mod after editing files outside the editor.
- **Fill impassable**: colours all impassable terrain with a slightly darker shade of the nearest county (huge empty areas such as north Asia show long bands from the nearest borders). **Edge tint** instead tints only a band about a county wide next to counties, like the game. One or the other; press the active one again to turn it off.
- **↗** next to a history entry, a block, the landed definition or an effect line opens that file at that line in VS Code (Notepad++ if VS Code is missing). **⧉** copies a key to the Windows clipboard.
- **Undo last write** (Changes tab): puts every file of the editor's newest write back from its backup (generator output too; a file the write created is deleted). It refuses if a file changed since, keeps the undone version in `backups/`, and can be repeated for older writes. Only writes made after 2026-11-22 09:30 carry undo data.
- **Export** (Legend tab): the map view as PNG and every county of the region as CSV (holder, ruler, liege, realm, de jure chain, colour group, and the set columns while scouting), saved in `exports/`.
- The editor never uses browser popups (the app's browser pane blocks them): confirmations are in-page buttons, and the change queue is kept across reloads.

## Editing
1. Pick a title (click the map, a chain link, or search). Shift-click counties for a group edit; Esc clears.
2. Under "Change", pick a date, field (holder, liege, de jure liege) and value, and queue it. × in the history queues a removal.
3. **New filler holder** (counties): makes a character in `history/characters/LR_editor_filler_lords.txt`, with culture and faith from the county capital's province history at that date, a name from the culture's name list, random education/personality traits, born 22–42 years before the date.
4. **Changes** tab → Preview the diff → Write to the mod. Then run tiger from the same tab.

Write rules: entries go into the title's existing block (before the "# from" comment of the next later entry); a title with two blocks is refused; a title without a block gets one in the Age 1 file of its duchy's counties (counties) or its ruler's file (higher titles); `holder = 0` on a county is refused; liege titles without a holder and holder = 0 on a title others still name as liege are warned about. Each file keeps its BOM and CRLF state. Every written file is first copied to `backups/<time>/`, and every write is logged in `edit_log.jsonl`.

## Files
- `core.py`: model on top of `title_set_app/model.py` (characters, provinces, region rasters, state at a date, edit plans and writes).
- `server.py`: JSON API and the page.
- `index.html`: the editor.

## Characters workspace (2026-11-22)
The third workspace, **Characters** (`ws=chars`, the address keeps `char=<id>`), edits `history/characters` through the same Changes queue: diff preview, backup, undo.
- **Search** by name or id. Holders anywhere in the editor have an **Edit character** button.
- **Edit**: name, female, dynasty, house, culture, faith or rite (the `rite`/`faith` key is kept), father, mother, nickname, the skills, sexuality, no-random-traits, traits, birth, death and death reason, and the marriages written in this block (`add_spouse` / `add_matrilineal_spouse` with dates). Only changed fields are written, in place. Lines the editor doesn't know (effects, dna, portrait overrides) are listed and left exactly as they are.
- **Family**: father, mother, spouses (also those written in the spouse's block), children, and a two-generation tree up and down. **Add a child** opens a new character with the parent, dynasty, culture and faith filled in.
- **New character**: the id is suggested from the name and birth year. The file is suggested in this order: a parent's file, else where most of the dynasty is, else where most of the culture is, else `history/characters/LR_editor_characters.txt`. Any character file can be picked instead.
- **New dynasty or house**: written to `common/dynasties/LR_editor_dynasties.txt` or `common/dynasty_houses/LR_editor_houses.txt`, with the name in `localization/english/dynasties/LR_editor_dynasties_l_english.yml`, and optionally a placeholder coat of arms in `common/coat_of_arms/coat_of_arms/LR_editor_COAs.txt`.
- **Checks in the preview**: unknown father, mother, spouse, dynasty or house (error); unknown culture, faith, rite, trait or nickname (warning); dates; dying before birth; a parent born after the child. A character created in the queue can be given titles in the same queue.
Code: `chars_edit.py` (reading, checks, block edits; ops `char_edit`, `char_create`, `dyn_create`, dispatched from `core.plan`). API: `/api/charfull`, `/api/charlists`, `/api/charfile`, `/api/dynasties`.

### Portraits (2026-11-22)
The Character tab shows **real game portraits** only:
- **Assigned:** `title_history_editor/portraits/<id>.png`, made with **Assign from a game screenshot**. It lists the newest images in `Documents/Paradox Interactive/Crusader Kings III/screenshots` and `screenshots/barbershop` (in game: the Barbershop's portrait save, or F12). Pick one, drag a crop, and save. **Remove** moves the file to `backups/portraits`.
- **Bookmark:** the bookmark-screen portrait of every bookmark that names the character as `history_id`, including commented-out bookmarks. The framework's bm_lr_* portraits are still placeholders.

Nothing is written to the mod. Code: `portraits.py`. API: `/api/portrait`, `/api/portrait/img`, `/api/shots`, `/api/shot`, `/api/shotsize`, and POST `/api/portrait/save` and `/api/portrait/remove`.

## Command line, freshness and parse problems (2026-11-24)

**Command line** (`python title_history_editor/core.py …`):
- **`regen`** runs, in order: title types (`tools/title_types_from_registry.py --write`), own-name triggers, the classification triggers with the rules doc table, then the three Title Set Map tools. It stops at the first failure. Run it after any set generator instead of the old hand-written chain.
- **`history-set TITLE DATE FIELD VALUE [--file history/titles/…]`** writes one dated `holder` / `liege` / `de_jure_liege` entry through `plan()` / `apply()`, so it gets a backup and an undo entry. If the value is already set, nothing is written.
- **`check`** lists brace problems and duplicate title definitions. It exits with 1 if there are parse problems.

**Freshness:**
- `core.THROTTLE` is 0 in scripts: `model()` and `chars()` re-check the files on every call, so a script that writes landed titles and then plans history sees them.
- `server.py` sets it to 3 seconds.
- `plan()` checks once at its start and then reuses that model for the whole plan (`_pinned`), so a long plan stays fast.
- `invalidate()` forces the next call to re-check.

**Parse problems:**
- `pdx.parse(text, errors)` now records stray `}`, unclosed blocks and a key with no value at the end of a file. The parse itself stays as tolerant as before.
- The model keeps them in `parse_errors` (landed titles, title history, scripted triggers) instead of dropping unparseable files.
- Shown by `core.parse_errors()`, `/api/health` and a warning on page load and after **Reload mod**, with an Open button.

**New titles' history file:** `choose_file()` now also uses the liege being set (for example `de_jure_liege = k_diocese_syria`). Failing that, it uses the file where titles with the same key prefix live (`d_roman_province_*`, then `d_roman_*`).

**Restart needed:** a running editor keeps the old code until it is restarted.

## What if (Title history workspace, 2026-11-24)
The **What if** tab applies layouts on top of the history at the map date, as if their decisions had been taken.
- **What a layout is:** every fixed `title:X = { set_de_jure_liege_title = title:Y }` inside one scripted effect or one decision (`core.effect_layouts()`, about 640 of them).
- **What is ignored:** conditions, and moves through saved scopes, scope chains (`title:x.de_jure_liege`) or `$PARAMETERS$`.
- **Choosing layouts:** search by name or file, then **Apply**. You can apply several; where two move the same title, the later one wins.
- **The map:** the de jure colour modes follow the result. Counties whose de jure duchy, kingdom, great kingdom or empire changes are hatched **blue**. Counties moved by two chosen layouts to different lieges are hatched **magenta**, and the tab lists those conflicts with links.
- **Mode switch:** "Colour by de jure kingdoms" switches the colour mode when another is on.
- **Nothing is written:** it is a view only.
- **API:** `/api/whatif?q=` (search) and `/api/state?...&whatif=id1,id2`.
- **In scripts:** `core.region_state(rid, date, whatif=[...])` returns the arrays, a `wi` flag per county (0 unchanged, 1 changed, 2 conflict) and a `whatif` summary.

## Checks tab (both workspaces, 2026-11-24)
**Run checks at <map date>** runs these mod-wide checks (`core.run_checks(date)`, `/api/checks?date=`):

| Check | Finds |
|---|---|
| Brace problems | Stray or missing braces |
| Titles defined twice | The same title key defined more than once |
| Set titles without a name | Set titles with no localisation |
| Set titles without a title type | Set titles with no `type =` line (fix with `core.py regen`) |
| De jure loops | Loops at the map date |
| Landed counties with holder = 0 | Only counties with a real barony; landless merchant and `nf_` counties are skipped |
| Titles moved twice in one layout | Two moves that can run on the same pass; moves in different branches of one if/else chain or random_list are skipped (`exclusive_paths`) |
| Unknown titles in layouts | Layouts that name a title not in landed titles |

- Each finding has an open-file button and a title link.
- Holes in title sets are still found by the set scout (Title sets → Scout).

## Speed in scripts (2026-11-24)
`@pinned` (on region_state, set_scout, title_detail, run_checks, base_check, characters_holding) checks the files once at the start and reuses that model for the whole call, as `plan()` does. With `THROTTLE = 0` a whole-map state took over three minutes; it now takes about 6 seconds, or under a second once the model is loaded.

`.claude/launch.json` has **title-history-editor-test** (port 8774) for trying changes beside a running editor on 8772.

## Province history (2026-12-05)
`provinces_edit.py` reads every `history/provinces` block (11,351 provinces): undated fields, dated entries, and the state at a date (culture, `rite`, holding, province_size). It refreshes when a province file changes.
- **Map modes** Culture, Faith and Holding (Title history and Characters workspaces) colour each county by its capital province at the map date; colours come from the culture / rite / faith definitions (named colours included), holdings use a fixed palette. `region_state` returns `culture`, `faith`, `holding` arrays and `pcol`.
- **Province history card** in the Title panel of a county: each barony (capital first) with its state, undated fields and dated entries (districts, buildings and effects shown, not edited), × to queue a removal, and a "Change a province" form (date, or *undated* for the top of the block).
- **Ops** `prov_set` / `prov_remove` `{province, date | 'base', field, value}` go through `core.plan` (diff, backup, undo). One block per province (two blocks are refused); a province with no block gets one in `history/provinces/zz_LR_missing_provinces.txt`; unknown province ids are refused; unknown cultures/rites/holdings and `holding = none` on a county capital warn.
- GET `/api/province?county=&date=`, `/api/provoptions`. Tiger's report filter now lists `history/provinces` too.
- Vanilla game folder: `title_set_app/model.py` `_find_game()` (2026-12-05): `CK3_GAME`, then the Steam folders on each drive, then Steam's libraryfolders.vdf. The game is on `D:/SteamLibrary`; the old fixed C: path loaded no vanilla files (1,568 titles had no name, 10 of 68 heritages). `core.VANILLA` and `chars_edit.GAME` use it.

## Name lists (2026-12-08)

`namelists.py`, read-only. The **Names** tab (Title history and Characters workspaces) has four views:

- **Checks**:
  - cultures using a missing name list, or none;
  - name lists defined twice (files load in file-name order, base game and mod mixed, and the last one wins);
  - lists missing male or female names;
  - names listed twice in one list;
  - names that are both male and female;
  - dynasty names with no localisation;
  - unused lists;
  - near-copies: a pair sharing 80% or more of its first names and 60% or more of its dynasty names, with at least one list in LR's own files (base-game pairs aren't checked; changed 12-08);
  - cultures still loaded from base-game files (`replace_path = common/culture` doesn't reach subfolders);
  - history characters whose name isn't in their culture's lists.
- **Lists**: every list, with its counts and cultures. Click one to see its names:
  - red: listed twice;
  - amber: both genders;
  - a number: history characters with that name;
  - hover: the other lists that have it.
- **Cultures**: each culture with its heritage and lists.
- **Find a name**: every list and culture that has a name.

The **Name list** map mode colours counties by the first name list of the capital province's culture.

API: `/api/namelists`, `/api/namelist?key=`, `/api/namesearch?q=`.

The **Hide map / Show map** button next to Tier names hides the map so the side pane uses the full width. It is remembered across reloads and never changes by itself. Name list labels on the map and in the legend drop the `name_list_` prefix.

Duplicate names (12-08): `tools/name_lists/dedupe_name_lists.py` removes repeated entries inside one group of LR's own name list files and keeps the first. Run it without arguments for a dry run, or with `--write` to write. The check counts dynasty names as repeats only when the whole entry matches, so "dynn_Leon" and { "dynnp_de" "dynn_Leon" } are different names.
Both-gender names (12-08): `tools/name_lists/fix_both_gender.py` holds a KEEP table of (list, name) and the gender each name stays in, and removes the name from the other gender's list. Names not in the table stay in both lists.
Character names into lists (12-08): `tools/name_lists/add_char_names.py` adds the name of each history character that's missing from its culture's first name list to that list's male or female group. Each addition is marked with a comment, and in weighted groups the names go into the lowest positive weight. It only changes lists in LR's own files and skips generated keys like Gong_9F94 and names already listed for the other gender. Run it without arguments for a dry run, or with `--write` to write.
