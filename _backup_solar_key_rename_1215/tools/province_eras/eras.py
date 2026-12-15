"""LR 2026-12-13: province culture/faith before 1066 -- the data tables read by province_eras.py.

Year = LR year (AD + 5000). A region is a de jure kingdom (k_base_*) or empire (e_base_*) key.
Change dates here and re-run province_eras.py --write; the generator undoes its own earlier output first.
"""

# ---------------------------------------------------------------- cultures
# Layer 1: before a culture's `created` date, use a parent (chain). Applied only when created <= ETHNO_LAST.
ETHNO_LAST = (6020, 1, 1)          # Cameron 12-13: 936 may change; 1020 and 1066 stay
# parent picked when the culture file lists several, or has none
PARENT = {
    "greek": "hellenistic", "visigothic": "gothic", "saxon": "old_saxon", "galatian": "phrygian",
    "romano_gothic": "western_roman", "gepid": "gothic", "vardian": "illyrian", "garbarian": "illyrian",
    "liburnian": "illyrian", "varangian": "norse", "norsegael": "norse", "taifal": "sarmatian",
    "aragonese": "basque", "bulgarian": "bolghar", "sicilian": "western_roman", "romano_briton": "brythonic",
    "afro_roman": "western_roman", "palmyrene": "assyrian", "egyptian_arab": "egyptian", "isaurian": "paleoluwian",
    "andalusian": "vandal", "gaelic": "irish", "herulian": "western_roman", "balhae": "goguryeo",
    "western_roman": "roman", "gallo_roman": "western_roman", "romano_hispanic": "western_roman",
    "lombard": "langobard", "ausones": "hellenistic", "cimmerian_hellenistic": "hellenistic",
    "sarmato_briton": "romano_briton", "kanuri": "sao", "goryeo": "silla", "jurchen": "mohe",
    "scottish": "cumbrian", "roman_slavic": "polish", "levantine": "assyrian", "maghrebi": "baranis",
}
# parents never picked by the automatic choice when another parent exists
GENERIC_PARENTS = {"hellenistic", "roman", "bedouin", "greek", "gothic", "western_roman", "norse"}

# Layer 2: era windows. start None = from the beginning (the province's new top-level value).
# map: {1066-era value (after layer 1): ancient value}; "*" = any other value; keep = values left alone.
G = "k_base_"
D = "d_base_"
AEGEAN = [G + k for k in ("hellas", "krete", "cyprus", "pergamon", "byzantium")]
ANATOLIA = [G + k for k in ("anatolia", "cilicia", "galatia", "pontus", "trebizond")]
ERAS = [
    # --- Achaemenid (to the Macedonian conquest, 4667-4675)
    dict(name="achaemenid_aegean", where=AEGEAN, start=None, end=(4675, 1, 1), map={"*": "athenian"}, keep=["armenian"]),
    dict(name="achaemenid_sparta", where=[G + "sparta"], start=None, end=(4675, 1, 1), map={"*": "spartan"}),
    dict(name="achaemenid_macedon", where=[G + "macedonia"], start=None, end=(4675, 1, 1), map={"*": "macedonian"}),
    dict(name="achaemenid_epirus", where=[G + "epirus"], start=None, end=(4675, 1, 1),
         map={"albanian": "illyrian", "gepid": "illyrian", "vardian": "illyrian", "ostrogothic": "illyrian", "*": "macedonian"}),
    dict(name="achaemenid_anatolia", where=ANATOLIA, start=None, end=(4675, 1, 1), map={"*": "paleoluwian"}, keep=["armenian"]),
    dict(name="achaemenid_levant", where=[G + "antiochia", G + "damascus", G + "amman"], start=None, end=(4675, 1, 1),
         map={"*": "aramaean"}, keep=["armenian", "hebrew"]),
    dict(name="achaemenid_judah", where=[G + "judah"], start=None, end=(4675, 1, 1), map={"*": "hebrew"}),
    dict(name="achaemenid_egypt", where=[G + "egypt"], start=None, end=(4675, 1, 1), map={"*": "ancient_egyptian"}, keep=["nubian", "butr"]),
    dict(name="achaemenid_kyrene", where=[G + "kyrene"], start=None, end=(4675, 1, 1), map={"*": "hellenistic"}, keep=["butr"]),
    dict(name="achaemenid_iran", where=["e_base_zagros", "e_base_pars", "e_base_khorasan"], start=None, end=(4675, 1, 1),
         map={"perso_hellenistic": "persian", "saka": "persian", "turkish": "persian", "varangian": "persian", "aghbanian": "persian"}),
    # --- Hellenistic and later: lands whose 1066 peoples arrived later
    dict(name="thrace", where=[G + "bulgaria"], start=None, end=(5046, 1, 1), map={"*": "thracian"}),
    dict(name="thrace_roman", where=[G + "bulgaria"], start=(5046, 1, 1), end=(5680, 1, 1), map={"*": "dacian"}),
    dict(name="achaemenid_sogdia", where=[G + "transoxiana", G + "syr_darya", G + "margiana"], start=None, end=(4675, 1, 1),
         map={"perso_hellenistic": "sogdian", "persian": "sogdian"}),
    dict(name="mesopotamia_arabs", where=[G + "mesopotamia"], start=None, end=(5640, 1, 1), map={"bedouin": "assyrian"}),
    dict(name="iran_turks", where=["e_base_zagros", "e_base_pars", "e_base_khorasan"], start=(4675, 1, 1), end=(5550, 1, 1),
         map={"saka": "persian", "turkish": "persian", "varangian": "persian"}),
    dict(name="central_asia_turks", where=[G + "transoxiana", G + "syr_darya", G + "oghuz_il"], start=None, end=(5550, 1, 1),
         map={"turkish": "sogdian", "karluk": "sogdian", "kipchak": "sogdian", "uyghur": "sogdian", "hepthalite": "sogdian"}),
    dict(name="khotan", where=[G + "khotan"], start=None, end=(5840, 1, 1), map={"uyghur": "tocharian"}),
    dict(name="indus_huns", where=["e_base_indus"], start=None, end=(5400, 1, 1), map={"alchon": "kashmiri"}),
    # --- Roman West
    dict(name="italy", where=["e_base_spqr"], start=None, end=(5418, 1, 1), map={"*": "roman"},
         keep=["hellenistic", "greek", "sardinian", "carthaginian"]),
    dict(name="italy_before_lombards", where=["e_base_spqr"], start=(5418, 1, 1), end=(5568, 1, 1),
         map={"langobard": "western_roman", "lombard": "western_roman", "herulian": "western_roman"}),
    dict(name="gaul_celtic", where=["e_base_north_gaul", "e_base_south_gaul"], start=None, end=(4950, 1, 1), map={"*": "gaulish"}, keep=["basque"]),
    dict(name="gaul_roman_n", where=["e_base_north_gaul"], start=(4950, 1, 1), end=(5480, 1, 1), map={"*": "roman"}, keep=["basque"]),
    dict(name="gaul_roman_s", where=["e_base_south_gaul"], start=(4950, 1, 1), end=(5418, 1, 1), map={"*": "roman"}, keep=["basque"]),
    dict(name="hispania_old", where=["e_base_spain"], start=None, end=(4800, 1, 1), map={"*": "lusitanian"}, keep=["basque"]),
    dict(name="hispania_roman", where=["e_base_spain"], start=(4800, 1, 1), end=(5418, 1, 1), map={"*": "roman"}, keep=["basque"]),
    dict(name="britain_old", where=[G + k for k in ("petty_anglia", "petty_deira", "petty_dumnonia", "petty_mercia", "petty_wessex",
                                                    "rheged", "wales", "magonsaete", "bernicia")],
         start=None, end=(5212, 1, 1), map={"*": "brythonic"}),
    dict(name="britain_roman", where=[G + k for k in ("petty_anglia", "petty_deira", "petty_dumnonia", "petty_mercia", "petty_wessex",
                                                      "rheged", "magonsaete", "bernicia")],
         start=(5212, 1, 1), end=(5450, 1, 1), map={"*": "romano_briton"}),
    dict(name="england_vikings", where=[G + "petty_deira", G + "bernicia", G + "petty_anglia"], start=(5450, 1, 1), end=(5865, 1, 1),
         map={"norse": "anglo_saxon", "danish": "anglo_saxon"}),
    dict(name="irish_sea_vikings", where=[G + "mann_the_isles", G + "ireland", G + "alba"], start=None, end=(5840, 1, 1),
         map={"norse": "irish", "norsegael": "irish"}),
    dict(name="scotland_vikings", where=[G + "scotland"], start=None, end=(5800, 1, 1), map={"norse": "pictish", "gaelic": "pictish", "irish": "pictish"}),
    dict(name="maghreb_pre_vandal", where=["e_base_maghreb"], start=None, end=(5429, 1, 1), map={"vandal": "baranis", "gothic": "baranis"}),
    dict(name="maghreb_pre_arab", where=["e_base_maghreb"], start=None, end=(5700, 1, 1), map={"maghrebi": "baranis"}),
    dict(name="carthage", where=[G + "kartaga"], start=None, end=(4855, 1, 1), map={"*": "carthaginian"}),
    dict(name="carthage_vandal_era", where=[G + "kartaga"], start=(5429, 1, 1), end=(5476, 1, 1), map={"*": "western_roman"}, keep=["vandal"]),
    dict(name="carthage_afro_roman", where=[G + "kartaga"], start=(5476, 1, 1), end=(5700, 1, 1), map={"*": "afro_roman"}, keep=["vandal"]),
    dict(name="carthage_africa", where=[G + "africa"], start=None, end=(4855, 1, 1), map={"*": "carthaginian"}, keep=["butr"]),
    dict(name="roman_carthage", where=[G + "kartaga"], start=(4855, 1, 1), end=(5429, 1, 1), map={"*": "roman"}),
    dict(name="roman_africa", where=[G + "africa"], start=(4855, 1, 1), end=(5429, 1, 1),
         map={"afro_roman": "roman", "western_roman": "roman"}),
    dict(name="carpathia_pre_avar", where=[G + "hungary"], start=None, end=(5560, 1, 1),
         map={"avar": "sarmatian", "serbian": "sarmatian", "slovien": "sarmatian", "croatian": "sarmatian"}),
    # --- ancient cultures (tools/ancient_cultures, 12-13); listed last so they win over the windows above
    dict(name="thrace_proper", where=[D + "thrace"], start=None, end=(5046, 1, 1), map={"*": "thracian"}),
    dict(name="thrace_colonies_old", where=["c_byzantion", "c_perinthos", "c_selymbria", "c_aenus", "c_kalliopolis"], start=None, end=(4675, 1, 1), map={"*": "athenian"}),
    dict(name="thrace_colonies", where=["c_byzantion", "c_perinthos", "c_selymbria", "c_aenus", "c_kalliopolis"], start=(4675, 1, 1), end=(5046, 1, 1), map={"*": "hellenistic"}),
    dict(name="bithynia", where=[D + "optimatoi"], start=None, end=(4675, 1, 1), map={"*": "thracian"}),
    dict(name="mysia", where=[D + "opsikion"], start=None, end=(4675, 1, 1), map={"*": "phrygian"}),
    dict(name="phrygia", where=[D + "phrygia"], start=None, end=(5300, 1, 1), map={"*": "phrygian"}),
    dict(name="galatia_before_gauls", where=[D + "bucellaria"], start=None, end=(4723, 1, 1), map={"*": "phrygian"}),
    dict(name="lydia", where=[D + "thracesia"], start=None, end=(4900, 1, 1), map={"*": "lydian"}),
    dict(name="caria", where=[D + "caria"], start=None, end=(4675, 1, 1), map={"*": "paleoluwian"}),
    dict(name="getae", where=[G + "warlord_roxolania", G + "warlord_dacia"], start=None, end=(5106, 1, 1), map={"*": "thracian"}),
    dict(name="roman_dacia", where=[G + "warlord_dacia"], start=(5106, 1, 1), end=(5560, 1, 1), map={"avar": "dacian", "hungarian": "dacian", "mogyer": "dacian"}),
    dict(name="babylonia", where=[D + "wasit", D + "kufa", D + "basra", D + "baghdad"], start=None, end=(5000, 1, 1),
         map={"*": "babylonian"}, keep=["armenian", "kurdish"]),
    dict(name="media", where=[G + "media", G + "atropatene"], start=None, end=(4754, 1, 1), map={"*": "median"}, keep=["armenian", "aghbanian", "kurdish"]),
    dict(name="bactria_old", where=[G + "bactria"], start=None, end=(4675, 1, 1), map={"*": "bactrian"}),
    dict(name="bactria", where=[G + "bactria"], start=(4675, 1, 1), end=(5100, 1, 1),
         map={"parthian": "bactrian", "sogdian": "bactrian", "persian": "bactrian", "afghan": "bactrian"}),
    dict(name="scythia", where=[G + "pontic_steppe", G + "maeotia", G + "caspian_steppe", G + "moldavia"], start=None, end=(4600, 1, 1),
         map={"*": "scythian"}, keep=["hellenistic", "greek"]),
    dict(name="sarmatia", where=[G + "pontic_steppe", G + "maeotia", G + "caspian_steppe", G + "moldavia"], start=(4600, 1, 1), end=(5370, 1, 1),
         map={"*": "sarmatian"}, keep=["hellenistic", "greek"]),
    # steppe after the Sarmatians (Moldavia keeps its Sarmatians, as in 1066): Huns, then Bulgars, then the Khazars until the Magyars (west) / Pechenegs (Caspian)
    dict(name="steppe_huns", where=[G + "pontic_steppe", G + "maeotia", G + "caspian_steppe"], start=(5370, 1, 1), end=(5460, 1, 1), map={"*": "hunnic"}, keep=["hellenistic", "greek", "gothic", "east_ostrogoth"]),
    dict(name="steppe_bulgars", where=[G + "pontic_steppe", G + "maeotia", G + "caspian_steppe"], start=(5460, 1, 1), end=(5650, 1, 1), map={"*": "bolghar"}, keep=["hellenistic", "greek", "gothic", "east_ostrogoth"]),
    dict(name="steppe_khazars_west", where=[G + "pontic_steppe", G + "maeotia"], start=(5650, 1, 1), end=(5830, 1, 1),
         map={"*": "khazar"}, keep=["hellenistic", "greek", "gothic", "east_ostrogoth"]),
    dict(name="steppe_khazars_east", where=[G + "caspian_steppe"], start=(5650, 1, 1), end=(5890, 1, 1),
         map={"*": "khazar"}, keep=["hellenistic", "greek", "gothic", "east_ostrogoth"]),
    dict(name="etruria", where=[D + "toscana"], start=None, end=(4720, 1, 1), map={"*": "etruscan"}),
    dict(name="oscan_italy", where=[D + k for k in ("samnium", "capua", "salerno", "valeria", "ancona", "apulia")], start=None, end=(4912, 1, 1),
         map={"*": "oscan"}, keep=["hellenistic"]),
    dict(name="magna_graecia", where=[D + "calabria", D + "sicily"], start=None, end=(4760, 1, 1), map={"*": "hellenistic"}, keep=["carthaginian"]),
    dict(name="cisalpine_gaul", where=[D + k for k in ("lombardia", "emilia", "piedmonte", "genoa", "flaminia")], start=None, end=(4810, 1, 1), map={"*": "gaulish"}),
    dict(name="celtiberia", where=[G + "castille", D + "leon", D + "asturias", G + "toledo", D + "aragon"], start=None, end=(4800, 1, 1),
         map={"*": "celtiberian"}, keep=["basque"]),
    dict(name="iberia_coast", where=[G + "valencia", D + "arranosia", G + "andalusia"], start=None, end=(4800, 1, 1),
         map={"*": "ancient_iberian"}, keep=["basque"]),
]

# ---------------------------------------------------------------- faiths
# Before the date a rite is not yet in that land; it falls back along RITE_PREV, then to the culture's old rite.
# Dates are capped at 5936.1.1 so the 936, 1020 and 1066 states stay the same.
RELIGION_FROM = {  # religion -> default date
    "christianity_religion": (5600, 1, 1), "islam_religion": (5700, 1, 1), "dualism_religion": (5280, 1, 1),
    "solar_religion": (5274, 1, 1), "mithras_religion": (5080, 1, 1), "neoplatonic_religion": (5250, 1, 1),
    "hypsistarian_religion": (4900, 1, 1), "indo_hellenic_religion": (4700, 1, 1), "bud_hellenic_religion": (4700, 1, 1),
}
# regional dates for Christianity / Islam (by empire, or a kingdom key that wins over its empire)
CHRISTIAN_FROM = {
    "e_base_spqr": 5320, "e_base_south_slavia": 5320, "e_base_byzantium": 5320, "e_base_pontus": 5320, "e_base_levant": 5320,
    "e_base_egypt": 5320, "e_base_maghreb": 5300, "e_base_mesopotamia": 5300, "e_base_abyssinia": 5340, "e_base_kush": 5550,
    "e_base_zagros": 5400, "e_base_pars": 5400, "e_base_spain": 5400, "e_base_south_gaul": 5400, "e_base_north_gaul": 5496,
    "e_base_britannia": 5450, "k_base_petty_anglia": 5600, "k_base_petty_deira": 5600, "k_base_petty_mercia": 5600,
    "k_base_petty_wessex": 5600, "k_base_bernicia": 5600, "e_base_germany": 5700, "e_base_west_slavia": 5900,
    "e_base_serindia": 5650, "e_base_khorasan": 5650, "e_base_dakshinapatha": 5100, "e_base_dravida": 5100,
    "e_base_caspian-pontic_steppe": 5600, "e_base_carpathia": 5936, "e_base_scandinavia": 5936, "e_base_russia": 5936,
}
ISLAM_FROM = {
    "e_base_arabia": 5632, "e_base_mesopotamia": 5640, "e_base_zagros": 5650, "e_base_pars": 5650, "e_base_khorasan": 5650,
    "e_base_serindia": 5750, "e_base_levant": 5900, "e_base_egypt": 5900, "e_base_kush": 5900, "e_base_maghreb": 5700,
    "e_base_spain": 5715, "e_base_spqr": 5830, "e_base_azania": 5800, "e_base_indus": 5715, "e_base_aparanta": 5715,
    "e_base_caspian-pontic_steppe": 5740,
}
RITE_FROM = {  # rite-level dates (a Christian blend also waits for its land's Christian date)
    "alexandros_rite": 4677, "solomonic_alexandros_rite": 5340, "hypsistarian_rite": 4900, "roman_caesar_cult_rite": 4974,
    "mithras_rite": 5080, "mithras_sol": 5274, "mani_mithras": 5280, "plato_pythagorean": 5200, "porphyryan": 5270,
    "plato_hindu": 5300, "plato_islam": 5700, "valentinianism": 5140, "sethianism": 5150, "cainitism": 5150, "mandaeism": 5100,
    "sabianism": 5100, "priscillianism": 5380, "mani_germanic": 5500, "mani_slavic": 5700, "mani_norse": 5850, "mani_ahriman": 5500,
    "mingism": 5700, "sol_norse_rite": 5850, "sol_slav_rite": 5700, "sol_islam_rite": 5650, "martinianism": 5370,
    "zal_mani": 5280, "tengri_mani": 5763, "tengri_bud": 5550, "tengri_ahriman": 5500, "tengri_rod": 5700, "kabarism": 5740,
    "mazdakism": 5490, "khurramism": 5800,
}
CHRISTIAN_BLENDS = {"celtic_christ", "norse_christ", "zal_christ", "mithras_christ", "plato_christ", "sol_christ_rite", "sol_victor_rite"}
# Buddhist schools, only in these lands (East Asia is left alone)
BUDDHIST_LANDS = {"e_base_indus", "e_base_ariana", "e_base_serindia", "e_base_khorasan", "e_base_pars", "e_base_aparanta",
                  "e_base_madhyadesha", "e_base_prachya", "e_base_dakshinapatha", "e_base_dravida"}
MAHAYANA = {"mahayana", "pundarika", "dhyana", "sukhavati", "avatamsaka", "vinaya", "yogacara", "maitreya"}
VAJRAYANA = {"vajrayana", "mantrayana", "lamaism", "acharya", "ari"}
RITE_PREV = {
    "mithras_christ": "mithras_rite", "mithras_sol": "mithras_rite", "mani_mithras": "mithras_rite",
    "plato_christ": "neoplato", "plato_islam": "neoplato", "plato_hindu": "neoplato", "porphyryan": "neoplato",
    "sol_christ_rite": "solar_imperial_rite", "sol_victor_rite": "solar_imperial_rite", "sol_mani_rite": "solar_imperial_rite",
    "sol_invictus_rite": "solar_imperial_rite", "celtic_christ": "celtic_pagan", "norse_christ": "norse_pagan",
    "zal_christ": "zal", "zal_mani": "zal", "tengri_mani": "tengri_pagan", "tengri_bud": "tengri_pagan",
    "tengri_ahriman": "tengri_pagan", "tengri_rod": "tengri_pagan", "solomonic_alexandros_rite": "alexandros_rite",
    "mazdakism": "mazdayasna", "khurramism": "mazdayasna", "martinianism": "celtic_pagan", "priscillianism": "endovellico",
    "mani_germanic": "german_pagan_rite", "mani_slavic": "slavic_pagan", "mani_norse": "norse_pagan",
    "sol_norse_rite": "norse_pagan", "sol_slav_rite": "slavic_pagan",
}
# the old rite of a culture (by culture, then heritage)
CULTURE_RITE = {
    "greek": "hellenic_pagan_rite", "paleoluwian": "luwian", "isaurian": "luwian", "palmyrene": "malakbel", "ausones": "roman_pagan",
    "basque": "basque_pagan", "yemeni": "almaqah", "ethiopian": "attar", "armenian": "urartuism", "georgian": "mazdayasna",
    "aghbanian": "mazdayasna", "dacian": "zal", "galatian": "cybele_rite", "hebrew": "davidic_jud", "hebrew_hellenistic": "davidic_jud",
    "tocharian": "mazdayasna", "nabatean": "hubal", "thracian": "zal", "phrygian": "cybele_rite", "lydian": "cybele_rite",
    "egyptian_hellenistic": "amun", "syrian_hellenistic": "hadad", "perso_hellenistic": "mazdayasna", "arab_hellenistic": "hubal",
    "cimmerian_hellenistic": "hellenic_pagan_rite", "swahili": "ngaiism_pagan", "east_bantu": "ngaiism_pagan", "japanese": "shinto",
}
HERITAGE_RITE = {
    "latin": "roman_pagan", "byzantine": "hellenic_pagan_rite", "hellenistic": "hellenic_pagan_rite", "ancient_greek": "hellenic_pagan_rite",
    "brythonic": "celtic_pagan", "goidelic": "celtic_pagan", "iberian": "endovellico", "frankish": "german_pagan_rite",
    "central_germanic": "german_pagan_rite", "west_germanic": "german_pagan_rite", "gothic": "german_pagan_rite",
    "ostrogothic": "german_pagan_rite", "visigothic": "german_pagan_rite", "vandalic": "german_pagan_rite", "suevic": "german_pagan_rite",
    "north_germanic": "norse_pagan", "arabic": "hubal", "berber": "berber_pagan", "egyptian": "amun", "east_african": "amun",
    "syriac": "hadad", "israelite": "davidic_jud", "phoenician": "hadad", "iranian": "mazdayasna", "illyrian": "illyrian_pagan",
    "albanian": "illyrian_pagan", "sarmatian": "zal", "vlach": "zal", "south_slavic": "slavic_pagan", "west_slavic": "slavic_pagan",
    "east_slavic": "slavic_pagan", "baltic": "baltic_pagan", "balto_finnic": "finnish_pagan", "volga_finnic": "finnish_pagan",
    "ugro_permian": "finnish_pagan", "turkic": "tengri_pagan", "mongolic": "tengri_pagan", "hunnic": "tengri_pagan",
    "magyar": "magyar_pagan", "indo_aryan": "smartism", "dravidian": "shaivism", "indo_hellenic": "indohelen",
    "chinese": "jingxue", "tibetan": "old_bon", "somalian": "waaqism_pagan", "caucasian": "mazdayasna", "tocharian": "mazdayasna",
}
CAP = (5936, 1, 1)
