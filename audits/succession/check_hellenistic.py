"""Run from the LR root. Static wiring tests complement audit.py and CK3-Tiger."""
from pathlib import Path
import re

def read(path):
    return Path(path).read_text(encoding="utf-8-sig")

def common(directory):
    return read(f"common/{directory}/LR_basileia.txt")

files = [*Path("common").rglob("LR_basileia.txt"), Path("gui/LR_basileia.gui"),
         Path("events/LR/hellenistic/LR_basileia_events.txt")]
for path in files:
    depth = 0
    for line in read(path).splitlines():
        line = re.sub(r'"[^"]*"', '', line).split('#')[0]
        depth += line.count('{') - line.count('}')
        assert depth >= 0, path
    assert depth == 0, path

titles = re.findall(r"(?m)^(d_lr_\w+) = \{", common("landed_titles"))
assert len(set(titles)) == len(titles) == 19
effects = common("scripted_effects")
triggers = common("scripted_triggers")
laws = common("laws")
loc = read("localization/english/hellenistic/LR_basileia_l_english.yml")
lease = read("common/on_action/LR_roman_military_leases.txt")
decisions = common("decisions/Lux Renata/00_Culture/Hellenistic")
for title in titles:
    block = common("landed_titles").split(title + " = {", 1)[1].split("\n}")[0]
    assert "landless = yes" in block and "allow_domicile = no" in block
    assert "this = title:" + title + "\n" in triggers
    assert f"title:{title} = {{ LR_roman_command_garrison_effect" in effects
    assert f"title:{title} = {{ LR_maintain_military_lease_effect" in lease
    assert f" {title}:" in loc
    if "strategia_" in title:
        assert f"title:{title} = {{ LR_b_inspect_post_effect" in common("on_action")
        assert f"title:{title} = {{ save_scope_as = lr_command" in effects
    else:
        assert f"TITLE = {title} LAW = LR_strategos_succession_law" in decisions

assert "exclude_rulers = yes" in laws
assert "LR_royal_command_title_trigger = yes" in read("common/scripted_triggers/LR_roman_dux_triggers.txt")
assert "LAW = LR_strategos_succession_law" in read("common/on_action/LR_roman_dux_on_actions.txt")
assert "LR_basileia_regency_trigger = no" in read("common/scripted_triggers/LR_kosmokratoria_triggers.txt")
gain = read("common/scripted_effects/LR/LR_kosmokratoria_effects.txt")
assert "LR_kosmokratoria_open_trigger = yes" in gain
assert "LR_universal_governments_open_trigger" not in gain
groups = re.findall(r"(?m)^(LR_b_\w+) = \{", common("law_groups"))
assert len(groups) == 6
for g in groups:
    assert laws.count("law_group_type = " + g + "\n") == 4
    for i in range(4):
        assert f" {g}_{i}:" in loc
        assert f" {g}_{i}_effects:" in loc
offices = common("court_positions/types") + read("common/court_positions/types/LR_kosmokratoria_court_positions.txt")
keys = re.findall(r"(?m)^(LR_\w+_court_position) = \{", offices)
assert len(set(keys)) == 11
for office in keys:
    assert "has_court_position = " + office in read("common/scripted_triggers/LR_kosmokratoria_triggers.txt")

ui = read("gui/LR_basileia.gui")
for name in ("household", "friends", "provinces", "army", "succession"):
    assert "GetList( 'LR_b_" + name + "' )" in ui
    assert "name = LR_b_" + name + " target" in common("scripted_guis") + effects
for interaction in re.findall(r"OpenPlayerInteraction\( '(\w+)'", ui):
    assert interaction + " = {" in common("character_interactions")
assert "LR_basileia_window = {}" in read("gui/hud.gui")
assert "LR_b_ledger" in read("gui/window_character.gui")
print("Passed: 19 command titles, 11 Philoi offices, 24 policy levels, 5 ledger tabs and release wiring.")


