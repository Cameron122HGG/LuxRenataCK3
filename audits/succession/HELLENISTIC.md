# Hellenistic monarchy rework

Open your independent ruler’s character window and select **Synedrion** beside GRADUS. Refresh the ledger after appointments. Household shows ranks, Synedrion shows the current vote, Satrapies identifies provincial contracts and vacancies, Royal Army shows supply status, and Succession lists children and contenders. Candidate support uses the game's appointment score within the realm. Consult the crown’s title panel for the complete candidate breakdown. Use Court Positions for minister appointments, Realm Laws for royal policy, and Decisions for the council, royal petitions and raising formations.

## Governments and inheritance

| Rank | Royal government | Subject government |
|---|---|---|
| Alexandrian Dynastic | Existing hereditary progression. A landed younger child can receive an appanage stipend. Royal Prerogative and sufficient resources unlock administrative reform. | Existing hereditary vassals retain their contracts until converted. |
| Alexandrian Administrative | Existing independent acclamation and later inheritance rules. An established empire may proclaim Basileia. | Standard appointment. Invest as Satrap moves an eligible direct governor onto the Basileia contracts. |
| Basileia | Royal Designation. One heir, with the eldest eligible child as fallback. | Merit civil appointments for Satrapeia, Oikonomia and Dyarchia. Military appointments for Strategia. |
| Kosmokratoria | Army acclamation. Royal designation adds 45 support, association adds 80, court rank adds 15 and royal command adds 20. These are additive and a dynast can lose. | The universal rank belongs to an independent sovereign. Subordinate administrations retain appointments. |

The [separate switch](../../common/scripted_triggers/LR_universal_switch_triggers.txt) enables Kosmokratoria acquisition and debug access. The other general universal switch stays off. Normal acquisition requires the independent holder of Alexander’s hegemony, the Hellenistic government path and LR’s existing Roman evolution DLC check. Disabling the acquisition switch alone does not depose existing rulers.

**Historical priority.** The historical titles, characters and dates are retained. The startup and succession hooks apply the new institutions to them. A separate Argead king and regent keep the historical regency. The two 4682 opening dates reserve the boy king for scripted setup. A united crown under Alexander or a restored Argead is eligible for ordinary royal government. The restoration clears obsolete ceremonial UI pointers. No historical minister or military rosters were invented.

## Playing the court

* Office and rank are distinct. Six new posts join the five existing Philoi. Annual court review gives unranked serving ministers the first grade. Confer Royal Rank promotes a courtier or vassal through five grades. Rank attaches to the patron’s crown. Senior grades participate in the council and can be nominated as protectors.
* The Synedrion counts each participating courtier or vassal once. A majority grants three years of support. A tie fails. The normal support threshold is 20 opinion. Royal petitions and fusion can reduce it to 5 for their beneficiaries. Companions resent Proskynesis and generally require 35. Absolute or universal authority allows a short override at a political cost.
* The six four-level policy groups cover authority, army, ceremony, provincial powers, cult and cultural policy. The lower ranks start with three groups. The highest levels require Kosmokratoria. Higher reforms and associated kingship require a mandate or exceptional legitimacy. Cult reforms also depend on earned epithets. Shrine benefits follow the founding dynasty while the relevant cult laws remain active.
* Crown Junior Sovereign uses an eligible adult child and a free diarchy slot. The junior sovereign exercises real diarchy powers. Name a Protector nominates a regent without replacing an active diarch. The historical Argead diarchy is separate.
* A weak succession with a hostile powerful vassal can trigger a disputed diadem. Possible outcomes include concessions, council recognition, military support, a claimant war or secession. During a severe imperial crisis, a ruler retaining a landed empire can agree to partition. This dissolves Alexander’s hegemony and releases hostile major subjects. The historical Successor Wars situation has priority and its one-time flags are not reset.

## Provinces and military leases

Provincial privileges are mutually exclusive contracts. Family nomination permits influence investment for an eligible kinsman. Recruitment, coinage, local worship, garrisons, patronage and embassies change provincial benefits and crown revenue or levies. Embassies grant a diplomatic benefit. They do not unlock independent foreign policy.

The seven named royal formations are unique worldwide. They require Royal Army or higher, control of their recruitment county, money, prestige and an eligible commander. Each receives two title regiments. The fleet is represented by a coastal guard and embarkation benefits from the Nauarchos. There is no separate naval combat simulation.

A direct Basileia governor of a Kosmokrator can receive the Dyarchia contract. **Post a Strategos** fills a separate regional command. Annual review attempts one unfilled posting per realm. Twelve reusable regional slots exist worldwide. The link is stored on both titles. Ending a divided contract or losing the province retires its separate regional office on review. A normal change of governor does not itself retire the command.

The military lease is a scripted reservation, like LR’s Roman system. The civil owner keeps the barony. A Phrourion adds one fort level, 35% garrison and 20% commander reinforcement at a 20% local tax cost. Supply depends on finding a free castle or city. The title and holding windows show the link. A commander who inherits land is replaced after succession resolves. An office without a valid successor can lapse. It must then be raised or posted again.

## Verification

Run from the mod root with Python and the installed CK3 game directory.

```powershell
python audits/succession/check_hellenistic.py
python audits/succession/audit.py 'D:/SteamLibrary/steamapps/common/Crusader Kings III/game'
```

The script checks cover all 19 command definitions and their garrison, transfer and lease references, 11 office definitions, 24 policy levels, five ledger tabs and the release gate. The succession audit includes 1,512 ordinary profiles, extra checks on both Argead configurations, appointment retention and hereditary-law exclusions. CK3-Tiger reported no errors or warnings mapped to the changed gameplay lines. Its English-only full run still reported 310 errors and 1,690 warnings elsewhere. Static checks do not run the engine.

### In-game acceptance checklist

1. Start in 4672, both 4682 variants and an independent successor kingdom. Check crown law, royal UI, realm government and the special Argead regency after three days and a month. Repeat the restoration with the switch off and on.
2. Convene the council on either side of a tied vote. Promote a Friend, change the patron by succession, enact laws and crown a junior sovereign. Verify their eligibility, diarchy powers, acclamation score and survival across reload.
3. Exercise each province type. Change a Strategia into Dyarchia. Check civilian appointment, independent command holder, title troops, lease, supply, governor death, commander death, inheritance of a county and eventual contract termination. Repeat an ordinary Roman legion and dux succession.
4. Exercise the recurring crisis options, including a failed army appeal, claimant war and voluntary dissolution. Verify the historical situation remains intact in another start.
5. Play through a generational AI simulation. Inspect ledger layout at multiple UI scales, appointment pools, revenue, council attendance, annual pulse cost and the rate at which successor realms fragment. Weights and prices are initial balance choices pending this test.

