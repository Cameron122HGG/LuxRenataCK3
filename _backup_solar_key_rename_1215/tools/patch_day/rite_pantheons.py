"""Rite pantheons for the Patron Gods tab (Lux Renata Dev), 2026-11-24.

Model (agreed with the user 2026-11-24):
  - The faith's pantheon (lux_doctrine_pantheon_<family>, on the religion) gives the PRIMARY gods,
    shared by every rite of the faith.
  - Each rite has its own RITE gods. They are gated by a doctrine in a separate group,
    lux_rite_pantheon (doctrine_lock = rite), so it never replaces the faith's pantheon doctrine.
    (Rites cannot have their own holy sites, which is why many old faiths became rites; the rite
    gods are what sets a rite apart.)
  - Where a rite is named after a faith god, that god MOVES from the faith list to the rite
    (its key, modifier and icon stay the same, so existing choices keep working).
    Every rite shows two rite gods: the moved god + one new, or two new. Mari keeps its seven.
  - The tab shows faith gods + the player's own rite gods (rite gods only when viewing your own faith).

Steps (each skips itself when done, so the script is safe to re-run):
  doctrine group, rite doctrines + loc, rite doctrines on the rites, Mari moved to the new group
  (and the Finno-Ugric NAND removed), GUI faith blocks (moved gods out, new faith gods in),
  GUI rite blocks, modifier list trigger, modifiers, icon innovations, names, GUI loc, modifier loc.
Then run patron_god_switch.py so choosing the new gods works.

Usage: python rite_pantheons.py            (all)
       python rite_pantheons.py --check    (only print what would change)
"""
import re
import shutil
import sys
from pathlib import Path

MOD = Path.home() / "Documents/Paradox Interactive/Crusader Kings III/mod/Lux Renata Dev"
BACKUP = Path(r"E:\Lux Renata Backup\patron_rite_pantheons_hyperion_backup_2026-12-15")  # 2026-12-15 Hyperion rite; was pass6_backup_2026-11-24  # pass 6 (Islamic/Jewish/Gnostic/Sinitic rites); earlier: ..._backup_, ..._pass2_, _pass3_, _pass5_backup_2026-11-24
COMMENT = " # PLACEHOLDER: descriptions written by Claude on 2026-11-24. Replace them with the team's own text."
CHECK = "--check" in sys.argv

# ---------------------------------------------------------------- data
# A god: (name, description, modifier body). The icon comes from the rite (or the faith extra's icon).
def g(name, desc, *mods):
    return (name, desc, "\n\t".join(mods))

# New gods shared by the whole faith: (icon, first deity number, gods). The number is fixed, after the
# family's original gods, so moved gods never shift it.
FAITH_EXTRAS = {
    "slavic": ("slavic_pagan", 8, [
        g("Stribog", "Grandfather of the winds, who sends the gales over steppe and river. Boats and riders blessed by him travel fast and far.",
          "icon = martial_positive", "naval_movement_speed_mult = 0.2", "character_travel_speed_mult = 0.15"),
        g("Jarilo", "The young god of spring and of the green shoots, who returns each year from the land of the dead. Under his care the fields and the family grow.",
          "icon = economy_positive", "fertility = 0.2", "domain_tax_mult = 0.05"),
        g("Morana", "Lady of winter and of death, whose straw effigy is drowned each spring. Those who honour her do not fear the cold or the grave.",
          "icon = dread_positive", "dread_baseline_add = 10", "winter_advantage = 3"),
    ]),
    "kemetic": ("kemetic_amun", 8, [
        g("Hathor", "The Golden One, lady of music, love and joy, who nursed the young Horus. Courts that honour her are merry and generous.",
          "icon = diplomacy_positive", "diplomacy = 2", "attraction_opinion = 10"),
    ]),
}

# family of each faith pantheon: the GUI block's parameter is <family>_patrons
# rite -> (family, icon, moved faith-god keys, new gods, display name for the doctrine)
RITES = {
    # --- Slavic (faith slavic_pagan)
    "rod": ("slavic", "slavic_rod", ["patron_god_slavic_deity_07"], [
        g("The Rozhanitsy", "The fate-maidens who come to every cradle on the third night to spin the child's thread of life. Families who feed them live long.",
          "icon = health_positive", "health = 0.25", "life_expectancy = 3")], "Rod"),
    "dazhbog": ("slavic", "slavic_dazhbog", ["patron_god_slavic_deity_04"], [
        g("Khors", "The round shining disc of the sun, honoured on the hill of Kiev beside Perun. Princes who follow him are seen from afar.",
          "icon = prestige_positive", "monthly_prestige_gain_mult = 0.15", "diplomatic_range_mult = 0.2")], "Dazhbog"),
    "perun": ("slavic", "slavic_perun", ["patron_god_slavic_deity_01"], [
        g("Dodola", "Perun's bride, the rain maiden, for whom girls dance in garlands in time of drought. She brings rain to the fields of the faithful.",
          "icon = economy_positive", "stewardship = 1", "popular_opinion_add = 5")], "Perun"),
    "slavic_pagan": ("slavic", "slavic_pagan", [], [
        g("Lada", "Goddess of spring, love and harmony, who blesses weddings and the households they found. Her followers are loved by their spouses and kin.",
          "icon = family_positive", "spouse_opinion = 15", "close_relative_opinion = 10"),
        g("Kupala", "The midsummer god of fire and water, when the fern blooms and lovers leap the bonfires. Those who keep his night are hale and hopeful.",
          "icon = health_positive", "stress_loss_mult = 0.15", "health = 0.15")], "Rodnovery"),
    "svaroh": ("slavic", "slavic_svaroh", ["patron_god_slavic_deity_03"], [
        g("Svarozhich", "The fire, son of Svarog, honoured as Radegast in the temple at Rethra. The flame of the hearth and the forge is his, and he guards the warband.",
          "icon = martial_positive", "martial = 2", "knight_limit = 1")], "Svarog"),
    "svetovid": ("slavic", "slavic_svetovid", ["patron_god_slavic_deity_06"], [
        g("Triglav", "The three-headed god of Szczecin, who rules sky, earth and underworld and sees with his blindfolded eyes. His priests read his will from the black horse.",
          "icon = learning_positive", "learning = 2", "monthly_piety = 0.5")], "Svetovid"),
    "veles": ("slavic", "slavic_veles", ["patron_god_slavic_deity_02"], [
        g("Chernobog", "The black god, master of misfortune and the dark half of the year, to whom the cup is passed with a curse. His followers are feared and seldom crossed.",
          "icon = intrigue_positive", "intrigue = 2", "dread_gain_mult = 0.2")], "Veles"),
    # --- Kemetic (faith kemetic; Kushitism is a faith of the same religion)
    "amun": ("kemetic", "kemetic_amun", ["patron_god_kemetic_deity_06"], [
        g("Mut", "The Mother, consort of Amun and queen of Thebes, whose temple is ringed by a crescent lake. She guards kings and the women of their house.",
          "icon = family_positive", "fertility = 0.2", "dynasty_opinion = 10")], "Amun"),
    "aten": ("kemetic", "kemetic_aten", [], [
        g("The Aten", "The living sun disc, whose rays end in hands that give life to the king alone. All the land praises it through its prophet.",
          "icon = prestige_positive", "monthly_prestige = 0.5", "vassal_opinion = 5"),
        g("Akhenaten", "The prophet-king who first saw the Aten as the only god and built it a city in the desert. His heirs rule as the sun's sole voice.",
          "icon = learning_positive", "learning = 2", "monthly_piety_gain_mult = 0.15")], "Aten"),
    "horus_re": ("kemetic", "kemetic_ra_horakhty", ["patron_god_kemetic_deity_01"], [
        g("Khepri", "The scarab who rolls the newborn sun over the eastern horizon each dawn, beating back Apep. He renews the strength of his faithful.",
          "icon = health_positive", "health = 0.25", "stress_gain_mult = -0.1")], "Ra-Horakhty"),
    "isis": ("kemetic", "kemetic_isis", ["patron_god_kemetic_deity_04"], [
        g("Serapis", "Lord of Alexandria, the god of the Ptolemies who joined Osiris and the Apis bull with the Greek Zeus. Greeks and Egyptians alike bring him their petitions.",
          "icon = diplomacy_positive", "diplomacy = 1", "different_faith_opinion = 10")], "Isis"),
    "set": ("kemetic", "kemetic_set", ["patron_god_kemetic_deity_02"], [
        g("Nephthys", "Lady of the House, sister of Isis and consort of Set, who mourns the dead and guards the borders of the night. Her followers move unseen.",
          "icon = intrigue_positive", "intrigue = 2", "enemy_hostile_scheme_phase_duration_add = 10")], "Set"),
    "kushitism_pagan": ("kemetic", "kushism", [], [
        g("Apedemak", "The lion-headed war god of Meroë, with a serpent's body and three faces. Kushite kings march under his roar.",
          "icon = martial_positive", "martial = 2", "attacker_advantage = 2"),
        g("Amesemi", "The protective goddess of Meroë, who wears a crescent moon and falcons on her crown. She keeps the royal family safe.",
          "icon = health_positive", "health = 0.25", "dynasty_opinion = 5")], "Kushitism"),
    # --- Canaanite (faith canaanite)
    "palmyran_pagan": ("canaanite", "canaanite_elohimi", [], [
        g("El", "The father of gods and men, the aged king with grey beard who sits at the source of the two rivers. All decrees come from his tent.",
          "icon = prestige_positive", "monthly_prestige = 0.5", "vassal_opinion = 5"),
        g("Asherah", "Lady of the Sea, mother of the seventy gods and consort of El, whose wooden poles stand by every altar. She blesses mothers and their children.",
          "icon = family_positive", "fertility = 0.2", "child_opinion = 10")], "Elohim"),
    "aglibol": ("canaanite", "canaanite_aglibol", [], [
        g("Aglibôl", "The Calf of Baal, the moon god of Palmyra crowned with the sickle moon. His followers read the nights and keep the calendar.",
          "icon = learning_positive", "learning = 2", "monthly_learning_lifestyle_xp_gain_mult = 0.1"),
        g("Yarhibôl", "The god of the spring of Efqa that waters Palmyra, who gives oracles and judges disputes. Those he favours are just and well obeyed.",
          "icon = stewardship_positive", "stewardship = 1", "popular_opinion_add = 5")], "Aglibôl"),
    "beelshamen": ("canaanite", "canaanite_beelshamen", [], [
        g("Beelshamên", "The Lord of the Heavens, master of rain and fertility, the great Baal of the Syrians. Kings rule as his stewards on earth.",
          "icon = prestige_positive", "monthly_prestige_gain_mult = 0.15", "vassal_opinion = 5"),
        g("Bel", "The lord of the great temple of Palmyra, who drives the planets in their courses. Caravans and cities prosper under his order.",
          "icon = economy_positive", "domain_tax_mult = 0.05", "build_gold_cost = -0.1")], "Beelshamên"),
    "hadad": ("canaanite", "punic_hadad", ["patron_god_canaanite_deity_04"], [
        g("Atargatis", "The Syrian Goddess of Hierapolis, Hadad's consort, whose sacred fish swim in her temple pool. She brings plenty and protects her city.",
          "icon = economy_positive", "fertility = 0.15", "domain_tax_mult = 0.05")], "Hadad"),
    "kothar": ("canaanite", "canaanite_kothari", ["patron_god_canaanite_deity_07"], [
        g("Dagan", "The grain god of the Euphrates and the Philistine coast, father of Baal in the old songs. He fills the granaries of those who honour him.",
          "icon = economy_positive", "stewardship = 2", "levy_size = 0.05")], "Kothar-wa-Khasis"),
    "malakbel": ("canaanite", "canaanite_malakbel", [], [
        g("Malakbêl", "The Messenger of Baal, the young sun god who rides beside Aglibôl in the Palmyrene triad. His light is a sign of the god's favour.",
          "icon = diplomacy_positive", "diplomacy = 2", "monthly_prestige = 0.3"),
        g("Arsu", "The god of the caravans, who rides a camel and guards traders on the desert roads. Travellers under his protection come home safe.",
          "icon = economy_positive", "character_travel_safety_mult = 0.2", "domain_tax_mult = 0.05")], "Malakbêl"),
    # --- Sabaean Arab (faith sabean_arab)
    "almaqah": ("sabaean_arab", "arab_almaqah", ["patron_god_sabaean_arab_deity_01"], [
        g("Dhat-Himyam", "The sun goddess of Saba, honoured beside Almaqah and Attar in the great temples of Marib. She warms the fields and the hearts of the people.",
          "icon = economy_positive", "domain_tax_mult = 0.05", "popular_opinion_add = 5")], "Almaqah"),
    "allat": ("sabaean_arab", "arab_allat", ["patron_god_sabaean_arab_deity_02"], [
        g("Dushara", "The lord of the mountain of Petra, worshipped as a black stone by the Nabataeans. His followers keep the passes and the trade roads.",
          "icon = martial_positive", "martial = 1", "mountains_advantage = 3")], "Al-lat"),
    "attar": ("sabaean_arab", "arab_attar", [], [
        g("Attar", "The god of thunderstorms and rain and of the morning star, vengeful against his enemies. His warriors strike at dawn.",
          "icon = martial_positive", "martial = 2", "attacker_advantage = 2"),
        g("Wadd", "The moon god of the Minaeans, whose name means love, honoured with the serpent and the snake-staff. He binds friends together.",
          "icon = diplomacy_positive", "diplomacy = 2", "general_opinion = 5")], "Attar"),
    "hubal": ("sabaean_arab", "arab_hubal", ["patron_god_sabaean_arab_deity_05"], [
        g("Isaf and Na'ila", "The lovers turned to stone for their sin in the sanctuary, set up by the well of Zamzam as a warning. Pilgrims touch them as they pass.",
          "icon = learning_positive", "monthly_piety = 0.5", "stress_loss_mult = 0.1")], "Hubal"),
    "maher": ("sabaean_arab", "arab_maher", [], [
        g("Maher", "Mahrem, the Aksumite god of war and of kings, to whom captives and cattle are offered after victory. He grants triumph in battle.",
          "icon = prowess_positive", "prowess = 3", "attacker_advantage = 2"),
        g("Astar", "The sky god of Aksum and father of Maher, named first in the kings' inscriptions. He keeps the king's word and the king's law.",
          "icon = prestige_positive", "monthly_prestige = 0.5", "vassal_opinion = 5")], "Maher"),
    "shams": ("sabaean_arab", "arab_shams", [], [
        g("Shams", "The sun goddess of the Himyarites, the great mistress who watches every deed from the sky. Kings swear by her and keep their oaths.",
          "icon = prestige_positive", "monthly_prestige_gain_mult = 0.15", "popular_opinion_add = 5"),
        g("Ruda", "The evening star of the north Arabian tribes, guardian of the dead and of desert travellers. Those who honour her find their way home.",
          "icon = economy_positive", "character_travel_safety_mult = 0.2", "desert_advantage = 3")], "Shams"),
    "talab": ("sabaean_arab", "arab_talab", [], [
        g("Ta'lab Riyam", "The lord of the pastures of Riyam, god of the Sumʿay tribe, who gives oracles from his mountain shrine. He feeds the herds and settles disputes.",
          "icon = stewardship_positive", "stewardship = 2", "vassal_opinion = 5"),
        g("Sayin", "The moon god of Hadramaut, lord of Shabwa and its frankincense. The incense trade pays tithe to his temple.",
          "icon = economy_positive", "domain_tax_mult = 0.05", "monthly_piety_gain_mult = 0.1")], "Ta'lab"),
    # --- Baltic (faith baltic_pagan)
    "baltic_pagan": ("baltic", "baltic_pagan", ["patron_god_baltic_deity_06"], [
        g("Žemyna", "The earth mother, who brings forth all that grows and receives the dead. Bread is kissed in her honour, and she feeds her people.",
          "icon = economy_positive", "fertility = 0.15", "domain_tax_mult = 0.05")], "Dievas"),
    "peckols": ("baltic", "baltic_peckols", [], [
        g("Peckols", "Lord of the underworld and of the restless dead, who haunts those who forget their ancestors. His followers are dreaded.",
          "icon = dread_positive", "dread_baseline_add = 10", "monthly_dread = 0.2"),
        g("Patollo", "The pale twin of Peckols, the old man of death whose head is wrapped in white. He brings an end to the enemies of the faithful.",
          "icon = intrigue_positive", "intrigue = 2", "hostile_scheme_phase_duration_add = -10")], "Peckols"),
    "perkunas": ("baltic", "baltic_perkunas", ["patron_god_baltic_deity_01"], [
        g("Kalvelis", "The heavenly smith who forged the sun and hammers a new ring for her each morning. Iron and skill come from his anvil.",
          "icon = prowess_positive", "prowess = 2", "build_speed = -0.1")], "Perkūnas"),
    "saule": ("baltic", "sol_baltic", ["patron_god_baltic_deity_02"], [
        g("Mėnulis", "The moon, Saulė's unfaithful husband, the warrior who counts the days and leads the stars. Soldiers swear by him before battle.",
          "icon = martial_positive", "martial = 2", "knight_limit = 1")], "Saulė"),
    # --- Anatolian (faith luwian)
    "luwian": ("anatolian", "hittite_luwian", [], [
        g("Tiwad", "The Luwian sun god, the father who sees all and judges with the eyes of heaven. Rulers who honour him are just.",
          "icon = stewardship_positive", "stewardship = 2", "vassal_opinion = 5"),
        g("Šanta", "The warrior god of the Luwians, armed with bow and arrows, who brings plague on the enemies of his people.",
          "icon = martial_positive", "martial = 2", "attacker_advantage = 2")], "Luwian"),
    "illuyanka": ("anatolian", "hittite_illuyanka", [], [
        g("Illuyanka", "The serpent dragon of the deep waters, defeated by the storm god but never destroyed. Its cult keeps the secrets of the old world.",
          "icon = intrigue_positive", "intrigue = 2", "enemy_hostile_scheme_phase_duration_add = 10"),
        g("Inara", "The goddess of the wild creatures, who laid the feast that trapped the serpent. She grants cunning to those who must win by guile.",
          "icon = learning_positive", "learning = 1", "personal_scheme_phase_duration_add = -10")], "Illuyanka"),
    "tarhunt": ("anatolian", "hittite_tarhunt", ["patron_god_anatolian_deity_01"], [
        g("Šarruma", "The mountain god who walks on the backs of the peaks, son of the storm god, the king's own protector. He holds the king in his embrace.",
          "icon = martial_positive", "martial = 1", "mountains_advantage = 3")], "Tarhunt"),
    # --- Germanic (faith german_pagan; Norse pantheon on the religion)
    "german_pagan_rite": ("norse", "german_pagan", [], [
        g("Nerthus", "Mother Earth, whose veiled wagon is drawn by cows through the lands of the Angles, bringing peace wherever she comes.",
          "icon = economy_positive", "fertility = 0.15", "popular_opinion_add = 5"),
        g("Tamfana", "The goddess of the Marsi, whose famous grove-temple was destroyed by the Romans. Her feast marks the end of the harvest.",
          "icon = economy_positive", "domain_tax_mult = 0.05", "stewardship = 1")], "Furistaz Siduz"),
    "allfather": ("norse", "german_allfather", [], [
        g("Wodan", "The wandering wise god of the continental Germans, lord of the wild hunt and giver of victory. The Lombards took their name from his gift.",
          "icon = learning_positive", "learning = 2", "monthly_prestige_gain_mult = 0.15"),
        g("Frija", "Wodan's queen, who spins the clouds and turned her husband's favour to the Lombards. She keeps the household and its children.",
          "icon = family_positive", "spouse_opinion = 15", "fertility = 0.15")], "Wodan"),
    "irminsul": ("norse", "german_irminsul", [], [
        g("Irmin", "The great god of the Saxons, whose pillar-tree holds up the sky. His priests speak with the voice of the whole people.",
          "icon = learning_positive", "monthly_piety_gain_mult = 0.15", "clergy_opinion = 10"),
        g("Saxnōt", "The sword-companion, ancestor of the kings of Essex, named in the old Saxon oath beside Thunaer and Woden. Warriors swear on his blade.",
          "icon = martial_positive", "martial = 2", "knight_limit = 1")], "Irminsul"),
    "teiwaz": ("norse", "german_teiwaz", [], [
        g("Teiwaz", "The old sky god and lord of battle, whose rune is cut on spearheads. Victory goes to the side whose cause is just.",
          "icon = martial_positive", "martial = 2", "attacker_advantage = 2"),
        g("Thingsus", "The god of the thing, the assembly of free men, honoured by Frisian soldiers on Hadrian's Wall. His followers speak well in council.",
          "icon = diplomacy_positive", "diplomacy = 2", "vassal_opinion = 5")], "Teiwaz"),
    # --- Norse (faith norse_pagan)
    "norse_pagan": ("norse", "norse", [], [
        g("Frigg", "Queen of Asgard and wife of Odin, who knows all fates but tells none. She guards marriages and the mothers of kings.",
          "icon = family_positive", "spouse_opinion = 15", "dynasty_opinion = 5"),
        g("Baldr", "The shining god, the fairest and best-loved of the Æsir, who will return after Ragnarök. Men gladly follow those he favours.",
          "icon = diplomacy_positive", "diplomacy = 2", "general_opinion = 5")], "Forn Siðr"),
    "norse_christ": ("norse", "norse_christ", [], [
        g("Hvítakristr", "The White Christ, the god of the southern kings, honoured beside the old gods by those who were prime-signed. He opens doors in Christian lands.",
          "icon = diplomacy_positive", "christianity_religion_opinion = 15", "diplomacy = 1"),
        g("Mikjáll", "Saint Michael the archangel, who weighs the souls of the dead and leads them to the hall of heaven. Warriors call on him before they fall.",
          "icon = prowess_positive", "prowess = 2", "stress_loss_mult = 0.1")], "Kristatrú"),
    "norse_war": ("norse", "norse_war", [], [
        g("The Valkyries", "The choosers of the slain, who ride over the battlefield and carry the bravest to Valhalla. Warriors they watch fight without fear.",
          "icon = prowess_positive", "prowess = 3", "knight_limit = 1"),
        g("Víðarr", "The silent god, the avenger, who will tear apart the wolf at Ragnarök. His followers repay every wrong.",
          "icon = martial_positive", "martial = 2", "dread_baseline_add = 5")], "Ófriðartívar"),
    "nott": ("norse", "germanic", [], [
        g("Nótt", "Night, the dark-haired giantess who rides the horse Hrímfaxi across the sky, his bit-foam the morning dew. She hides what must stay hidden.",
          "icon = intrigue_positive", "intrigue = 2", "enemy_hostile_scheme_phase_duration_add = 10"),
        g("Máni", "The moon, brother of Sól, who steers the moon's path and is chased by the wolf Hati. He counts the months for wise men.",
          "icon = learning_positive", "learning = 2", "monthly_learning_lifestyle_xp_gain_mult = 0.1")], "Njöla"),
    "ragnarok": ("norse", "norse_ragnarok", [], [
        g("Hel", "Loki's daughter, ruler of the cold hall of those who die without glory, half living and half dead. The thralls and outcasts are her people.",
          "icon = dread_positive", "dread_baseline_add = 10", "stress_gain_mult = -0.1"),
        g("Surtr", "The fire giant of Múspellsheimr, who will set the world alight at the end of days. His cult longs for the burning of the old order.",
          "icon = martial_positive", "martial = 2", "attacker_advantage = 3")], "Røkkatrú"),
    "sowilo": ("norse", "norse_sowilo", [], [
        g("Sól", "Sunna, the sun, who drives her horses across the sky chased by the wolf Sköll. Her warmth keeps the world tree alive.",
          "icon = prestige_positive", "monthly_prestige = 0.5", "health = 0.15"),
        g("Mundilfari", "The god of time, father of the sun and moon, who gave the world its turning. His followers order their realms like the heavens.",
          "icon = stewardship_positive", "stewardship = 2", "build_speed = -0.1")], "Sunnatrú"),
    # --- Finno-Ugric (faith finnish_pagan)
    "finnish_pagan": ("finno_ugric", "finnish_ukko", [], [
        g("Ukko", "The old man of the sky, god of thunder and of the harvest rain, highest of the Finnish gods. His cup is drunk at the spring sowing.",
          "icon = prestige_positive", "monthly_prestige = 0.5", "popular_opinion_add = 5"),
        g("Tapio", "The bearded king of the forest, whose leave the hunter must ask. His woods give game and shelter to those who honour him.",
          "icon = economy_positive", "forest_advantage = 3", "domain_tax_mult = 0.05")], "Ukonusko"),
    "chumbylat": ("finno_ugric", "finnish_ukko", [], [
        g("Chumbylat", "Kubrat the Wolf, the hero who united the steppe tribes into a mighty khaganate and now rests on his mountain. Mari warriors pray at his stone.",
          "icon = martial_positive", "martial = 2", "light_cavalry_damage_mult = 0.1"),
        g("Kugu Jumo", "The Great God of the Mari, who lives in the white sky and is honoured with horse sacrifice in the sacred groves.",
          "icon = learning_positive", "monthly_piety_gain_mult = 0.15", "vassal_opinion = 5")], "Chumbylat"),
    "ilmatar": ("finno_ugric", "finnish_ilmatar", [], [
        g("Ilmatar", "The maiden of the air, who floated on the sea for seven hundred years and bore Väinämöinen. From her knee the world was made.",
          "icon = learning_positive", "learning = 2", "fertility = 0.15"),
        g("Lemminkäinen", "The reckless, handsome hero of the north, brought back from death by his mother's love. Those he favours are bold and admired.",
          "icon = prowess_positive", "prowess = 2", "attraction_opinion = 10")], "Ilmatar"),
    "jumala": ("finno_ugric", "finnish_pagan", [], [
        g("Jumala, Maker of the Sky", "The one god of the Jumala cult, who alone made the sky and all beneath it. Other gods are only names for his works.",
          "icon = learning_positive", "learning = 2", "monthly_piety_gain_mult = 0.15"),
        g("Jumala, Keeper of Oaths", "The one god as judge, who hears every oath sworn under the open sky. His followers keep faith with their lords.",
          "icon = stewardship_positive", "vassal_opinion = 5", "liege_opinion = 10")], "Jumala"),
    "voipel": ("finno_ugric", "finnish_voipel", [], [
        g("Voipel'", "The Komi god of the night and the cold north wind, who will one day devour the world. Great fires are lit at midnight to hold him back.",
          "icon = dread_positive", "winter_advantage = 3", "dread_baseline_add = 5"),
        g("Yen", "The sky god of the Komi, maker of the good things of the world and brother of the trickster Omöl. He blesses the hunt and the home.",
          "icon = economy_positive", "domain_tax_mult = 0.05", "health = 0.15")], "Voipel'"),

    # ================= second pass (2026-11-24) =================
    # --- Hellenic (faiths hellenic_pagan, alexandrian_faith; the pantheon also sits on the Hypsistarian religion).
    #     No faith god is a rite's own cult, so nothing moves.
    "hellenic_pagan_rite": ("hellenic", "hellenic_pagan", [], [
        g("Poseidon", "The earth-shaker, lord of the sea and of horses, brother of Zeus. Sailors and horsemen alike pour wine for him before setting out.",
          "icon = martial_positive", "naval_movement_speed_mult = 0.2", "coastal_advantage = 3"),
        g("Demeter", "The grain mother, whose grief for Persephone brings winter and whose joy brings spring. Her mysteries at Eleusis promise a better lot after death.",
          "icon = economy_positive", "domain_tax_mult = 0.05", "stress_loss_mult = 0.1")], "Hellenism"),
    "cybele_rite": ("hellenic", "hellenic_cybele", [], [
        g("Cybele", "Matar Kubileya, the Great Mother of the Phrygian mountains, who rides in a chariot drawn by lions. Cities and kings shelter under her turreted crown.",
          "icon = prestige_positive", "monthly_prestige = 0.5", "fertility = 0.15"),
        g("Attis", "The shepherd beloved of the Great Mother, who died beneath the pine and rose again in spring. His galli priests dance in ecstasy at his feast.",
          "icon = learning_positive", "monthly_piety_gain_mult = 0.15", "stress_loss_mult = 0.1")], "Cybele"),
    "dionysos_rite": ("hellenic", "hellenic_dionysos", [], [
        g("Dionysos", "The twice-born god of wine, ecstasy and the theatre, who conquered India with his maenads and satyrs. His followers drink deep and fear nothing.",
          "icon = diplomacy_positive", "diplomacy = 2", "stress_loss_mult = 0.15"),
        g("Ariadne", "The princess of Crete, abandoned on Naxos and raised to the stars as the bride of Dionysos. She leads the faithful out of every labyrinth.",
          "icon = intrigue_positive", "intrigue = 2", "attraction_opinion = 10")], "Dionysos"),
    "hypsistarian_rite": ("hellenic", "hypsistian", [], [
        g("Theos Hypsistos", "The Most High God, worshipped without images under the open sky by Greeks and Jews alike. His followers keep lamps burning and pray at dawn.",
          "icon = learning_positive", "learning = 2", "monthly_piety_gain_mult = 0.15"),
        g("Hosios kai Dikaios", "The Holy and Just, the messenger of the Most High in the Phrygian hills, to whom vows and confessions are made. He keeps his worshippers honest.",
          "icon = stewardship_positive", "vassal_opinion = 5", "liege_opinion = 10")], "Hypsistarian"),
    "alexandros_rite": ("hellenic", "hellenic_alexandros", [], [
        g("Alexandros-Ammon", "Megas Alexandros, son of Ammon, the god-king who carried Hellas to the edge of the world. Kings who follow him dream of conquest.",
          "icon = martial_positive", "martial = 2", "attacker_advantage = 3"),
        g("Hephaistion", "The beloved companion of Alexandros, honoured as a divine hero at his command. Friends and companions stay loyal to those he favours.",
          "icon = diplomacy_positive", "diplomacy = 1", "general_opinion = 5")], "Alexandros-Ammonite"),
    "solomonic_alexandros_rite": ("hellenic", "hellenic_solomon_alexandros", [], [
        g("Alexandros-Solomon", "Alexandros as the wise king of the Ethiopian tradition, heir of Solomon, who judges with justice and builds with wisdom.",
          "icon = learning_positive", "learning = 2", "vassal_opinion = 5"),
        g("Makeda", "The Queen of Sheba, who came to Solomon with gold and spices and bore him the first king of Aksum. Her line rules by right.",
          "icon = prestige_positive", "monthly_prestige = 0.5", "dynasty_opinion = 10")], "Alexandros-Solomon"),
    # --- Celtic (faith celtic_pagan_faith)
    "celtic_pagan": ("celtic", "celtic", [], [
        g("Nuada", "Nuada of the Silver Hand, first king of the Tuatha Dé, who lost his arm in battle and ruled again when it was remade. He rewards kings who keep their honour.",
          "icon = prestige_positive", "monthly_prestige = 0.5", "vassal_opinion = 5"),
        g("The Dagda", "The good god, father of the tribe, whose cauldron never empties and whose club kills with one end and revives with the other.",
          "icon = economy_positive", "domain_tax_mult = 0.05", "health = 0.15")], "Druidism"),
    "endovellico": ("celtic", "celtic_endovellico", [], [
        g("Endovellicus", "The god of health and safety of Lusitania, worshipped in his sanctuary on the hill of São Miguel, who answers in dreams.",
          "icon = health_positive", "health = 0.25", "life_expectancy = 3"),
        g("Ataegina", "The goddess of spring and rebirth of the Lusitanians, given goats in her shrine by the Guadiana. She brings back what was lost.",
          "icon = economy_positive", "fertility = 0.15", "popular_opinion_add = 5")], "Endovellico-Neto"),
    "martinianism": ("celtic", "celtic_martinianism", [], [
        g("Saint Martin", "The soldier of Tours who cut his cloak in half for a beggar and became the bishop the Britons and Franks honour above all. His shrine heals and protects.",
          "icon = diplomacy_positive", "general_opinion = 5", "monthly_piety = 0.5"),
        g("Saint Germanus", "The bishop of Auxerre who came to Britain, out-argued its heretics and led the Britons to the Alleluia victory without a blow.",
          "icon = martial_positive", "martial = 2", "defender_advantage = 3")], "Martinianism"),
    "lugh": ("celtic", "celtic_lugh", ["patron_god_celtic_deity_01"], [
        g("Tailtiu", "Lugh's foster-mother, who cleared the plains of Ireland for farming and died of the labour. Lugh founded the great games and fair in her honour.",
          "icon = economy_positive", "stewardship = 2", "popular_opinion_add = 5")], "Lughism"),
    "celtic_christ": ("celtic", "celtic_christ", [], [
        g("Saint Patrick", "The Briton taken as a slave to Ireland, who returned to bring Christ to the Gaels and drove out the serpents. Kings convert at his word.",
          "icon = learning_positive", "learning = 2", "christianity_religion_opinion = 15"),
        g("Saint Brigid", "The abbess of Kildare, keeper of the holy flame and patron of poets, smiths and healers, who shares the name and gifts of the old goddess.",
          "icon = health_positive", "health = 0.15", "fertility = 0.15")], "Hibernicism"),
    # --- Roman (faith roman_faith)
    "roman_pagan": ("roman", "roman_pagan", [], [
        g("Vesta", "The goddess of the hearth, whose fire in the Forum is kept burning by the Vestal Virgins. While it burns, Rome stands.",
          "icon = family_positive", "dynasty_opinion = 10", "stress_loss_mult = 0.1"),
        g("Janus", "The two-faced god of beginnings, gates and passages, whose temple doors stand open in war and closed in peace. He opens every undertaking.",
          "icon = diplomacy_positive", "diplomacy = 2", "diplomatic_range_mult = 0.2")], "Religio Romana"),
    "roman_caesar_cult_rite": ("roman", "roman_caesar_cult", [], [
        g("Divus Augustus", "The first emperor, raised among the gods by the Senate, whose priests the Augustales tend his cult in every city of the empire.",
          "icon = prestige_positive", "monthly_prestige = 0.5", "vassal_opinion = 5"),
        g("Dea Roma", "The goddess Rome herself, helmeted and enthroned, worshipped beside the emperors in the temples of the provinces.",
          "icon = stewardship_positive", "stewardship = 2", "popular_opinion_add = 5")], "Sacra Augustālia"),
    "roman_jupiter_rite": ("roman", "roman_jupiter", ["patron_god_roman_deity_01"], [
        g("Victoria", "Winged Victory, who stood in the Senate house and crowns the emperor's triumphs. Generals sacrifice to her before battle.",
          "icon = martial_positive", "martial = 2", "attacker_advantage = 2")], "Mos Jovis"),
    # --- Mithraic (faith mithras)
    "mithras_rite": ("mithras", "mithras", [], [
        g("Mithras Tauroctonos", "Mithras the bull-slayer, born from the rock, whose sacrifice in the cave brought life to the world. Soldiers rise through his seven grades.",
          "icon = martial_positive", "martial = 2", "knight_limit = 1"),
        g("Cautopates", "The torch-bearer with the lowered torch, twin of Cautes, the setting sun and the death that comes before rebirth.",
          "icon = intrigue_positive", "intrigue = 2", "stress_gain_mult = -0.1")], "Mithraic"),
    "mithras_christ": ("mithras", "mithras_christ", [], [
        g("Christos Tauroktonos", "Christ as the slayer of the bull, whose blood washes the faithful clean, as the Tauraimanians teach. His soldiers fear no death.",
          "icon = learning_positive", "monthly_piety_gain_mult = 0.15", "christianity_religion_opinion = 15"),
        g("Saint George", "The soldier saint of Lydda, martyred for refusing to sacrifice, who slew the dragon. The army's own saint among the Tauraimanians.",
          "icon = prowess_positive", "prowess = 3", "attacker_advantage = 2")], "Tauraimanism"),
    "mani_mithras": ("mithras", "mani_mithra", [], [
        g("Mani", "The prophet of light from Babylon, who taught that Buddha, Zoroaster and Jesus were his forerunners. The Theomachians count Mithras among his messengers.",
          "icon = learning_positive", "learning = 2", "different_faith_opinion = 10"),
        g("The Primal Man", "The first son of the Father of Greatness, who went down armed with light to fight the darkness and was swallowed by it, to be saved.",
          "icon = prowess_positive", "prowess = 2", "dread_baseline_add = 5")], "Theomachia"),
    "mithras_sol": ("mithras", "mithras_sol", [], [
        g("Eosphoros", "The Lightbringer, the morning star in which Mithras and Sol become one, who leads the day out of night.",
          "icon = prestige_positive", "monthly_prestige_gain_mult = 0.15", "vassal_opinion = 5"),
        g("Hesperos", "The evening star, twin of Eosphoros, who guards the soul through the dark until the dawn returns.",
          "icon = health_positive", "health = 0.15", "stress_loss_mult = 0.1")], "Eosphorism"),
    # --- Steppe (faith tengri_pagan)
    "tengri_pagan": ("steppe", "tengri", [], [
        g("Tengri", "The eternal blue sky, father of all, who grants the khan his heavenly mandate. Those he favours rule the steppe.",
          "icon = prestige_positive", "monthly_prestige = 0.5", "vassal_opinion = 5"),
        g("Ötüken", "The sacred forest-mountain of the Turks, seat of the khagans, whose spirit holds the land together. Who holds Ötüken holds the realm.",
          "icon = stewardship_positive", "stewardship = 2", "forest_advantage = 3")], "Gökh Tanri"),
    "tengri_rod": ("steppe", "tengri_rod", [], [
        g("Rod Tanri", "The Celestial Rod, creator of the world, in whom the Slavic ancestor and the Turkic sky are one god.",
          "icon = family_positive", "dynasty_opinion = 10", "fertility = 0.15"),
        g("Mokosh", "The Slavic mother of moist earth and spinner of fate, honoured by the Rod Tanri faithful as the Sky's bride.",
          "icon = health_positive", "health = 0.25", "spouse_opinion = 10")], "Rod Tanri"),
    "tengri_ahriman": ("steppe", "tengri_ahriman", [], [
        g("Ahriman Tanri", "The god who schemes to overturn the corrupted order of the world, as his cult teaches. His followers plot and strike from the dark.",
          "icon = intrigue_positive", "intrigue = 2", "hostile_scheme_phase_duration_add = -10"),
        g("Az", "The demon of greed and desire, the hunger that is never filled. Those who serve her take what they want.",
          "icon = dread_positive", "dread_baseline_add = 10", "monthly_dread = 0.2")], "Ahriman Tanri"),
    "tengri_mani": ("steppe", "tengri_mani", [], [
        g("Koyash", "The luminous sun god of the Turks, joined with the Manichaean Light. His warmth drives back the darkness of the world.",
          "icon = prestige_positive", "monthly_prestige_gain_mult = 0.15", "health = 0.15"),
        g("Mani", "The prophet of light, whose faith the Uyghur khagans made their own. His elect are learned and teach peace.",
          "icon = learning_positive", "learning = 2", "monthly_piety_gain_mult = 0.1")], "Ak-Koyash"),
    "vattisenyaly": ("steppe", "vattisenyaly", [], [
        g("Tură", "The supreme sky god of the Bolgars and Chuvash, to whom white animals are sacrificed in the sacred grove. He keeps the ancestral ways.",
          "icon = learning_positive", "monthly_piety_gain_mult = 0.15", "vassal_opinion = 5"),
        g("Pülĕh", "The god who measures out each person's fate and family, honoured at weddings and births. Those he favours have many children.",
          "icon = family_positive", "fertility = 0.2", "dynasty_opinion = 5")], "Vattisen Yaly"),
    "tengri_bud": ("steppe", "tengri_bud", [], [
        g("Ata Burkhan", "The Enlightened Sky Father, of whom the historical Buddha was an earthly manifestation. He grants calm and wisdom.",
          "icon = learning_positive", "learning = 2", "stress_loss_mult = 0.15"),
        g("Maidari", "The coming Buddha, who waits in heaven to descend and renew the world. His faithful prepare the way for him.",
          "icon = diplomacy_positive", "diplomacy = 2", "monthly_piety = 0.5")], "Ata Burkhan"),
    "tengri_confucian": ("steppe", "tengri_confucian", [], [
        g("Kong Tanri", "Confucius as the divine sage and prophet of the Sky, whose teaching orders family and state alike.",
          "icon = stewardship_positive", "stewardship = 2", "vassal_opinion = 5"),
        g("Mengzi", "The second sage, who taught that the people are the root of the state and that Heaven sees through the people's eyes.",
          "icon = learning_positive", "learning = 2", "popular_opinion_add = 5")], "Kong Tanri"),
    "erlik": ("steppe", "tengri_erlik", ["patron_god_steppe_deity_04"], [
        g("Kara Khan", "The Black Khan of the underworld, Erlik's dark lieutenant, who sends sickness and takes the souls of the dead below.",
          "icon = dread_positive", "dread_baseline_add = 10", "monthly_dread = 0.2")], "Erlik"),
    # --- Neoplatonic (faith neoplato): patrons are sages
    "neoplato": ("neoplatonic", "plato", [], [
        g("Ammonius Saccas", "The porter of Alexandria who taught Plotinus and Origen, and wrote nothing, so that his teaching passed only from mouth to ear.",
          "icon = learning_positive", "learning = 2", "monthly_learning_lifestyle_xp_gain_mult = 0.1"),
        g("Damascius", "The last head of the Academy of Athens, who led its philosophers into exile in Persia rather than abandon their teaching.",
          "icon = learning_positive", "learning = 1", "stress_loss_mult = 0.15")], "Neoplatonism"),
    "plato_pythagorean": ("neoplatonic", "plato_pythagorean", ["patron_god_neoplatonic_deity_02"], [
        g("Apollonius of Tyana", "The wandering Pythagorean sage, healer and wonder-worker, who travelled to the Brahmins of India and raised the dead.",
          "icon = health_positive", "health = 0.25", "character_travel_safety_mult = 0.2")], "Neopythagoreanism"),
    "porphyryan": ("neoplatonic", "plato_porphyran", ["patron_god_neoplatonic_deity_04"], [
        g("Celsus", "The philosopher who wrote the True Word against the Christians, defending the old gods with reason and wit.",
          "icon = intrigue_positive", "intrigue = 2", "learning = 1")], "Porphyrianism"),
    "plato_christ": ("neoplatonic", "plato_christ", [], [
        g("Augustine of Hippo", "The bishop of Hippo who read the Platonists before he read Paul, and built the City of God from both.",
          "icon = learning_positive", "learning = 2", "christianity_religion_opinion = 15"),
        g("Origen", "The Alexandrian teacher, pupil of Ammonius, who read Scripture as Plato read the world: as a ladder of meanings up to God.",
          "icon = learning_positive", "monthly_learning_lifestyle_xp_gain_mult = 0.1", "monthly_piety_gain_mult = 0.1")], "Scholasticism"),
    "plato_islam": ("neoplatonic", "plato_islam", [], [
        g("Al-Kindi", "The philosopher of the Arabs, who brought Greek learning to Baghdad and taught that truth is welcome from whatever people it comes.",
          "icon = learning_positive", "learning = 2", "different_faith_opinion = 10"),
        g("Al-Farabi", "The Second Teacher after Aristotle, who wrote of the Virtuous City ruled by a philosopher-prophet.",
          "icon = stewardship_positive", "stewardship = 2", "vassal_opinion = 5")], "Falsafa"),
    "plato_hindu": ("neoplatonic", "plato_vedanta", [], [
        g("Shankara", "The Academy-trained guru who set Advaita Vedanta in the frame of the One, teaching that the self and the absolute are not two.",
          "icon = learning_positive", "learning = 2", "stress_loss_mult = 0.1"),
        g("Gaudapada", "The teacher of Shankara's teacher, whose verses on the Mandukya taught that nothing was ever truly born.",
          "icon = learning_positive", "monthly_piety_gain_mult = 0.15", "learning = 1")], "Vedanta"),
    # --- Zalmoxian (faith zal). Zalmoxis stays a faith god: every rite of the faith centres on him.
    "zal": ("zalmoxian", "zal", [], [
        g("Gebeleizis", "The Getic god of storm and lightning, at whom the Getae shoot arrows when it thunders, to show they know no god but theirs.",
          "icon = martial_positive", "martial = 2", "attacker_advantage = 2"),
        g("Burebista", "The first and greatest king of the Dacians, who united the tribes with Deceneus at his side and made Rome afraid.",
          "icon = prestige_positive", "monthly_prestige = 0.5", "vassal_opinion = 5")], "Zalmoxism"),
    "zal_mani": ("zalmoxian", "zal_mani", [], [
        g("The Messenger", "The chosen warrior thrown upon the spears every fifth year to carry the people's wishes to Zalmoxis. The Twice-Born seek his death in battle.",
          "icon = prowess_positive", "prowess = 3", "stress_gain_mult = -0.1"),
        g("Mani", "The prophet of light, whose Gnostic teaching the Apogenesianists joined to the promise of Zalmoxis.",
          "icon = learning_positive", "learning = 2", "monthly_piety_gain_mult = 0.1")], "Apogenesianism"),
    "zal_christ": ("zalmoxian", "zal_christ", [], [
        g("Deceneus", "The high priest and lawgiver of the Dacians, who taught them philosophy and the stars, and through whom Zalmoxis still speaks.",
          "icon = learning_positive", "learning = 2", "vassal_opinion = 5"),
        g("Saint Andrew", "The apostle of Scythia, who preached by the Danube and the Black Sea, brother of Peter. The Decaeneists honour him as Zalmoxis' herald.",
          "icon = diplomacy_positive", "diplomacy = 2", "christianity_religion_opinion = 15")], "Decaeneism"),
    # --- Indo-Hellenic (faith indohelen; its faith pantheon is built by add_patron_pantheon.py indo_hellenic)
    "alekjendaravism": ("indo_hellenic", "indohelen_alekjendaravism", [], [
        g("Vasudeva-Krishna", "Vishnu's avatar with the conch and the wheel, struck on the coins of King Agathocles. The cowherd god is a king's counsellor in war.",
          "icon = diplomacy_positive", "diplomacy = 2", "martial = 1"),
        g("Balarama", "Krishna's elder brother, the ploughman with the club, struck beside him on the Greek kings' coins. He gives strength and harvest.",
          "icon = prowess_positive", "prowess = 2", "domain_tax_mult = 0.05")], "Alekjendaravism"),
    "indohelen": ("indo_hellenic", "indohelen", [], [
        g("Zeus-Pantolétēs", "Zeus the All-Destroyer, creator and destroyer of worlds, the Most High who exists in all things, as the Pantoléteirans teach.",
          "icon = prestige_positive", "monthly_prestige = 0.5", "monthly_piety_gain_mult = 0.1"),
        g("Rudra", "The roaring archer of the storm, the fierce face of the All-Destroyer, who heals as well as he harms.",
          "icon = martial_positive", "martial = 2", "health = 0.15")], "Pantoléteira"),
    "indoh_zor": ("indo_hellenic", "indohelen_zor", [], [
        g("Mithro", "Mithra as the Bactrian Greeks and Kushans knew him, the radiant god of the covenant on the kings' coins. He binds vassals to their oaths.",
          "icon = stewardship_positive", "vassal_opinion = 5", "liege_opinion = 10"),
        g("Oado", "The wind god of Bactria, running with his cloak billowing on the Kushan coins. Riders and messengers travel fast under him.",
          "icon = martial_positive", "character_travel_speed_mult = 0.15", "light_cavalry_damage_mult = 0.1")], "Artanism"),
    "sindh_indohelen": ("indo_hellenic", "indohelen_hindu", [], [
        g("Indra", "The king of the devas, wielder of the thunderbolt, honoured by the Greek kings of the Indus as their own Zeus.",
          "icon = martial_positive", "martial = 2", "attacker_advantage = 2"),
        g("Lakshmi", "The goddess of fortune and plenty, standing on the lotus on the coins of the Indo-Greeks. She fills the treasury of the righteous.",
          "icon = economy_positive", "domain_tax_mult = 0.05", "monthly_income_mult = 0.05")], "Vedanism"),
    "bud_zor": ("indo_hellenic", "bud_zor", [], [
        g("Maitreya", "The coming Buddha, awaited by the horse-lords and the Greek monks alike, who will teach the Dharma anew.",
          "icon = learning_positive", "learning = 2", "stress_loss_mult = 0.1"),
        g("Pharro", "The god of royal glory, the khvarenah that shines on the rightful king, holding fire and purse on the Kushan coins.",
          "icon = prestige_positive", "monthly_prestige_gain_mult = 0.15", "domain_tax_mult = 0.05")], "Mahādīpika"),

    # ================= third pass (2026-11-24) =================
    # These religions are split into several faiths with one or two rites each, so here the rite gods are
    # also what tells the faiths apart. Nothing moves: Sol Invictus stays a faith god (every Solar faith
    # worships him; his own rite has two followers), and no Dharmic, Zoroastrian or Illyrian rite is named
    # after a faith god.
    # --- Solar (religion-wide pantheon: the deified emperors and Sol Invictus)
    "solar_imperial_rite": ("solar", "sol_helios_autokrator", [], [
        g("Helios Autokrator", "The Sun as the emperor of heaven, of whom the emperor on earth is the living image. All authority flows from his throne.",
          "icon = prestige_positive", "monthly_prestige = 0.5", "vassal_opinion = 5"),
        g("Divus Constantinus", "Constantine, the emperor who saw the sign of the Sun before the battle at the Milvian Bridge and was raised among the gods at his death.",
          "icon = martial_positive", "martial = 2", "attacker_advantage = 2")], "Helios Autokrator"),
    # 2026-12-15 (user): the Hyperion rite, Eastern rite of Solar Christianity. PLACEHOLDER gods by Claude.
    "hyperion_rite": ("solar", "sol_christ", [], [
        g("Hyperion", "The one who goes above, father of Helios. The Hyperionists honour him as the Father, from whom Christ the true Sun is born.",
          "icon = learning_positive", "learning = 2", "monthly_piety_gain_mult = 0.1"),
        g("Dionysius the Areopagite", "The Athenian converted by Paul, whose books on the heavenly and church hierarchies teach that light passes down from God rank by rank.",
          "icon = diplomacy_positive", "diplomacy = 2", "stress_loss_mult = 0.1")], "Hyperion"),
    "sol_invictus_rite": ("solar", "sol_invictus", [], [
        g("Sol Comes", "The Sun as the emperor's companion, Soli Invicto Comiti on the coins, who stands beside the ruler in every campaign.",
          "icon = martial_positive", "martial = 1", "knight_limit = 1"),
        g("Luna", "The Moon, sister of the Sun, who drives her two-horse chariot through the night and rules the tides and the months.",
          "icon = learning_positive", "learning = 2", "fertility = 0.1")], "Sol Invictus"),
    "sol_christ_rite": ("solar", "sol_christ", [], [
        g("Christus Helios", "Christ as the true Sun of the world, driving his chariot across the sky as in the mosaic beneath Saint Peter's. The Helianists know no other sun.",
          "icon = learning_positive", "monthly_piety_gain_mult = 0.15", "christianity_religion_opinion = 15"),
        g("John the Forerunner", "The Baptist, the morning star who went before the Sun, honoured at midsummer as Christ is at midwinter.",
          "icon = diplomacy_positive", "diplomacy = 2", "stress_loss_mult = 0.1")], "Helianism"),
    "sol_victor_rite": ("solar", "sol_victor", [], [
        g("Christus Victor", "Christ the conqueror under the sign of the Sun, the war-god of the Constantinid line and its legions.",
          "icon = martial_positive", "martial = 2", "attacker_advantage = 3"),
        g("Saint Alban", "The first martyr of Britain, a soldier who took the place of a hunted priest. The Sarmato-Briton legions carry his banner.",
          "icon = prowess_positive", "prowess = 3", "stress_gain_mult = -0.1")], "Victorianism"),
    "sol_apollo_rite": ("solar", "sol_apollo", [], [
        g("Apollo Helios", "Apollo as the one Sun, the god of light, music and prophecy whom the Apollonians worship above all others.",
          "icon = learning_positive", "learning = 2", "monthly_prestige = 0.3"),
        g("Asclepius", "The son of Apollo, the healer of Epidaurus and Pergamon, whose serpent staff cures the sick who sleep in his temples.",
          "icon = health_positive", "health = 0.25", "life_expectancy = 3")], "Apollonianism"),
    "sol_boreas_rite": ("solar", "sol_boreas", [], [
        g("Boreas", "The north wind, the Devouring One, adopted by the Bosporan kings as the cruel side of the Sun. Their enemies freeze before him.",
          "icon = dread_positive", "dread_baseline_add = 10", "winter_advantage = 3"),
        g("Achilles Pontarches", "Achilles as lord of the Black Sea, worshipped on the White Island by sailors and the Greek cities of the north coast.",
          "icon = prowess_positive", "prowess = 3", "naval_movement_speed_mult = 0.2")], "Apollo-Boreas"),
    "sol_mani_rite": ("solar", "sol_mani", [], [
        g("Oromasdes", "The God of Light, Sol Invictus in Manichaean fashion, who struggles against Ahriman to free the light trapped in the world.",
          "icon = prestige_positive", "monthly_prestige_gain_mult = 0.15", "monthly_piety_gain_mult = 0.1"),
        g("The Living Spirit", "The demiurge who made the sun and moon as ships to carry the freed light back to its source.",
          "icon = learning_positive", "learning = 2", "stress_loss_mult = 0.1")], "Oromasdeism"),
    "sol_norse_rite": ("solar", "sol_norse", [], [
        g("Ódinn-Sól", "Odin as the Sun, patron of rulers, whom the Varangian captains brought home from the Roman court. His one eye is the sun in the sky.",
          "icon = prestige_positive", "monthly_prestige = 0.5", "learning = 1"),
        g("Dagr", "Day, who rides the horse Skinfaxi across the sky, his shining mane lighting the earth. Men work and fight in his light.",
          "icon = martial_positive", "martial = 2", "attacker_advantage = 2")], "Ódinn-Sól"),
    "sol_slav_rite": ("solar", "sol_slav", [], [
        g("Hors", "The solar disc, who crosses the sky by day and fights the monsters under the earth by night, to rise again each morning.",
          "icon = martial_positive", "martial = 2", "defender_advantage = 3"),
        g("The Zoryas", "The two Dawn maidens who open the gates of the Sun's palace in the morning and close them at night.",
          "icon = health_positive", "health = 0.15", "fertility = 0.15")], "Hors"),
    "sol_sahara_rite": ("solar", "sol_sahara", [], [
        g("The Red Sun", "The Sun of the Fur, red over the desert, whose cult the pale strangers in ornate dress brought to the early Fur.",
          "icon = prestige_positive", "monthly_prestige = 0.5", "desert_advantage = 3"),
        g("Jebel Marra", "The holy mountain of the Fur, whose springs and crater lakes give water in the desert. Its people never go thirsty.",
          "icon = economy_positive", "domain_tax_mult = 0.05", "mountains_advantage = 3")], "Dulefuka"),
    "sol_tsahay_rite": ("solar", "sol_tsahay", [], [
        g("Ts'ähäy Maḥrem", "Maḥrem the war god of Aksum crowned with the rays of the Sun, worshipped in the manner of Sol Invictus.",
          "icon = martial_positive", "martial = 2", "attacker_advantage = 2"),
        g("Beher", "The Aksumite god of the land and the sea, named beside Astar and Maḥrem in the kings' oaths. He keeps the trade of the Red Sea.",
          "icon = economy_positive", "domain_tax_mult = 0.05", "naval_movement_speed_mult = 0.2")], "Ts'ähäy Mahrem"),
    "sol_islam_rite": ("solar", "sol_islam", [], [
        g("Al-Nūr", "The Light of the heavens and the earth, as the Shamsiyyah read the verse of light: the one God shining through the sun.",
          "icon = learning_positive", "learning = 2", "monthly_piety_gain_mult = 0.1"),
        g("Mu'awiya the Founder", "The caliph who joined the spiritual traditions of Judaea under one light and founded the Shamsiyyah. Rulers follow his statecraft.",
          "icon = stewardship_positive", "stewardship = 2", "different_faith_opinion = 10")], "Al-Shamsiyyah"),
    # --- Dharmic (Hinduism; the pantheon is on the religion: Saraswati, Rama, Mariamman, Ganesha, Bhairava, Hanuman)
    "vaishnavism": ("dharmic", "hinduism", [], [
        g("Vishnu", "The preserver, who sleeps on the serpent Shesha and descends to the world as his avatars whenever dharma declines.",
          "icon = prestige_positive", "monthly_prestige = 0.5", "vassal_opinion = 5"),
        g("Garuda", "The king of birds and Vishnu's mount, enemy of serpents, whose banner flies over the Gupta kings.",
          "icon = martial_positive", "martial = 2", "character_travel_speed_mult = 0.15")], "Vaishnavism"),
    "krishnaism": ("dharmic", "krishnaism", [], [
        g("Krishna", "The dark cowherd of Vrindavan and charioteer of Arjuna, who taught the Gita on the battlefield of Kurukshetra.",
          "icon = diplomacy_positive", "diplomacy = 2", "martial = 1"),
        g("Radha", "The beloved of Krishna, whose longing for him is the soul's longing for God. Her devotees are loving and loved.",
          "icon = family_positive", "spouse_opinion = 15", "attraction_opinion = 10")], "Krishnaism"),
    "shaivism": ("dharmic", "shaivism", [], [
        g("Shiva", "The destroyer and ascetic of Mount Kailash, lord of the dance, whose third eye burns away illusion.",
          "icon = learning_positive", "learning = 2", "monthly_piety_gain_mult = 0.15"),
        g("Parvati", "The daughter of the mountain, who won Shiva by her austerities. She is the mother of Ganesha and Skanda.",
          "icon = family_positive", "fertility = 0.2", "dynasty_opinion = 10")], "Shaivism"),
    "advaitism": ("dharmic", "advaitism", [], [
        g("Dakshinamurti", "Shiva as the silent teacher under the banyan tree, who teaches the sages by silence that the self and Brahman are one.",
          "icon = learning_positive", "learning = 2", "monthly_learning_lifestyle_xp_gain_mult = 0.1"),
        g("Nandi", "The white bull at Shiva's gate, the gatekeeper and first of his devotees. Those who wait as he waits are rewarded.",
          "icon = stewardship_positive", "stress_loss_mult = 0.15", "liege_opinion = 10")], "Advaita"),
    "srikula_shaktism": ("dharmic", "srikula_shaktism", [], [
        g("Lalita Tripurasundari", "The beautiful goddess of the three worlds, enthroned on the Sri Chakra, whose play is the creation itself.",
          "icon = prestige_positive", "monthly_prestige = 0.5", "attraction_opinion = 10"),
        g("Bhuvaneshvari", "The queen of the worlds, whose body is the universe and who holds the noose and the goad over all that lives.",
          "icon = stewardship_positive", "stewardship = 2", "vassal_opinion = 5")], "Srikula Shaktism"),
    "kalikula_shaktism": ("dharmic", "kalikula_shaktism", [], [
        g("Kali", "The black goddess of time and death, garlanded with skulls, who drank the blood of the demon Raktabija. Her enemies fear her.",
          "icon = dread_positive", "dread_baseline_add = 10", "prowess = 2"),
        g("Chamunda", "The fierce goddess who slew the demons Chanda and Munda, worshipped in the cremation grounds.",
          "icon = martial_positive", "martial = 2", "monthly_dread = 0.2")], "Kalikula Shaktism"),
    "smartism": ("dharmic", "smartism", [], [
        g("Durga", "The invincible goddess riding the lion, made from the radiance of all the gods to slay the buffalo demon Mahishasura.",
          "icon = martial_positive", "martial = 2", "defender_advantage = 3"),
        g("Kartikeya", "Skanda, the six-faced son of Shiva and general of the gods' army, riding his peacock into battle.",
          "icon = prowess_positive", "prowess = 3", "knight_limit = 1")], "Smartism"),
    "saura": ("dharmic", "hinduism_saura", [], [
        g("Surya", "The sun god in his chariot of seven horses, worshipped at Multan and Konark, who heals the sick and sees all deeds.",
          "icon = health_positive", "health = 0.25", "monthly_prestige = 0.3"),
        g("Ushas", "The dawn, Surya's lover, who drives away the darkness and wakes every creature, hymned in the oldest songs of the Veda.",
          "icon = learning_positive", "learning = 2", "stress_loss_mult = 0.1")], "Saura"),
    # --- Zoroastrian (the pantheon is on the religion: Verethragna, Mithra, Anahita, Atar, Vohu Manah, Khshathra Vairya, Rashnu)
    "mazdayasna": ("zoroastrian", "zoroastrian", [], [
        g("Ahura Mazda", "The Wise Lord, creator of all that is good, whose holy fire burns in every temple of the Good Religion.",
          "icon = learning_positive", "monthly_piety_gain_mult = 0.15", "vassal_opinion = 5"),
        g("Zarathustra", "The prophet who heard the Wise Lord and sang the Gathas, teaching good thoughts, good words and good deeds.",
          "icon = learning_positive", "learning = 2", "monthly_learning_lifestyle_xp_gain_mult = 0.1")], "Mazdayasna"),
    "zor_hindu": ("zoroastrian", "zor_hindu", [], [
        g("Agni", "The Vedic fire god, the sacred flame that carries offerings to the gods, honoured by the Parsikasa as the Indian face of Atar.",
          "icon = economy_positive", "domain_tax_mult = 0.05", "monthly_piety = 0.5"),
        g("Varuna", "The Vedic lord of cosmic order and the waters, the Asura whom the Parsikasa know as the Ahura.",
          "icon = stewardship_positive", "stewardship = 2", "naval_movement_speed_mult = 0.15")], "Parsikasa"),
    "zor_angra": ("zoroastrian", "zor_angra", [], [
        g("Angra Mainyu", "The Destructive Spirit, who his cult believes will cover the world in darkness and reward those who served him.",
          "icon = intrigue_positive", "intrigue = 2", "hostile_scheme_phase_duration_add = -10"),
        g("Aeshma", "The demon of wrath and fury, wielder of the bloody club, who drives men to violence.",
          "icon = dread_positive", "dread_baseline_add = 10", "prowess = 2")], "Angra Mainyu"),
    "zurvanism": ("zoroastrian", "zor_zurvanism", [], [
        g("Zurvan", "Infinite Time, the father of both Ohrmazd and Ahriman, who gave the world nine thousand years of mixture.",
          "icon = learning_positive", "learning = 2", "life_expectancy = 3"),
        g("Vayu", "The wind and the space between light and darkness, the warrior god through whom every soul must pass after death.",
          "icon = martial_positive", "martial = 2", "character_travel_speed_mult = 0.15")], "Zurvanism"),
    "gayomarthianism": ("zoroastrian", "zor_gayomarthianism", [], [
        g("Gayomart", "The first man, the mortal of life, from whose seed the human race grew. The kings of Iran trace their line to him.",
          "icon = family_positive", "dynasty_opinion = 10", "monthly_prestige = 0.3"),
        g("Mashya and Mashyana", "The first couple, who grew from the earth as a rhubarb plant from Gayomart's seed. Families honour them at every wedding.",
          "icon = family_positive", "fertility = 0.2", "spouse_opinion = 10")], "Gayomarthianism"),
    "khurmazta": ("zoroastrian", "zor_khurmazta", [], [
        g("Khurmazta", "Ohrmazd as the Sogdians call him, lord of the gods, painted on the walls of Panjikent beside Nana.",
          "icon = prestige_positive", "monthly_prestige = 0.5", "vassal_opinion = 5"),
        g("Nana", "The four-armed goddess of Sogdia riding her lion, holding the sun and the moon, mistress of Panjikent's great temple.",
          "icon = economy_positive", "domain_tax_mult = 0.05", "character_travel_safety_mult = 0.2")], "Khurmazta"),
    "mazdakism": ("zoroastrian", "zor_mazdakism", [], [
        g("Mazdak", "The reformer who taught that envy and greed are the root of all evil and that the goods of the earth should be shared.",
          "icon = stewardship_positive", "popular_opinion_add = 10", "stewardship = 1"),
        g("Kavad the Just", "The shahanshah who took up Mazdak's cause, broke the power of the great houses and fed the poor in the great famine.",
          "icon = prestige_positive", "vassal_opinion = 5", "monthly_prestige = 0.3")], "Mazdakism"),
    "khurramism": ("zoroastrian", "zor_khurramism", [], [
        g("Babak Khorramdin", "The red-banner rebel of Azerbaijan who held the mountains against the caliphs for twenty years. His followers never yield.",
          "icon = martial_positive", "martial = 2", "mountains_advantage = 3"),
        g("Abu Muslim", "The general who raised the black banners in Khorasan, whom the Khurramites believe never died and will return.",
          "icon = martial_positive", "attacker_advantage = 2", "knight_limit = 1")], "Khurramism"),
    "urartuism": ("zoroastrian", "zor_urartuism", [], [
        g("Ḫaldi", "The great god of Urartu, the warrior on the lion, to whom the kings of Van dedicated their conquests at Musasir.",
          "icon = martial_positive", "martial = 2", "attacker_advantage = 2"),
        g("Teisheba", "The storm god of Urartu, standing on a bull with lightning in his hands, guardian of the fortress Teishebaini.",
          "icon = stewardship_positive", "defender_advantage = 3", "stewardship = 1")], "Urartuism"),
    "afridunism": ("zoroastrian", "zor_afridunism", [], [
        g("Bihafarid", "The prophet of Khwaf who returned from China with a shirt of fine green silk and taught seven daily prayers. His followers are devout.",
          "icon = learning_positive", "learning = 2", "monthly_piety_gain_mult = 0.15"),
        g("Fereydun", "The hero-king who chained the serpent-king Zahhak under Mount Damavand and divided the world among his three sons.",
          "icon = prestige_positive", "monthly_prestige = 0.5", "martial = 1")], "Afridunism"),
    # --- Illyrian (faith illyrian_pagan, a single rite)
    "illyrian_pagan": ("illyrian", "illyrian_mysteries", [], [
        g("Thana", "The goddess of the hunt and of the forests, honoured with Vidasus in the springs and woods of Pannonia and Dalmatia.",
          "icon = prowess_positive", "prowess = 2", "forest_advantage = 3"),
        g("Ica", "The Liburnian goddess of the waters and springs, whose healing sanctuary lay at Flanona by the sea.",
          "icon = health_positive", "health = 0.25", "naval_movement_speed_mult = 0.15")], "Odha Theltatë"),

    # ================= fifth pass (2026-11-24): Christian rites =================
    # Primary patrons (whole religion): the Theotokos, Peter, Paul, Michael, George, Nicholas, Anthony the Great.
    # No rite is named after one of them, so nothing moves. Later heresies with no 1066 followers
    # (Hussites, Lollards, Waldensians...) get saints too, since they can appear in play.
    # --- Chalcedonian (christian_faith)
    "roman_rite": ("christian", "christianity_catholic", [], [
        g("Saint Gregory the Great", "The pope who sent missions to the English, reformed the chant and the papal estates, and called himself servant of the servants of God.",
          "icon = stewardship_positive", "stewardship = 2", "monthly_piety_gain_mult = 0.1"),
        g("Saint Jerome", "The scholar who translated the Scriptures into Latin in his cell at Bethlehem, with a lion at his feet.",
          "icon = learning_positive", "learning = 2", "monthly_learning_lifestyle_xp_gain_mult = 0.1")], "Roman Rite"),
    "byzantine_rite": ("christian", "christianity_orthodox_6", [], [
        g("Saint John Chrysostom", "The golden-mouthed archbishop of Constantinople, whose liturgy is sung every Sunday and whose sermons spared not even the empress.",
          "icon = diplomacy_positive", "diplomacy = 2", "clergy_opinion = 10"),
        g("Saint Basil the Great", "The bishop of Caesarea who wrote the rule of the eastern monks and built a city of hospitals for the poor.",
          "icon = health_positive", "health = 0.15", "popular_opinion_add = 5")], "Greek Rite"),
    "ambrosian_rite": ("christian", "christianity_saint_john_cross_05", [], [
        g("Saint Ambrose", "The governor who became bishop of Milan by acclamation, barred the emperor from his church, and gave Milan its own rite and chant.",
          "icon = stewardship_positive", "stewardship = 1", "vassal_opinion = 5"),
        g("Saint Augustine of Hippo", "Ambrose's convert and pupil, baptised at Milan, whose City of God and Confessions shape the Latin mind.",
          "icon = learning_positive", "learning = 2", "monthly_piety_gain_mult = 0.1")], "Ambrosian Rite"),
    "beneventan_rite": ("christian", "christianity_rounded_cross_01", [], [
        g("Saint Benedict of Nursia", "The father of western monks, who founded Montecassino and wrote the Rule of prayer and work.",
          "icon = stewardship_positive", "stewardship = 2", "stress_loss_mult = 0.1"),
        g("Saint Bartholomew", "The apostle whose relics the Lombard prince Sicard brought to Benevento, making it a city of pilgrims.",
          "icon = prestige_positive", "monthly_prestige = 0.3", "monthly_piety = 0.3")], "Beneventan Rite"),
    "carolingian_christianity": ("christian", "christianity_carolingian", [], [
        g("Alcuin of York", "The Northumbrian master of Charlemagne's palace school, who revived Latin learning across the Frankish realm.",
          "icon = learning_positive", "learning = 2", "monthly_learning_lifestyle_xp_gain_mult = 0.1"),
        g("Saint Boniface", "The apostle of the Germans, who felled Donar's oak at Geismar and was martyred among the Frisians.",
          "icon = learning_positive", "monthly_piety_gain_mult = 0.15", "different_faith_opinion = 5")], "Carolingian Christianity"),
    "georgian_rite": ("christian", "christianity_maltese_cross_1", [], [
        g("Saint Nino", "The Cappadocian maiden who brought the faith to Georgia with a cross of vine branches bound with her own hair.",
          "icon = diplomacy_positive", "diplomacy = 2", "monthly_piety = 0.3"),
        g("Saint Mirian", "The first Christian king of Iberia, converted by Nino after a miracle in the darkened forest. Georgian kings rule in his line.",
          "icon = prestige_positive", "monthly_prestige = 0.5", "vassal_opinion = 5")], "Georgian Rite"),
    "insular_celtic": ("christian", "christianity_catholic_2", [], [
        g("Saint Columba", "The prince-abbot of Iona, who carried the Gospel to the Picts and crowned the kings of Dál Riata.",
          "icon = learning_positive", "learning = 2", "vassal_opinion = 5"),
        g("Saint Columbanus", "The Irish wanderer who founded Luxeuil and Bobbio and stood up to Frankish queens. His monks keep the hardest rule.",
          "icon = learning_positive", "monthly_piety_gain_mult = 0.15", "character_travel_safety_mult = 0.2")], "Insularism"),
    "mozarabic_church": ("christian", "christianity_mozarab", [], [
        g("Saint Isidore of Seville", "The bishop whose Etymologies gathered all the knowledge of the ancients, the last great scholar of Visigothic Spain.",
          "icon = learning_positive", "learning = 2", "monthly_learning_lifestyle_xp_gain_mult = 0.1"),
        g("Saint Eulogius of Córdoba", "The Mozarab priest martyred at Córdoba for his faith, who kept the Latin books of Spain alive under the emirs.",
          "icon = learning_positive", "monthly_piety_gain_mult = 0.1", "islam_religion_opinion = 10")], "Mozarabism"),
    "slavic_rite": ("christian", "christianity_orthodox_cross_02", [], [
        g("Saint Cyril", "Constantine the Philosopher, who made the Glagolitic letters so that the Slavs could hear the liturgy in their own tongue.",
          "icon = learning_positive", "learning = 2", "same_culture_opinion = 5"),
        g("Saint Methodius", "Cyril's brother, archbishop of Moravia, who translated the Scriptures and defended the Slavonic liturgy before the pope.",
          "icon = diplomacy_positive", "diplomacy = 2", "clergy_opinion = 10")], "Slavic Rite"),
    "antinomian_rite": ("christian", "christianity_antinomian", [], [
        g("Carpocrates", "The Alexandrian teacher who held that the soul is freed by passing through every deed of the world, bound by no law.",
          "icon = intrigue_positive", "intrigue = 2", "stress_gain_mult = -0.1"),
        g("Epiphanes", "The son of Carpocrates, who wrote On Righteousness and died at seventeen, honoured as a god on Cephallenia.",
          "icon = diplomacy_positive", "attraction_opinion = 10", "diplomacy = 1")], "Antinomianism"),
    # --- Albionian (albionian_faith)
    "albionian_rite": ("christian", "christianity_pelagian", [], [
        g("Saints Aaron and Julius", "The martyrs of Caerleon, citizens of the Legion's city who died for the faith in Britain's first persecution.",
          "icon = prowess_positive", "prowess = 2", "monthly_piety = 0.3"),
        g("Joseph of Arimathea", "The rich man who buried Christ and, the Britons say, came to Glastonbury and planted his staff, which flowered.",
          "icon = economy_positive", "domain_tax_mult = 0.05", "monthly_prestige = 0.3")], "Albionian Rite"),
    "pelagian_rite": ("christian", "christianity_pelagian", [], [
        g("Pelagius", "The British monk who taught in Rome that man can choose the good by his own will, without inherited sin.",
          "icon = learning_positive", "learning = 2", "stress_loss_mult = 0.1"),
        g("Caelestius", "Pelagius' bold disciple, the lawyer who argued his master's cause before councils from Carthage to Ephesus.",
          "icon = diplomacy_positive", "diplomacy = 2", "vassal_opinion = 5")], "Pelagianism"),
    "saxon_rite": ("christian", "christianity_carolingian_cross_04", [], [
        g("Saint Augustine of Canterbury", "The monk Gregory sent to the English, who baptised King Æthelberht and founded the see of Canterbury.",
          "icon = learning_positive", "monthly_piety_gain_mult = 0.15", "vassal_opinion = 5"),
        g("Saint Cuthbert", "The shepherd-bishop of Lindisfarne, hermit of the Farne Islands, whose incorrupt body the monks carried before the Danes.",
          "icon = health_positive", "health = 0.25", "popular_opinion_add = 5")], "Saxon Rite"),
    # --- Arian (arian_faith)
    "arian_rite": ("christian", "christianity_arian", [], [
        g("Arius", "The Alexandrian presbyter who taught that the Son was begotten and not eternal, and whose creed the Goths and Vandals took as their own.",
          "icon = learning_positive", "learning = 2", "monthly_piety_gain_mult = 0.1"),
        g("Ulfilas", "Wulfila, the bishop of the Goths, who made their alphabet and translated the Bible into Gothic.",
          "icon = diplomacy_positive", "diplomacy = 2", "same_culture_opinion = 5")], "Arianism"),
    "adoptionist_rite": ("christian", "christianity_adoptionist", [], [
        g("Theodotus the Tanner", "The leather-worker of Byzantium who taught in Rome that Jesus was a man chosen and adopted by God at his baptism.",
          "icon = stewardship_positive", "stewardship = 2", "domain_tax_mult = 0.05"),
        g("Elipandus of Toledo", "The archbishop who defended the Spanish adoptionist teaching against Charlemagne's theologians.",
          "icon = learning_positive", "learning = 2", "defender_advantage = 2")], "Adoptionism"),
    "mari_christ_rite": ("christian", "basque_lauburu", [], [
        g("Andra Mari", "Our Lady Mary as the Basques know her, the Lady of the mountains in whom the old goddess Mari was born again.",
          "icon = family_positive", "fertility = 0.2", "dynasty_opinion = 5"),
        g("Sugaar", "The serpent consort of Mari who crosses the sky as a flame and brings the storm, honoured still in the Basque valleys.",
          "icon = martial_positive", "martial = 2", "mountains_advantage = 3")], "Euskalist"),
    # --- Armenian Apostolic
    "armenian_rite": ("christian", "christianity_armenian", [], [
        g("Saint Gregory the Illuminator", "The saint who survived thirteen years in the pit of Khor Virap and baptised King Tiridates, making Armenia the first Christian kingdom.",
          "icon = prestige_positive", "monthly_prestige = 0.5", "monthly_piety = 0.3"),
        g("Saint Mesrop Mashtots", "The monk who created the Armenian alphabet and translated the Scriptures, so that the nation would never lose its faith.",
          "icon = learning_positive", "learning = 2", "same_culture_opinion = 5")], "Apostolic"),
    # --- small early creeds
    "apollinarist_rite": ("christian", "christianity_apollinarist", [], [
        g("Apollinaris of Laodicea", "The Syrian bishop who taught that in Christ the divine Word took the place of the human mind.",
          "icon = learning_positive", "learning = 2", "monthly_piety_gain_mult = 0.1"),
        g("Apollinaris the Elder", "His father, the grammarian who rewrote the Scriptures as Homeric epics and Platonic dialogues when Julian closed the schools.",
          "icon = learning_positive", "monthly_learning_lifestyle_xp_gain_mult = 0.1", "diplomacy = 1")], "Apollinarism"),
    "audianist_rite": ("christian", "christianity_audianist", [], [
        g("Audius", "The ascetic of Edessa who rebuked the worldly bishops, was exiled to Scythia, and won the Goths to his strict church.",
          "icon = learning_positive", "monthly_piety_gain_mult = 0.15", "stress_loss_mult = 0.1"),
        g("Saint Polycarp", "The aged bishop of Smyrna, disciple of John, who kept Easter on the fourteenth of Nisan as the Audians still do.",
          "icon = learning_positive", "learning = 1", "life_expectancy = 3")], "Audianism"),
    "docetist_rite": ("christian", "christianity_docetist", [], [
        g("Saturninus of Antioch", "The Syrian teacher who held that the Saviour only seemed to be born and to suffer, being wholly spirit.",
          "icon = learning_positive", "learning = 2", "intrigue = 1"),
        g("Julius Cassianus", "The Alexandrian ascetic who taught that Christ's flesh was only an appearance and that the faithful should refuse the body's desires.",
          "icon = learning_positive", "stress_loss_mult = 0.15", "monthly_piety_gain_mult = 0.1")], "Docetism"),
    "donatist_rite": ("christian", "christianity_donatist", [], [
        g("Donatus Magnus", "The bishop of Carthage who refused the traitors who had handed over the Scriptures, and led the church of the martyrs.",
          "icon = prestige_positive", "monthly_prestige = 0.3", "popular_opinion_add = 5"),
        g("Tyconius", "The Donatist layman whose Book of Rules taught the Latin West how to read Scripture, admired even by Augustine.",
          "icon = learning_positive", "learning = 2", "monthly_learning_lifestyle_xp_gain_mult = 0.1")], "Donatism"),
    "eutychianist_rite": ("christian", "christianity_monothelite", [], [
        g("Eutyches", "The archimandrite of Constantinople who taught that after the union Christ had one nature only.",
          "icon = learning_positive", "learning = 2", "monthly_piety_gain_mult = 0.1"),
        g("Dioscorus of Alexandria", "The patriarch who presided over the Robber Council of Ephesus and was deposed at Chalcedon for his stand.",
          "icon = intrigue_positive", "intrigue = 2", "clergy_opinion = 10")], "Eutychianism"),
    "marcionist_rite": ("christian", "christianity_marcionist", [], [
        g("Marcion of Sinope", "The shipowner of Pontus who set the God of love against the God of the Law and made the first canon of Scripture.",
          "icon = economy_positive", "domain_tax_mult = 0.05", "naval_movement_speed_mult = 0.15"),
        g("Apelles", "Marcion's disciple, who taught one good God and wrote down the visions of the prophetess Philumene.",
          "icon = learning_positive", "learning = 2", "stress_loss_mult = 0.1")], "Marcionism"),
    "montanist_rite": ("christian", "christianity_montanist", [], [
        g("Montanus", "The Phrygian prophet of the New Prophecy, through whom the Paraclete spoke, who awaited the heavenly Jerusalem at Pepuza.",
          "icon = learning_positive", "monthly_piety_gain_mult = 0.15", "learning = 1"),
        g("Priscilla and Maximilla", "The two prophetesses of the New Prophecy, who left their husbands to speak the words of the Spirit.",
          "icon = diplomacy_positive", "diplomacy = 2", "attraction_opinion = 5")], "Montanism"),
    "sabellianist_rite": ("christian", "christianity_sabellianist", [], [
        g("Sabellius", "The Libyan teacher who held that Father, Son and Spirit are three faces of one God, as the sun is light, heat and shape.",
          "icon = learning_positive", "learning = 2", "monthly_piety_gain_mult = 0.1"),
        g("Noetus of Smyrna", "The teacher who first said that the Father himself was born and suffered, and was cast out by his presbyters for it.",
          "icon = learning_positive", "learning = 1", "stress_gain_mult = -0.1")], "Sabellianism"),
    # --- Frankish (frankish_faith) and Gallic (gallic_faith)
    "frankish_christianity": ("christian", "christianity_carolingian_cross_04", [], [
        g("Saint Remigius", "The bishop of Reims who baptised Clovis with the oil brought by a dove: bow your head, proud Sicambrian.",
          "icon = prestige_positive", "monthly_prestige = 0.5", "vassal_opinion = 5"),
        g("Saint Genevieve", "The patroness of Paris, who held the city's courage against Attila and fed it through the Frankish siege.",
          "icon = stewardship_positive", "defender_advantage = 3", "popular_opinion_add = 5")], "Frankish Rite"),
    "unctionist_rite": ("christian", "christianity_unctionist", [], [
        g("Clovis the Anointed", "The first Christian king of the Franks, anointed with the holy oil of Reims, from whom the Unctionists' kings draw their sacred power.",
          "icon = prestige_positive", "monthly_prestige = 0.5", "martial = 1"),
        g("Saint Clotilde", "The Burgundian queen who brought Clovis to the faith and founded churches across Francia.",
          "icon = family_positive", "spouse_opinion = 15", "dynasty_opinion = 5")], "Unctionism"),
    "semipelagian_rite": ("christian", "christianity_semipelagian", [], [
        g("John Cassian", "The monk who brought the wisdom of the desert fathers to Marseille and taught that the will makes the first step toward grace.",
          "icon = learning_positive", "learning = 2", "stress_loss_mult = 0.1"),
        g("Faustus of Riez", "The abbot of Lérins and bishop of Riez, champion of free will and of the Gallic bishops against the Arian Visigoths.",
          "icon = diplomacy_positive", "diplomacy = 2", "clergy_opinion = 10")], "Semipelagianism"),
    # --- Dualist-leaning heresies
    "bogomilist_rite": ("christian", "christianity_bogomilist", [], [
        g("Pop Bogomil", "The village priest of Bulgaria, 'dear to God', who taught that the visible world is the work of the devil.",
          "icon = learning_positive", "monthly_piety_gain_mult = 0.15", "popular_opinion_add = 5"),
        g("Basil the Physician", "The Bogomil teacher of Constantinople, healer and preacher, who gathered twelve apostles in the capital itself.",
          "icon = health_positive", "health = 0.25", "intrigue = 1")], "Bogomilism"),
    "cathar_rite": ("christian", "christianity_cathar", [], [
        g("Nicetas", "The dualist bishop from Constantinople who consecrated the bishops of the Good Men in Languedoc.",
          "icon = learning_positive", "learning = 2", "clergy_opinion = 10"),
        g("Esclarmonde of Foix", "The noble lady who took the consolamentum and became a perfecta, protector of the Good Men in the mountains.",
          "icon = intrigue_positive", "intrigue = 2", "defender_advantage = 2")], "Catharism"),
    "paulician_rite": ("christian", "christianity_paulicanism", [], [
        g("Constantine-Silvanus", "The Armenian founder of the Paulicians, who took the name of Paul's companion and preached the two principles.",
          "icon = learning_positive", "learning = 2", "monthly_piety_gain_mult = 0.1"),
        g("Karbeas", "The Paulician officer who built the fortress of Tephrike and led the faithful in war against the empire.",
          "icon = martial_positive", "martial = 2", "mountains_advantage = 3")], "Paulicianism"),
    "messalian_rite": ("christian", "christianity_messalian", [], [
        g("Adelphius of Edessa", "The leader of the Euchites, the praying ones, who held that only ceaseless prayer drives out the demon in every soul.",
          "icon = learning_positive", "monthly_piety_gain_mult = 0.15", "stress_loss_mult = 0.1"),
        g("Symeon of Mesopotamia", "The spiritual teacher whose homilies on the indwelling Spirit are read by monks of every church.",
          "icon = learning_positive", "learning = 2", "monthly_learning_lifestyle_xp_gain_mult = 0.1")], "Messalianism"),
    "iconoclast_rite": ("christian", "christianity_iconoclasm", [], [
        g("Emperor Leo III", "The Isaurian who saved Constantinople from the Arabs and ordered the image of Christ removed from the Chalke Gate.",
          "icon = martial_positive", "martial = 2", "defender_advantage = 3"),
        g("Constantine V", "The iconoclast emperor, scourge of the Bulgars and of the monks, who called the council of Hieria.",
          "icon = martial_positive", "attacker_advantage = 2", "dread_baseline_add = 5")], "Iconoclasm"),
    "adamites": ("christian", "adamites", [], [
        g("Adam", "The first man before the fall, whose innocence the Adamites claim to have regained, naked and unashamed.",
          "icon = health_positive", "health = 0.15", "stress_loss_mult = 0.15"),
        g("Eve", "The mother of all the living, whom the Adamites honour as she was in the garden before the serpent spoke.",
          "icon = family_positive", "fertility = 0.2", "attraction_opinion = 10")], "Adamitism"),
    # --- Miaphysite (Coptic) and Ethiopian
    "coptic_rite": ("christian", "armenian", [], [
        g("Saint Mark the Evangelist", "The writer of the Gospel, first bishop of Alexandria, whose relics the Venetians stole away in a barrel of pork.",
          "icon = learning_positive", "learning = 2", "monthly_prestige = 0.3"),
        g("Saint Cyril of Alexandria", "The patriarch who defended the one incarnate nature of the Word and called Mary Theotokos at Ephesus.",
          "icon = intrigue_positive", "intrigue = 1", "clergy_opinion = 10")], "Coptic"),
    "antiochian_rite": ("christian", "christianity_maronite_cross_04", [], [
        g("Saint Ignatius of Antioch", "The bishop of Antioch who wrote seven letters on his way to the beasts of Rome, and first called the Church catholic.",
          "icon = learning_positive", "monthly_piety_gain_mult = 0.15", "stress_gain_mult = -0.1"),
        g("Jacob Baradaeus", "The ragged bishop who travelled the East in a beggar's cloak, ordaining priests so that the Syriac church would not die.",
          "icon = diplomacy_positive", "diplomacy = 2", "character_travel_safety_mult = 0.2")], "Antiochian Rite"),
    "ethiopian_rite": ("christian", "christianity_ansata_cross_5", [], [
        g("Saint Frumentius", "Abba Salama, the shipwrecked Syrian who became tutor to the king of Aksum and its first bishop.",
          "icon = learning_positive", "learning = 2", "vassal_opinion = 5"),
        g("Saint Yared", "The hymnographer who heard the songs of the angels from three birds and gave Ethiopia its sacred chant.",
          "icon = diplomacy_positive", "diplomacy = 2", "stress_loss_mult = 0.1")], "Ge'ez"),
    "solomonic_christ_rite": ("christian", "christianity_solomon_christ", [], [
        g("Menelik I", "The son of Solomon and the Queen of Sheba, who brought the Ark of the Covenant to Aksum and founded the line of its kings.",
          "icon = prestige_positive", "monthly_prestige = 0.5", "dynasty_opinion = 10"),
        g("Ezana of Aksum", "The king who turned from the old gods to the Cross and struck it on his coins, ruling from the Nile to the Red Sea.",
          "icon = martial_positive", "martial = 2", "vassal_opinion = 5")], "Solomonic Christianity"),
    # --- Orthodox (orthodox) and Church of the East (syriac_christ_faith)
    "melkite_rite": ("christian", "christianity_melkite", [], [
        g("Saint John of Damascus", "The caliph's treasurer turned monk of Mar Saba, who defended the holy icons and wrote the Fount of Knowledge.",
          "icon = learning_positive", "learning = 2", "islam_religion_opinion = 10"),
        g("Saint Sabbas", "The Cappadocian who founded the Great Lavra in the Judean desert, the mother of the monasteries of the Holy Land.",
          "icon = stewardship_positive", "stewardship = 2", "stress_loss_mult = 0.1")], "Melkite"),
    "nestorian": ("christian", "christianity_nestorian", [], [
        g("Nestorius", "The archbishop of Constantinople who would not call Mary Theotokos, deposed at Ephesus and honoured in the East as a teacher.",
          "icon = learning_positive", "learning = 2", "monthly_piety_gain_mult = 0.1"),
        g("Theodore of Mopsuestia", "The Interpreter, whose commentaries teach the Church of the East to read the Scriptures plainly.",
          "icon = learning_positive", "monthly_learning_lifestyle_xp_gain_mult = 0.1", "clergy_opinion = 10")], "Nestorianism"),
    "syriac_christ_rite": ("christian", "christianity_nestorian", [], [
        g("Mar Mari", "The disciple of Addai who carried the Gospel down the Tigris to Seleucia-Ctesiphon, founder of the Church of the East.",
          "icon = diplomacy_positive", "diplomacy = 2", "character_travel_safety_mult = 0.2"),
        g("Mar Aba the Great", "The Zoroastrian convert who became catholicos and reformed the Church of the East under the Sasanian shah.",
          "icon = stewardship_positive", "stewardship = 2", "zoroastrianism_religion_opinion = 10")], "Assyrian"),
    "nasrani_rite": ("christian", "christianity_nasrani", [], [
        g("Saint Thomas the Apostle", "The apostle who sailed to India, founded the seven churches of Malabar and died by a spear at Mylapore.",
          "icon = diplomacy_positive", "diplomacy = 2", "naval_movement_speed_mult = 0.15"),
        g("Thomas of Cana", "The merchant who led seventy-two Syrian families to Kodungallur and won the copper-plate charter from the Chera king.",
          "icon = economy_positive", "domain_tax_mult = 0.05", "hinduism_religion_opinion = 10")], "Nasrani"),
    # --- later movements (no followers in 1066 history, but they can arise)
    "fraticelli_rite": ("christian", "christianity_fraticelli", [], [
        g("Saint Francis of Assisi", "The merchant's son who married Lady Poverty, preached to the birds and bore the wounds of Christ.",
          "icon = diplomacy_positive", "popular_opinion_add = 10", "stress_loss_mult = 0.1"),
        g("Angelo Clareno", "The leader of the Spiritual Franciscans, who kept the Rule of poverty to the letter against popes and ministers.",
          "icon = learning_positive", "monthly_piety_gain_mult = 0.15", "learning = 1")], "Fraticelli"),
    "hussite_rite": ("christian", "christianity_chalice_01", [], [
        g("Jan Hus", "The rector of Prague who preached in Czech, gave the chalice to the people and was burned at Constance.",
          "icon = learning_positive", "learning = 2", "same_culture_opinion = 5"),
        g("Jan Žižka", "The one-eyed general who led the war wagons of the Hussites and was never defeated.",
          "icon = martial_positive", "martial = 2", "defender_advantage = 3")], "Hussitism"),
    "joachimite_rite": ("christian", "christianity_ladder_01", [], [
        g("Joachim of Fiore", "The Calabrian abbot who read history as three ages, of the Father, the Son and the Spirit that is coming.",
          "icon = learning_positive", "learning = 2", "monthly_piety_gain_mult = 0.1"),
        g("Gerard of Borgo San Donnino", "The Franciscan who proclaimed Joachim's writings the Eternal Gospel of the coming age.",
          "icon = learning_positive", "monthly_learning_lifestyle_xp_gain_mult = 0.1", "stress_gain_mult = -0.1")], "Joachimism"),
    "lollard_rite": ("christian", "christianity_lollard", [], [
        g("John Wycliffe", "The Oxford master who put the Bible into English and denied the lordship of sinful clergy.",
          "icon = learning_positive", "learning = 2", "same_culture_opinion = 5"),
        g("Sir John Oldcastle", "The Lollard knight who rose against the king and was hanged and burned in St Giles' Fields.",
          "icon = prowess_positive", "prowess = 3", "intrigue = 1")], "Lollardy"),
    "waldensian_rite": ("christian", "christianity_waldensian", [], [
        g("Peter Waldo", "The merchant of Lyon who gave away his fortune, had the Gospels put into the vernacular and sent the Poor Men out to preach.",
          "icon = diplomacy_positive", "popular_opinion_add = 10", "diplomacy = 1"),
        g("Peter of Bruys", "The preacher who rejected churches, crosses and the baptism of infants, burned at Saint-Gilles on a pyre of crosses.",
          "icon = learning_positive", "learning = 2", "stress_gain_mult = -0.1")], "Waldensianism"),
    "bosnian_church": ("christian", "bosnian_church", [], [
        g("The Djed", "The Grandfather, head of the Krstjani, elder of the Bosnian Church in its houses in the highlands.",
          "icon = learning_positive", "monthly_piety_gain_mult = 0.15", "vassal_opinion = 5"),
        g("Gost Radin", "The guest Radin, Krstjani elder and envoy, counsellor to the dukes of Hum.",
          "icon = diplomacy_positive", "diplomacy = 2", "mountains_advantage = 3")], "Krstjani"),
    "conversos": ("christian", "conversos", [], [
        g("Saint Julian of Toledo", "The archbishop of Toledo of Jewish descent, whose learning was the glory of Visigothic Spain.",
          "icon = learning_positive", "learning = 2", "judaism_religion_opinion = 10"),
        g("Nicodemus", "The ruler of the Jews who came to Jesus by night and helped to bury him, honoured by those who keep their faith in secret.",
          "icon = intrigue_positive", "intrigue = 2", "enemy_hostile_scheme_phase_duration_add = 10")], "Conversos"),

    # ================= sixth pass (2026-11-24): Islamic, Jewish, Gnostic and Sinitic rites =================
    # Patrons are scholars, imams, sages, prophets and founders, not gods. The Prophet Muhammad is not a patron.
    # Moves: Seth -> Sethianism and Valentinus -> Valentinianism (each matters only to his own rite).
    # Mani stays a primary Gnostic patron: all seven Manichaean rites centre on him (cf. Zalmoxis, Sol Invictus).
    # --- Islam: Sunni
    "hanafi": ("islamic", "islam_rub_el_hizb_arch_01", [], [
        g("Abu Hanifa", "The jurist of Kufa who built the law on the Quran, the Sunna and reasoned judgement, and refused the post of chief judge.",
          "icon = stewardship_positive", "stewardship = 2", "vassal_opinion = 5"),
        g("Abu Yusuf", "Abu Hanifa's pupil, chief judge of Baghdad under Harun al-Rashid, who wrote the Book of the Land Tax.",
          "icon = economy_positive", "domain_tax_mult = 0.05", "learning = 1")], "Hanafi"),
    "hanbali": ("islamic", "islam_quran_02", [], [
        g("Ahmad ibn Hanbal", "The traditionist of Baghdad who would not say the Quran was created, though the caliph had him flogged for it.",
          "icon = learning_positive", "monthly_piety_gain_mult = 0.15", "stress_gain_mult = -0.1"),
        g("Abd al-Qadir al-Jilani", "The Hanbali preacher of Baghdad whose sermons drew crowds of every rank, patron of the Qadiri path.",
          "icon = diplomacy_positive", "diplomacy = 2", "popular_opinion_add = 5")], "Hanbali"),
    "maliki": ("islamic", "islam_tuareg_01", [], [
        g("Malik ibn Anas", "The imam of Medina, who gathered the practice of the city of the Prophet in the Muwatta.",
          "icon = learning_positive", "learning = 2", "clergy_opinion = 10"),
        g("Sahnun", "The judge of Kairouan who wrote the Mudawwana and made the Maliki school the law of the Maghrib.",
          "icon = stewardship_positive", "stewardship = 2", "vassal_opinion = 5")], "Maliki"),
    "shafii": ("islamic", "islam_flower_01", [], [
        g("Al-Shafi'i", "The father of Muslim jurisprudence, who set out the roots of the law in his Risala.",
          "icon = learning_positive", "learning = 2", "monthly_learning_lifestyle_xp_gain_mult = 0.1"),
        g("Al-Muzani", "Al-Shafi'i's foremost pupil in Egypt, whose Mukhtasar spread his master's school.",
          "icon = learning_positive", "learning = 1", "clergy_opinion = 10")], "Shafi'i"),
    "sahabah": ("islamic", "islam_takbir_08", [], [
        g("Abu Bakr al-Siddiq", "The truthful one, the Prophet's companion in the cave and the first caliph, who held the community together.",
          "icon = stewardship_positive", "vassal_opinion = 5", "monthly_piety_gain_mult = 0.1"),
        g("Umar ibn al-Khattab", "The second caliph, who set up the diwan and the calendar and entered Jerusalem on foot.",
          "icon = stewardship_positive", "stewardship = 2", "martial = 1")], "Sahabah"),
    "tabiun": ("islamic", "islam_prayermat_01", [], [
        g("Hasan al-Basri", "The preacher of Basra, born in Medina, who taught the fear of God and the emptiness of the world.",
          "icon = learning_positive", "learning = 2", "stress_loss_mult = 0.1"),
        g("Sa'id ibn al-Musayyib", "The foremost of the Seven Jurists of Medina, who would not give his daughter to the caliph's son.",
          "icon = learning_positive", "monthly_piety_gain_mult = 0.15", "learning = 1")], "Tabi'un"),
    "athari": ("islamic", "islam_athari", [], [
        g("Al-Awza'i", "The imam of Syria and Beirut, who held to the received tradition and spoke for the Christians of Lebanon before the caliph.",
          "icon = learning_positive", "learning = 2", "different_faith_opinion = 5"),
        g("Sufyan al-Thawri", "The traditionist of Kufa who refused every office the caliphs offered and lived in hiding for his independence.",
          "icon = learning_positive", "monthly_piety_gain_mult = 0.15", "intrigue = 1")], "Atharism"),
    "masmudi": ("islamic", "islam_rub_el_hizb_07", [], [
        g("Ibn Tumart", "The Masmuda preacher of the Atlas who proclaimed the absolute unity of God and was hailed as the Mahdi.",
          "icon = learning_positive", "monthly_piety_gain_mult = 0.15", "mountains_advantage = 3"),
        g("Abd al-Mu'min", "Ibn Tumart's general and successor, who built the Almohad empire from the Atlas to Tripoli and al-Andalus.",
          "icon = martial_positive", "martial = 2", "attacker_advantage = 2")], "Almohadism"),
    "quranist": ("islamic", "islam_quran_07", [], [
        g("Al-Nazzam", "The Basran theologian who doubted the reports of the traditionists and trusted reason and the Book.",
          "icon = learning_positive", "learning = 2", "stress_loss_mult = 0.1"),
        g("Dirar ibn Amr", "The early theologian who weighed every tradition against the Quran and rejected what it did not confirm.",
          "icon = learning_positive", "learning = 1", "monthly_learning_lifestyle_xp_gain_mult = 0.1")], "Quranism"),
    "nabi": ("islamic", "islam_alhamdulillah_06", [], [
        g("Nuh", "Nuh, who warned his people for nine hundred and fifty years and built the ark at God's command.",
          "icon = stewardship_positive", "build_speed = -0.1", "naval_movement_speed_mult = 0.15"),
        g("Yunus", "Yunus, swallowed by the great fish, who cried out in the darkness and was forgiven, with his whole city.",
          "icon = diplomacy_positive", "stress_loss_mult = 0.15", "popular_opinion_add = 5")], "Nabi"),
    # --- Islam: Ilm (scholarly school)
    "ilm_islam": ("islamic", "islam_ilmi", [], [
        g("Ibn Sina", "The prince of physicians, whose Canon of Medicine and Book of Healing gathered all the sciences under one mind.",
          "icon = health_positive", "health = 0.25", "learning = 2"),
        g("Al-Khwarizmi", "The scholar of the House of Wisdom who gave his name to the algorithm and to algebra.",
          "icon = stewardship_positive", "stewardship = 2", "monthly_learning_lifestyle_xp_gain_mult = 0.1")], "Tahsilat al-'Ilm"),
    "mutazila": ("islamic", "mutazila", [], [
        g("Wasil ibn Ata", "The Basran who withdrew from Hasan al-Basri's circle and founded the school of reason and divine justice.",
          "icon = learning_positive", "learning = 2", "diplomacy = 1"),
        g("Al-Jahiz", "The wit of Basra, who wrote the Book of Animals and argued every side of every question.",
          "icon = diplomacy_positive", "diplomacy = 2", "monthly_learning_lifestyle_xp_gain_mult = 0.1")], "Mu'tazila"),
    # --- Islam: Kharijite
    "ibadi": ("islamic", "islam_quran_04", [], [
        g("Abd Allah ibn Ibad", "The moderate of Basra who broke with the extremists and taught that the community may live in peace without an imam.",
          "icon = diplomacy_positive", "diplomacy = 2", "vassal_opinion = 5"),
        g("Jabir ibn Zayd", "The jurist of Basra, pupil of Ibn Abbas, whose teaching the Ibadis of Oman and the Maghrib keep.",
          "icon = learning_positive", "learning = 2", "clergy_opinion = 10")], "Muhakkima"),
    "azariqa": ("islamic", "islam_zulfiqar_shield_06", [], [
        g("Nafi ibn al-Azraq", "The fiery leader who declared all who stayed behind to be unbelievers and led the Azariqa into Ahwaz.",
          "icon = dread_positive", "dread_baseline_add = 10", "prowess = 2"),
        g("Qatari ibn al-Fuja'a", "The poet and warrior-caliph of the Azariqa, who held Fars and Kerman against the Umayyads for a decade.",
          "icon = martial_positive", "martial = 2", "attacker_advantage = 2")], "Azraqism"),
    "najdat": ("islamic", "islam_takbir_03", [], [
        g("Najda ibn Amir", "The Kharijite who ruled Yamama and Bahrain and held that a leader serves only by the consent of the faithful.",
          "icon = stewardship_positive", "stewardship = 2", "popular_opinion_add = 5"),
        g("Abu Fudayk", "Najda's successor in Bahrain, who led the Najdat until the Umayyad armies came.",
          "icon = martial_positive", "martial = 2", "defender_advantage = 2")], "Najdatism"),
    "sufri": ("islamic", "islam_prayermat_09", [], [
        g("Ziyad ibn al-Asfar", "The teacher from whom the Sufris take their name, who held to the middle way among the Khawarij.",
          "icon = learning_positive", "learning = 2", "monthly_piety_gain_mult = 0.1"),
        g("Abu Qurra", "The Sufri imam of the Banu Ifran at Tlemcen, who raised the Berbers of the central Maghrib against the caliphs' governors.",
          "icon = martial_positive", "martial = 2", "same_culture_opinion = 5")], "Sufrism"),
    # --- Islam: Shia and others
    "ismaili": ("islamic", "islam_hamsa_02", [], [
        g("Isma'il ibn Ja'far", "The son of Ja'far al-Sadiq through whom the Seveners trace the hidden line of the imams.",
          "icon = learning_positive", "learning = 2", "monthly_piety_gain_mult = 0.1"),
        g("Al-Mu'izz li-Din Allah", "The Fatimid caliph who conquered Egypt and founded Cairo, the Victorious City.",
          "icon = prestige_positive", "monthly_prestige = 0.5", "stewardship = 1")], "Isma'ilism"),
    "nizari": ("islamic", "islam_zulfiqar_07", [], [
        g("Nizar ibn al-Mustansir", "The Fatimid heir passed over for his brother, in whom the Nizaris keep faith with the true line of the imams.",
          "icon = prestige_positive", "dynasty_opinion = 10", "learning = 1"),
        g("Hasan-i Sabbah", "The master of Alamut, who ruled from his mountain fortress with books and daggers.",
          "icon = intrigue_positive", "intrigue = 2", "hostile_scheme_phase_duration_add = -10")], "Nizarism"),
    "imami": ("islamic", "islam_rub_el_hizb_iranian_03", [], [
        g("Imam Ja'far al-Sadiq", "The sixth imam, teacher of jurists and scholars in Medina, whose school is the law of the Twelvers.",
          "icon = learning_positive", "learning = 2", "monthly_learning_lifestyle_xp_gain_mult = 0.1"),
        g("Imam Ali al-Rida", "The eighth imam, named heir by al-Ma'mun and buried at Mashhad, the shrine of Khorasan.",
          "icon = diplomacy_positive", "diplomacy = 2", "monthly_piety = 0.3")], "Imamism"),
    "zayidi": ("islamic", "islam_khatim_05", [], [
        g("Zayd ibn Ali", "The grandson of Husayn who rose against the Umayyads at Kufa, holding that the true imam is the one who fights injustice.",
          "icon = prowess_positive", "prowess = 3", "monthly_piety_gain_mult = 0.1"),
        g("Al-Hadi ila'l-Haqq", "Yahya ibn al-Husayn, the first Zaydi imam of Yemen, who came to Sa'da to make peace among the tribes.",
          "icon = stewardship_positive", "stewardship = 2", "vassal_opinion = 5")], "Zayidism"),
    "hafizi": ("islamic", "islam_zulfiqar_shield_04", [], [
        g("Al-Mustansir", "The Fatimid caliph of the longest reign, who saw the great famine and the restoration of Egypt by Badr al-Jamali.",
          "icon = stewardship_positive", "stewardship = 2", "domain_tax_mult = 0.05"),
        g("Al-Hafiz li-Din Allah", "The regent who took the caliphate himself, and whose followers defend the reigning caliph above all.",
          "icon = prestige_positive", "liege_opinion = 10", "monthly_prestige = 0.3")], "Hafizi"),
    "alawite": ("islamic", "islam_rub_el_hizb_01", [], [
        g("Ibn Nusayr", "The companion of the eleventh imam who taught the hidden meaning of the faith, from whom the Nusayris are named.",
          "icon = intrigue_positive", "intrigue = 2", "learning = 1"),
        g("Al-Khasibi", "The teacher who organised the Nusayri community at Aleppo under the Hamdanids.",
          "icon = learning_positive", "learning = 2", "mountains_advantage = 3")], "Alawism"),
    "alevi": ("islamic", "islam_rub_el_hizb_floral_08", [], [
        g("Hajji Bektash Veli", "The saint of Khorasan who came to Anatolia and taught love, tolerance and the four gates of the path.",
          "icon = diplomacy_positive", "diplomacy = 2", "different_faith_opinion = 10"),
        g("Ahmad Yasawi", "The Turkic Sufi of Turkestan, who sang his wisdom in the Turks' own tongue.",
          "icon = learning_positive", "same_culture_opinion = 5", "monthly_piety_gain_mult = 0.1")], "Alevism"),
    "ghulat": ("islamic", "islam_rub_el_hizb_knot_06", [], [
        g("Abu'l-Khattab", "The disciple of Ja'far al-Sadiq who taught the divinity of the imams and died fighting in Kufa.",
          "icon = prowess_positive", "prowess = 2", "monthly_piety_gain_mult = 0.1"),
        g("Al-Mughira ibn Sa'id", "The Kufan teacher of the hidden light of the imams, who promised the return of the Mahdi.",
          "icon = intrigue_positive", "intrigue = 2", "stress_loss_mult = 0.1")], "Ikhtilafism"),
    "qarmatian": ("islamic", "islam_khatim_filled_09", [], [
        g("Hamdan Qarmat", "The Isma'ili missionary of the Sawad who gave the Qarmatians their name and their communities.",
          "icon = stewardship_positive", "stewardship = 2", "popular_opinion_add = 5"),
        g("Abu Tahir al-Jannabi", "The Qarmatian lord of Bahrain who sacked Mecca and carried off the Black Stone.",
          "icon = dread_positive", "dread_baseline_add = 10", "attacker_advantage = 2")], "Qarmatianism"),
    "druze": ("islamic", "islam_druze", [], [
        g("Hamza ibn Ali", "The teacher who proclaimed the unity of God in the time of al-Hakim and wrote the Epistles of Wisdom.",
          "icon = learning_positive", "learning = 2", "monthly_piety_gain_mult = 0.1"),
        g("Al-Hakim bi-Amr Allah", "The Fatimid caliph who rode out into the Muqattam hills one night and never came back, awaited by the Druze.",
          "icon = prestige_positive", "monthly_prestige = 0.5", "intrigue = 1")], "Druze"),
    # --- Judaism
    "davidic_jud": ("jewish", "jud_davidic", [], [
        g("Zadok the Priest", "The high priest who anointed Solomon, from whose line the Zadokites take their name and their right.",
          "icon = learning_positive", "monthly_piety_gain_mult = 0.15", "vassal_opinion = 5"),
        g("Ezra the Scribe", "The priest who brought the Law back from Babylon and read it to the people at the Water Gate.",
          "icon = learning_positive", "learning = 2", "clergy_opinion = 10")], "Second Temple Judaism"),
    "jud_ark": ("jewish", "jud_ark", [], [
        g("Bezalel", "The craftsman filled with the spirit of God, who made the Ark, the menorah and the tabernacle.",
          "icon = stewardship_positive", "stewardship = 2", "build_speed = -0.1"),
        g("Aaron the High Priest", "The brother of Moses, first high priest, keeper of the Ark and of the rod that budded.",
          "icon = learning_positive", "monthly_piety_gain_mult = 0.15", "learning = 1")], "Aron Habrit"),
    "jud_sabaoth": ("jewish", "jud_sabaoth", [], [
        g("Yehoshua bin Nun", "Joshua, who led Israel across the Jordan and brought down the walls of Jericho.",
          "icon = martial_positive", "martial = 2", "attacker_advantage = 3"),
        g("Gideon", "The judge who beat the Midianites with three hundred men, trumpets and torches.",
          "icon = martial_positive", "martial = 2", "knight_limit = 1")], "Sabaothism"),
    "jud_zion": ("jewish", "custom_faith_burning_bush", [], [
        g("Nehemiah", "The cupbearer of the Persian king who rebuilt the walls of Jerusalem in fifty-two days.",
          "icon = stewardship_positive", "stewardship = 2", "build_speed = -0.1"),
        g("Yehezkel HaNavi", "Ezekiel, the prophet of the exile, who saw the dry bones live and the new Temple measured.",
          "icon = learning_positive", "learning = 2", "stress_loss_mult = 0.1")], "Khawdash Siyun"),
    "rabbinism": ("jewish", "rabbinism", [], [
        g("Hillel the Elder", "The sage of Babylon and Jerusalem who taught the whole Torah standing on one foot.",
          "icon = diplomacy_positive", "diplomacy = 2", "learning = 1"),
        g("Rabbi Yehuda HaNasi", "Judah the Prince, who gathered the oral law into the Mishnah.",
          "icon = learning_positive", "learning = 2", "monthly_learning_lifestyle_xp_gain_mult = 0.1")], "Rabbinism"),
    "merkabah": ("jewish", "merkabah", [], [
        g("Rabbi Akiva", "The shepherd who became the greatest of the sages, the only one of four to enter the Orchard and leave in peace.",
          "icon = learning_positive", "learning = 2", "stress_gain_mult = -0.1"),
        g("Rabbi Yishmael", "The high priest of the Hekhalot, who ascended through the seven palaces and saw the Throne.",
          "icon = learning_positive", "monthly_piety_gain_mult = 0.15", "learning = 1")], "Merkabah"),
    "karaism": ("jewish", "judaism_star_of_david", [], [
        g("Anan ben David", "The exilarch's heir who rejected the oral law and taught: search the Scripture well.",
          "icon = learning_positive", "learning = 2", "monthly_piety_gain_mult = 0.1"),
        g("Benjamin al-Nahawandi", "The Persian scholar who gave Karaism its name and its first great law books.",
          "icon = learning_positive", "monthly_learning_lifestyle_xp_gain_mult = 0.1", "learning = 1")], "Karaism"),
    "samaritan": ("jewish", "judaism_kuzar_4", [], [
        g("Baba Rabbah", "The great priest who restored the Samaritan synagogues and councils and defended Mount Gerizim.",
          "icon = stewardship_positive", "stewardship = 2", "vassal_opinion = 5"),
        g("Marqah", "The Samaritan sage whose Teaching and hymns are sung on Mount Gerizim.",
          "icon = learning_positive", "learning = 2", "stress_loss_mult = 0.1")], "Samaritanism"),
    "kabarism": ("jewish", "judaism_kuzar", [], [
        g("Bulan", "The Khazar king who heard the debate of the three faiths and chose the Law of Moses.",
          "icon = prestige_positive", "monthly_prestige = 0.5", "vassal_opinion = 5"),
        g("Obadiah", "The Khazar bek who built synagogues and schools and brought sages to teach the converts.",
          "icon = learning_positive", "learning = 2", "light_cavalry_damage_mult = 0.1")], "Kuzarism"),
    "haymanot": ("jewish", "judaism_kuzar_2", [], [
        g("Gudit", "The Jewish queen of Semien who overthrew the kings of Aksum, as the Beta Israel tell.",
          "icon = martial_positive", "martial = 2", "mountains_advantage = 3"),
        g("Abba Sabra", "The monk who joined the Beta Israel and taught them the monastic way and their prayers.",
          "icon = learning_positive", "learning = 2", "monthly_piety_gain_mult = 0.1")], "Haymanot"),
    "malabarism": ("jewish", "judaism_kuzar_3", [], [
        g("Joseph Rabban", "The leader of the Jews of Cranganore, granted the copper plates and the rights of a prince by the Chera king.",
          "icon = economy_positive", "domain_tax_mult = 0.05", "hinduism_religion_opinion = 10"),
        g("Benjamin of Tudela", "The traveller from Navarre who visited the Jewish communities from Spain to the Indies and wrote what he saw.",
          "icon = diplomacy_positive", "character_travel_safety_mult = 0.2", "diplomacy = 1")], "Malabarism"),
    # --- Gnostic (dualism)
    "manichean": ("gnostic", "manichean", [], [
        g("The Father of Greatness", "The King of the Paradise of Light, from whom the light came forth to battle the darkness.",
          "icon = prestige_positive", "monthly_prestige = 0.5", "monthly_piety_gain_mult = 0.1"),
        g("Jesus the Splendour", "The radiant Jesus who woke Adam and showed him the light trapped in his body.",
          "icon = learning_positive", "learning = 2", "christianity_religion_opinion = 10")], "Manichaeism"),
    "mingism": ("gnostic", "mingism", [], [
        g("Mingzun", "The Radiant Venerable of the Chinese Manichaeans, to whom the faithful await the coming of the Kingdom of Light.",
          "icon = prestige_positive", "monthly_prestige_gain_mult = 0.15", "stress_loss_mult = 0.1"),
        g("Yishu Fo", "Jesus the Buddha of Light, honoured in the Chinese Manichaean hymns.",
          "icon = learning_positive", "learning = 2", "different_faith_opinion = 10")], "Mingism"),
    "mand_ruha": ("gnostic", "mand_ruha", [], [
        g("Rūha d-Qudša", "The Spirit of the lower world, mother of the planets, whom her cult worships as the Holy Spirit.",
          "icon = intrigue_positive", "intrigue = 2", "fertility = 0.15"),
        g("Ur", "Ruha's son, the dragon king of darkness, lord of the black waters.",
          "icon = dread_positive", "dread_baseline_add = 10", "prowess = 2")], "Rūha d-Qudšai"),
    "mani_ahriman": ("gnostic", "mani_ahriman", [], [
        g("Ahriman", "The King of Darkness of the Manichaeans, whom his cult worships as the true master of the world.",
          "icon = dread_positive", "dread_baseline_add = 10", "monthly_dread = 0.2"),
        g("Ashaqlun", "The demon prince who swallowed the light and begot the first man to imprison it.",
          "icon = intrigue_positive", "intrigue = 2", "hostile_scheme_phase_duration_add = -10")], "Ahrimanism"),
    "mani_germanic": ("gnostic", "mani_germanic", [], [
        g("Wulfila the Teacher", "Wulfila as the Wulfilists honour him, the teacher who gave the Goths their letters and their faith.",
          "icon = learning_positive", "learning = 2", "same_culture_opinion = 5"),
        g("Baldr the Shining", "The fair god of the North, the trapped light the Wulfilists see in the world, who will return.",
          "icon = diplomacy_positive", "diplomacy = 2", "general_opinion = 5")], "Wulfilism"),
    "mani_norse": ("gnostic", "mani_norse", [], [
        g("Heimdallr", "The white god, watchman of the rainbow bridge, who sees the light in all things and sounds the horn at the end.",
          "icon = martial_positive", "defender_advantage = 3", "martial = 1"),
        g("Mímir", "The wise head beneath the world tree, whose well holds the knowledge Odin paid an eye for.",
          "icon = learning_positive", "learning = 2", "monthly_learning_lifestyle_xp_gain_mult = 0.1")], "Ginungstrú"),
    "mani_slavic": ("gnostic", "mani_slav", [], [
        g("Dragomir", "The Manichaean priest who preached to the Slavs and joined the light and darkness to their old gods.",
          "icon = learning_positive", "learning = 2", "popular_opinion_add = 5"),
        g("Belobog", "The White God, giver of good fortune, the light that wars against Chernobog.",
          "icon = economy_positive", "domain_tax_mult = 0.05", "health = 0.15")], "Dragomirism"),
    "mandaeism": ("gnostic", "mandaean", [], [
        g("Manda d-Hayyi", "Knowledge of Life, the messenger of the light who comes down to save the souls of the Mandaeans.",
          "icon = learning_positive", "learning = 2", "monthly_piety_gain_mult = 0.1"),
        g("Shitil", "Seth as the Mandaeans know him, whose pure soul was the first to rise to the world of light.",
          "icon = health_positive", "health = 0.25", "stress_loss_mult = 0.1")], "Mandaeism"),
    "priscillianism": ("gnostic", "priscillianism", [], [
        g("Priscillian of Ávila", "The ascetic bishop of Ávila, the first heretic put to death by Christians, honoured in Gallaecia as a martyr.",
          "icon = learning_positive", "monthly_piety_gain_mult = 0.15", "stress_gain_mult = -0.1"),
        g("Instantius", "The bishop who stood with Priscillian before the councils of Bordeaux and Trier, and went into exile for him.",
          "icon = diplomacy_positive", "diplomacy = 2", "liege_opinion = 10")], "Priscillianism"),
    "sabianism": ("gnostic", "sabian", [], [
        g("Hermes Trismegistus", "Thrice-great Hermes, whom the Sabians of Harran honour as their prophet and the teacher of the stars.",
          "icon = learning_positive", "learning = 2", "monthly_learning_lifestyle_xp_gain_mult = 0.1"),
        g("Agathodaemon", "The good spirit, the Sabians' second prophet, guardian of the world's angelic caretakers.",
          "icon = health_positive", "health = 0.15", "domain_tax_mult = 0.05")], "Sabianism"),
    "cainitism": ("gnostic", "cainitism", [], [
        g("Cain", "The first son of Eve, whom the Cainites honour as the first victim of the Demiurge.",
          "icon = prowess_positive", "prowess = 3", "dread_baseline_add = 5"),
        g("Judas Iscariot", "The disciple whom the Cainites say alone knew the truth and freed the Saviour from the body.",
          "icon = intrigue_positive", "intrigue = 2", "hostile_scheme_phase_duration_add = -10")], "Cainitism"),
    "valentinianism": ("gnostic", "valentinianism", ["patron_god_gnostic_deity_07"], [
        g("Ptolemy the Gnostic", "Valentinus' pupil, who wrote the Letter to Flora on the three parts of the Law.",
          "icon = learning_positive", "learning = 1", "diplomacy = 1")], "Valentinianism"),
    "sethianism": ("gnostic", "sethianism", ["patron_god_gnostic_deity_03"], [
        g("Norea", "The sister and wife of Seth, who burned Noah's ark three times and cried to the Light for rescue.",
          "icon = intrigue_positive", "intrigue = 2", "fertility = 0.1")], "Sethianism"),
    # --- Sinitic: Confucianism (confucian_faith) and Taoism
    "daoxue": ("sinitic", "daoxue", [], [
        g("Zhou Dunyi", "The scholar of the Diagram of the Supreme Ultimate, who loved the lotus that grows clean from the mud.",
          "icon = learning_positive", "learning = 2", "stress_loss_mult = 0.1"),
        g("Han Yu", "The Tang essayist who defended the Way of the sages against Buddhism and Daoism and called for a return to the ancient style.",
          "icon = diplomacy_positive", "diplomacy = 2", "same_culture_opinion = 5")], "Daoxue"),
    "jingxue": ("sinitic", "jingxue", [], [
        g("Zheng Xuan", "The Han master who wrote commentaries on all the classics and reconciled their schools.",
          "icon = learning_positive", "learning = 2", "monthly_learning_lifestyle_xp_gain_mult = 0.1"),
        g("Kong Yingda", "The descendant of Confucius who edited the Correct Meanings of the Five Classics for the Tang examinations.",
          "icon = stewardship_positive", "stewardship = 2", "vassal_opinion = 5")], "Jingxue"),
    "indoh_confucian": ("sinitic", "indohelen_confucian", [], [
        g("Konphosios", "Confucius as the Hellenes of the East call him, the sage whose teaching Empress Alexandra I brought into the Greek world.",
          "icon = learning_positive", "learning = 2", "different_culture_opinion = 5"),
        g("Empress Alexandra I", "The Hellenic empress who welcomed the teachings of Konphosios into her court.",
          "icon = prestige_positive", "monthly_prestige = 0.5", "vassal_opinion = 5")], "Konphosianism"),
    "zhengyi": ("sinitic", "taoism", [], [
        g("Zhang Daoling", "The first Celestial Master, who received the covenant of the Orthodox One from Lord Lao on Crane-Call Mountain.",
          "icon = learning_positive", "monthly_piety_gain_mult = 0.15", "health = 0.15"),
        g("Zhang Lu", "The Celestial Master who ruled Hanzhong as a Daoist state, with free inns for travellers and mercy for the penitent.",
          "icon = stewardship_positive", "stewardship = 2", "popular_opinion_add = 5")], "Zhengyi"),
    "shangqing": ("sinitic", "shangqing", [], [
        g("Lady Wei Huacun", "The Daoist woman of the Jin who returned as an immortal to reveal the scriptures of Highest Clarity.",
          "icon = learning_positive", "learning = 2", "life_expectancy = 3"),
        g("Tao Hongjing", "The hermit of Mount Mao, the 'prime minister in the mountains', who edited the Shangqing scriptures and the pharmacopoeia.",
          "icon = health_positive", "health = 0.25", "learning = 1")], "Shangqing"),
    "quanzhen": ("sinitic", "quanzhen", [], [
        g("Wang Chongyang", "The founder of Complete Perfection, who lived in a grave he called the Tomb of the Living Dead.",
          "icon = learning_positive", "stress_loss_mult = 0.15", "learning = 1"),
        g("Qiu Chuji", "The master who crossed the steppe to counsel the Great Khan and saved many lives with his words.",
          "icon = diplomacy_positive", "diplomacy = 2", "character_travel_safety_mult = 0.2")], "Quanzhen"),
}

# ---------------------------------------------------------------- helpers
touched = []


def edit(rel, fn):
    p = MOD / rel
    raw = p.read_bytes()
    bom = raw[:3] == b"\xef\xbb\xbf"
    t = raw.decode("utf-8-sig")
    n = "\r\n" if "\r\n" in t else "\n"
    new = fn(t, n)
    if new != t:
        touched.append(rel)
        if CHECK:
            print("  would edit", rel)
            return
        b = BACKUP / rel
        if not b.exists():
            b.parent.mkdir(parents=True, exist_ok=True)
            shutil.copy2(p, b)
        p.write_text(("\ufeff" if bom else "") + new, encoding="utf-8", newline="")
        print("  edited", rel)


def item(k, n, lst="patron_gods"):
    # rite gods go to their own list, rite_patron_gods, shown as a separate panel (2026-11-24)
    return f"\t\t\tadd_to_variable_list = {{{n}\t\t\t\tname = {lst}{n}\t\t\t\ttarget = flag:{k}{n}\t\t\t}}{n}"


def faith_block_span(t, fam):
    """(start, end) of the GUI if-block for the faith pantheon <fam>_patrons."""
    m = re.search(r"\t\tif ?= ?\{\s*limit = \{\s*scope:faith = \{\s*has_doctrine_parameter = " + fam + r"_patrons\b", t)
    assert m, fam
    d, j = 0, t.index("{", m.start())
    while True:
        if t[j] == "{":
            d += 1
        elif t[j] == "}":
            d -= 1
            if d == 0:
                return m.start(), j + 1
        j += 1


def rite_keys(rite, cfg):
    fam, icon, moved, new, _ = cfg
    return [f"patron_god_rite_{rite}_deity_{i:02d}" for i in range(1, len(new) + 1)]


def faith_extra_keys(fam, t_gui):
    # continue the faith family's numbering after its highest existing deity
    have = [int(x) for x in re.findall(r"patron_god_" + fam + r"_deity_(\d+)\b", t_gui)]
    start = max(have) + 1
    return start


# ---------------------------------------------------------------- steps
def step_group(t, n):
    if "lux_rite_pantheon = {" in t:
        return t
    blk = (f"lux_rite_pantheon = {{ # LUX 2026-11-24: rite gods for the Patron Gods tab, separate from the faith's pantheon{n}"
           f"\tcategory = lux_pantheon{n}\tdoctrine_lock = rite{n}\tis_available_on_create = {{{n}\t\talways = no{n}\t}}{n}}}{n}{n}")
    i = t.index("lux_doctrine_soul = {")
    return t[:i] + blk + t[i:]


def doctrine_block(dkey, param, religion):
    return (f"{dkey} = {{\n\tdoctrine_group_type = lux_rite_pantheon\n\ticon = lux_doctrine_pantheon_archaic\n"
            f"\tpiety_cost = {{\n\t\tvalue = 0\n\t}}\n\tcan_pick = {{\n\t\treligion_tag = {religion}\n\t}}\n"
            f"\tparameters = {{\n\t\t{param} = yes\n\t}}\n}}\n\n")


FAMILY_RELIGION = {"slavic": "slavic_religion", "kemetic": "kemetic_religion", "canaanite": "canaanite_religion",
                   "sabaean_arab": "sabaean_arab_religion", "baltic": "baltic_religion", "anatolian": "anatolian_religion",
                   "norse": "germanic_religion", "finno_ugric": "finno_ugric_religion",
                   # second pass (2026-11-24)
                   "hellenic": "hellenism_religion", "celtic": "celtic_religion", "roman": "roman_religion",
                   "mithras": "mithras_religion", "steppe": "tengrism_religion", "neoplatonic": "neoplatonic_religion",
                   "zalmoxian": "zalmoxian_religion", "indo_hellenic": "indo_hellenic_religion",
                   # third pass (2026-11-24)
                   "solar": "solar_religion", "dharmic": "hinduism_religion",
                   "zoroastrian": "zoroastrianism_religion", "illyrian": "illyrian_religion",
                   # fifth pass (2026-11-24): Christian rites; patrons are saints and teachers, not gods
                   "christian": "christianity_religion",
                   # sixth pass (2026-11-24)
                   "islamic": "islam_religion", "jewish": "judaism_religion", "gnostic": "dualism_religion",
                   "sinitic": "confucianism_religion"}

# Rites whose religion differs from their family's (the Sinitic pantheon spans Confucianism and Taoism)
RITE_RELIGION = {"zhengyi": "taoism_religion", "shangqing": "taoism_religion", "quanzhen": "taoism_religion"}


def step_doctrines(t, n):
    add = ""
    for rite, cfg in RITES.items():
        dkey = f"lux_rite_pantheon_{rite}"
        if f"{dkey} = {{" not in t:
            add += doctrine_block(dkey, f"rite_{rite}_patrons", RITE_RELIGION.get(rite, FAMILY_RELIGION[cfg[0]]))
    # Mari moves to the rite group, so it no longer replaces the Finno-Ugric doctrine
    t = t.replace("lux_doctrine_pantheon_mari = {\n\tdoctrine_group_type = lux_doctrine_pantheon\n".replace("\n", n),
                  "lux_doctrine_pantheon_mari = {\n\tdoctrine_group_type = lux_rite_pantheon\n".replace("\n", n))
    t = t.replace("\tcan_pick = {\n\t\treligion_tag = finno_ugric_religion\n\t}\n\tcharacter_modifier = {\n\t\tname = lux_doctrine_pure_effect\n\t\topinion_of_different_faith = -5\n\t}\n\tparameters = {\n\t\tmari_patrons = yes".replace("\n", n),
                  "\tcan_pick = {\n\t\treligion_tag = finno_ugric_religion\n\t}\n\tparameters = {\n\t\tmari_patrons = yes".replace("\n", n))
    if add:
        t = t.rstrip() + n + n + "# LUX 2026-11-24: rite pantheons (group lux_rite_pantheon), one per rite; see tools/patch_day/rite_pantheons.py" + n + add.replace("\n", n)
    return t


def step_doctrine_loc(t, n):
    if " lux_rite_pantheon_name:" not in t:
        a = re.search(r"^ lux_doctrine_pantheon_name:[^\n]*\n", t, re.M)
        t = t[:a.end()] + f' lux_rite_pantheon_name: "Rite Patrons"{n}' + t[a.end():]
    for rite, cfg in RITES.items():
        d = f"lux_rite_pantheon_{rite}"
        if f" {d}_name:" not in t:
            a = re.search(r"^ lux_doctrine_pantheon_kemetic_desc:[^\n]*\n", t, re.M)
            t = t[:a.end()] + f' {d}_name: "Patrons of {cfg[4]}"{n} {d}_desc: "Followers of this rite may choose its own patron gods as well as those of the whole faith."{n}' + t[a.end():]
    return t


def rite_files():
    return sorted((MOD / "common/religion/rite_types").glob("*.txt"))


def step_rites(t, n):
    for rite in RITES:
        m = re.search(r"(?m)^" + re.escape(rite) + r" = \{", t)
        if not m:
            continue
        # end of the rite block
        d, j = 0, m.end() - 1
        while True:
            if t[j] == "{":
                d += 1
            elif t[j] == "}":
                d -= 1
                if d == 0:
                    break
            j += 1
        body = t[m.start():j]
        dkey = f"lux_rite_pantheon_{rite}"
        if dkey in body:
            continue
        # indentation varies between files: follow the block's own
        dm = re.search(r"(?m)^([ \t]+)doctrines = \{[ \t]*(#[^\r\n]*)?" + re.escape(n), body)
        if dm:
            pos = m.start() + dm.end()
            t = t[:pos] + f"{dm.group(1)}\t{dkey} # LUX: rite pantheon{n}" + t[pos:]
        else:
            fm = re.search(r"(?m)^([ \t]+)faith = \w+[^\r\n]*" + re.escape(n), body)
            assert fm, rite
            ind = fm.group(1)
            pos = m.start() + fm.end()
            t = t[:pos] + f"{ind}doctrines = {{{n}{ind}\t{dkey} # LUX: rite pantheon{n}{ind}}}{n}" + t[pos:]
    return t


def step_gui(t, n):
    # 1) Mari: drop the NAND that hid the Finno-Ugric gods from Mari followers
    nand = ("\t\t\t\tNAND = {\n\t\t\t\t\tscope:faith = root.faith\n\t\t\t\t\troot.rite = {\n"
            "\t\t\t\t\t\trite_has_parameter = mari_patrons\n\t\t\t\t\t}\n\t\t\t\t}\n").replace("\n", n)
    t = t.replace(nand, "")
    # 2) moved gods leave their faith block
    for rite, (fam, icon, moved, new, _) in RITES.items():
        for k in moved:
            s, e = faith_block_span(t, fam)
            blk = t[s:e]
            it = item(k, n)
            if it in blk:
                t = t[:s] + blk.replace(it, "", 1) + t[e:]
    # 3) new faith-wide gods join their faith block
    for fam, (icon, start, gods) in FAITH_EXTRAS.items():
        s, e = faith_block_span(t, fam)
        blk = t[s:e]
        if f"# LUX faith extras {fam}" in blk:
            continue
        keys = [f"patron_god_{fam}_deity_{i:02d}" for i in range(start, start + len(gods))]
        close = blk.rindex("\t\t}")
        blk = blk[:close] + f"\t\t\t# LUX faith extras {fam}{n}" + "".join(item(k, n) for k in keys) + blk[close:]
        t = t[:s] + blk + t[e:]
    # 4) rite blocks: faith gods + the player's own rite gods (only when viewing your own faith)
    for rite, cfg in RITES.items():
        param = f"rite_{rite}_patrons"
        if f"rite_has_parameter = {param}" in t:
            continue
        keys = cfg[2] + rite_keys(rite, cfg)
        blk = (f"\t\tif = {{ # rite gods: {cfg[4]}{n}\t\t\tlimit = {{{n}\t\t\t\tscope:faith = root.faith{n}"
               f"\t\t\t\troot.rite = {{{n}\t\t\t\t\trite_has_parameter = {param}{n}\t\t\t\t}}{n}\t\t\t}}{n}"
               + "".join(item(k, n, "rite_patron_gods") for k in keys) + f"\t\t}}{n}")
        j = t.index("clear_patron_god_list = {")
        k = t.rindex("\t}" + n + "}", 0, j)
        t = t[:k] + blk + t[k:]
    return t


def all_new(t_gui):
    """[(key, icon, god)] for every new god (faith extras + rite gods)."""
    out = []
    for fam, (icon, start, gods) in FAITH_EXTRAS.items():
        out += [(f"patron_god_{fam}_deity_{i:02d}", icon, gd) for i, gd in zip(range(start, start + len(gods)), gods)]
    for rite, cfg in RITES.items():
        out += [(k, cfg[1], gd) for k, gd in zip(rite_keys(rite, cfg), cfg[3])]
    return out


def main():
    edit("common/religion/doctrine_group_types/00_doctrine_group_types.txt", step_group)
    edit("common/religion/doctrine_types/20_lux_matrix_major_pantheon_doctrines.txt", step_doctrines)
    edit("localization/english/religion/faith_doctrines_rules_l_english.yml", step_doctrine_loc)
    for f in rite_files():
        edit(f.relative_to(MOD).as_posix(), step_rites)
    gui_rel = "common/scripted_guis/00_agot_patrons_scripted_gui.txt"
    edit(gui_rel, step_gui)
    if CHECK:
        return
    gods = all_new((MOD / gui_rel).read_text(encoding="utf-8-sig"))
    keys = [k for k, _, _ in gods]

    def trig(t, n):
        missing = [k for k in keys if f"{k}_modifier" not in t]
        if missing:
            a = "\t\thas_character_modifier = patron_god_kemetic_deity_07_modifier" + n
            assert a in t
            t = t.replace(a, a + "".join(f"\t\thas_character_modifier = {k}_modifier{n}" for k in missing), 1)
        return t
    edit("common/scripted_triggers/00_patron_religious_triggers.txt", trig)

    def mods(t, n):
        out = "".join(f"{n}{k}_modifier = {{ # {gd[0]}{n}\t{gd[2].replace(chr(10), n)}{n}}}{n}"
                      for k, _, gd in gods if f"{k}_modifier = {{" not in t)
        return t.rstrip() + n + out if out else t
    edit("common/modifiers/LR_patron_god_modifiers.txt", mods)

    def icons(t, n):
        out = "".join(f"{n}{k}_icon = {{{n}\tgroup = culture_group_civic{n}\tculture_era = culture_era_early_medieval{n}"
                      f"\ticon = \"gfx/interface/icons/faith/{ic}.dds\"{n}{n}\tpotential = {{{n}\t\talways = no{n}\t}}{n}}}{n}"
                      for k, ic, _ in gods if f"{k}_icon = {{" not in t)
        return t.rstrip() + n + out if out else t
    edit("common/culture/innovations/LR_patron_icon_innovations.txt", icons)

    def names(t, n):
        new = [(k, gd) for k, _, gd in gods if f" {k}:" not in t]
        if not new:
            return t
        blk = f" #Rite and faith-extra gods (rite_pantheons.py){n}" + "".join(f' {k}: "{gd[0]}"{n}' for k, gd in new) + n
        a = " #Hinduism"
        assert a in t
        return t.replace(a, blk + a, 1)
    edit("localization/english/religion/patron_gods_l_english.yml", names)

    def guiloc(t, n):
        new = [(k, gd) for k, _, gd in gods if f" {k}_desc:" not in t]
        if not new:
            return t
        return t.rstrip() + n + COMMENT + n + "".join(f' {k}_icon:0 "${k}$"{n} {k}_desc:0 "{gd[1]}"{n}' for k, gd in new)
    edit("localization/english/LR_patron_gods_gui_l_english.yml", guiloc)

    def modloc(t, n):
        new = [k for k in keys if f" {k}_modifier:" not in t]
        if not new:
            return t
        a = re.search(r"^ patron_god_roman_deity_01_modifier:", t, re.M)
        return t[:a.start()] + "".join(f' {k}_modifier: "${k}$"{n}' for k in new) + t[a.start():]
    edit("localization/english/LR_loc_gaps_l_english.yml", modloc)

    print(f"{len(gods)} new gods, {sum(len(c[2]) for c in RITES.values())} moved to rites, {len(RITES)} rites")


if __name__ == "__main__":
    main()
