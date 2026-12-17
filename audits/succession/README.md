# Lux Renata succession audit

16 December 2026 · Installed CK3 1.21.2 · Pre-change script reference `df4b26868`

See the [Hellenistic monarchy guide](HELLENISTIC.md) for the current royal and provincial changes, tests and limitations.

## What happened to Decayed Dominate?

`roman_sekretocracy_government` uses the administrative mechanic and merit. Its Roman bureaucracy flag qualifies **vassals** for the merit appointment pair. It does not identify a successor for the independent crown. Ordinary acclamation excludes merit. The single-heir adoption trigger permits an independent merit ruler, but the original startup condition asked for Primogeniture or a short list of historical exceptions. A second problem affects retained Eastern acclamation. Its retention exception could pass while its visibility condition failed. An empty panel alone cannot distinguish those two cases.

**Current implementation.** The independent Sekretocracy now uses Palace Election and the independent Patriciate uses Senatorial Succession. These replace the provisional oldest-child fallback and any retained Eastern acclamation on those two governments. Thematic and Ducatus governors continue by appointment. The Palace’s hereditary offices and military command title laws remain separate.

## Evidence and deliverables

| File | How to use it |
|---|---|
| [Government cross-reference](governments.csv) | All 147 keys, definition lines, admission conditions, flags, compatibility lists, pre-change and current candidates by role, history mentions and direct change counts |
| [Law catalog](laws.csv) | All 79 laws across succession groups, with startup, adoption, retention, passing, visibility, realm and title conditions, backend and differences against installed vanilla |
| [Profile results](profiles.csv) | One row per LR government, role and technology combination. Multiple matches appear in definition order |
| [Government changes](government-changes.csv) | 728 direct, literal change sites, including debug and fallback paths. Each row identifies the target and source line |
| [Scripted law changes](scripted-law-changes.csv) | 142 literal additions and removals in scripts and history. Parameterized grants need separate inspection |
| [Corrected CK3 script](corrections.patch) | Historical patch for the earlier succession fixes in 18 files. Later Hellenistic changes supersede parts of this snapshot. Do not reapply. The patch excludes unrelated edits, including a simultaneous date correction in Roman crown history |
| [Repeatable checks](audit.py) | Standard-library Python. Run from the mod root with the installed CK3 game folder as argument. Uses Git for the original law and trigger definitions |

```powershell
python audits/succession/audit.py 'D:/SteamLibrary/steamapps/common/Crusader Kings III/game'
```

## Scope and results

The installed game contributes 21 government keys, including keys redefined by LR. LR adds 126. There are 50 realm-order laws, 21 title succession laws, five gender laws, two religious-head laws and one succession-faith law. All named election and appointment backends, declared compatible government keys and nonempty vassal contract group references resolve. The static scan found no unknown literal succession law in history lists or named law operations.

Of the 126 additions, **38** previously lacked a matching startup, retention and adoption route in the early independent profile without historical titles. Only ten of those 38 have direct government mentions in the scanned history. Counts of mentions are neither simultaneous rulers nor verified broken starts. Some governments are transition-only, normally subordinate, or behind release switches.

| LR government family | Count | Ordinary independent route after correction | Subordinate route |
|---|---:|---|---|
| Merit administrations with ordinary crowns | 16 | Oldest child when no special arrangement applies | Merit civic or military governor. Dominate uses the Roman pair |
| Sekretocracy and Patriciate | 2 | Palace or senatorial election | Merit appointments if subordinate |
| Basileia | 1 | Royal Designation | Merit civil or military appointment |
| Kosmokratoria | 1 | Army acclamation | Merit governor if the rank persists as a subject |
| Standard administrative group, including Thematic, Ducatus and RTP Autocratic | 13 | Acclamation when eligible without Primogeniture, otherwise historical or oldest-child access | Administrative appointment |
| Japanese and Gaulish court administrations | 6 | Direct throne or guarded independent fallback, with designated regencies handled separately | Japanese or sacral civil and military contracts |
| Republics other than the Principate | 61 | Republican election at county rank or higher | Appointment under a republic, election for an assembly head under another government |
| Principate | 1 | Senate election with adoption preference | Republican governor under a republican liege |
| Feudal mechanic | 21 | Partition progression, including tribal-flagged Great Tribal with its own restrictions | Same cultural and authority tests |
| Sacral Feudal | 1 | Partition progression through Heraldry and Primogeniture | Same progression |
| Iqta and dynastic Iqta | 2 | Unity-stage partition with later single-heir eligibility | Same unity rules |
| Potentes | 1 | Merchant single heir, courtiers only, rulers excluded | Ordinary vassal scenarios are artificial for this company government |

## Confirmed script defects and corrections

The [patch](corrections.patch) is organized by source file. The following entries identify the problem, its effect and the corresponding code.

### 1. Crown defaults and visibility

* [Succession defaults](../../common/laws/00_succession_laws.txt) and [new route triggers](../../common/scripted_triggers/LR_succession_routes.txt) align startup with existing eligibility. The merit family includes Imperium, Dominate, Sekretocracy, Patriciate, Basileia, Gupta, Iqta, Western, Persianate, Mamlakah, Nilotic and Sudanic imperial lines and their matching higher ranks. The military and civic rules remain vassal-only. The ordinary non-merit administrative default was limited to `e_byzantium` even when other independent rulers qualified for acclamation.
* [Law triggers](../../common/scripted_triggers/00_law_triggers.txt) and the acclamation law preserve the Eastern exception only for an independent administration outside the two decayed governments. Previously a Roman title alone could allow an obsolete acclamation to persist after a change of mechanic. The UI now displays an existing permitted exception.
* [Crown checks](../../common/scripted_effects/LR_succession_routes.txt) run [after lobby setup and a day after administrative government changes](../../common/on_action/LR_succession_routes.txt). The two decayed governments also check upon primary title gain and yearly for older saves. These crowns and the Hellenistic royal orders require automatic replacement of an otherwise active order. On exit the old election loses eligibility and the normal administrative fallback can replace it.
* Hereditary startup no longer intercepts republics or the Kosmokratoria. Confederate partition has explicit exclusions on conversion to administrative, merchant and republican mechanics. Republican despotism requires a qualifying assembly head to remain active. The ordinary republican election checks the assembly-head trigger used by the UI. The [Principate reform](../../common/scripted_effects/LR/LR_principate_effects.txt) still explicitly installs the Senate law. Octavian’s [initial title history](../../history/titles/09%20Crowns/roman_crowns.txt) no longer requests incompatible administrative acclamation.
* [Kosmokratoria](../../common/scripted_effects/LR/LR_kosmokratoria_effects.txt) now checks independence and preserves the installed Argead regency before the delayed acclamation event applies its law. The [regency law](../../common/laws/LR_argead_regency_law.txt) remains script-driven. The [release switches](../../common/scripted_triggers/LR_universal_switch_triggers.txt) now have a dedicated enabled Kosmokratoria gate. The Roman pair is enabled, while several non-Roman universal gain paths are deliberately closed.

### 3. Gaul and Japan

* Gaul’s civil appointment used Japan’s Chrysanthemum Throne exclusion. The civil and military rules now call the actual Gaul eligibility trigger. The existing [direct Sacral King override](../../common/scripted_triggers/10_tgp_LR_gaul_triggers.txt) was defined but disconnected from [historical single-heir access](../../common/scripted_triggers/00_succession_triggers.txt). The two are now connected.
* The Japanese military and civil routes now use [the same throne exclusions](../../common/scripted_triggers/10_tgp_japan_triggers.txt), including the northern court. Bakufu has an administrative mechanic, a Japanese feudal identity and Japanese military contracts. Its provincial succession uses those contracts without globally changing the identity flag.
* Sacral Feudal appeared in the first two partition defaults and in High Partition adoption, but was absent from the Heraldry startup branch. That branch now includes it.

### 4. Roman offices and death

* [The death handler](../../common/on_action/LR_roman_office_on_actions.txt) iterates commands as well as prefectures and ministries. Its old allowlist omitted all five command laws. With a noble-family title, the destruction branch could run despite a valid appointed successor. It now checks the title’s `appointment_type_succession` flag. The existing current-heir check and Palace exception remain. An office with no valid heir can still lapse. This change leaves the military lease on the title.
* The Magister Militum and Principate legion title laws both used index 26. [The Magister law](../../common/laws/LR_magister_militum_laws.txt) now uses 27. This removes a definition-order tie. It does not prove either law previously disappeared. The file is marked generated, so future regeneration should preserve the corrected index.
* [Prefect appointment](../../common/scripted_effects/LR_roman_office_effects.txt) previously added a Dominate-only law unconditionally even when an Imperium ruler appointed the prefect. The grant now tests the holder’s eligibility. Imperium’s unappointed offices may lapse as documented. The Palace retains its separate hereditary exception.
* [Five 936 office records](../../history/titles/11%20Other%20titles/LR_roman_offices.txt), including one vacancy, specified ordinary administration alongside Dominate-only laws. Their government is now Dominate, as is the [matching Amyntid family record](../../history/titles/10%20Families/LR_noble_families_936.txt). Dates, holders, vacancies and family succession remain unchanged.


## Design decisions

The original 38 early gaps include 16 ordinary merit crowns with an oldest-child fallback, one royal designation, two elected Roman crowns, 13 administrations with acclamation and six court administrations with guarded direct rule.

[The two realm laws](../../common/laws/LR_decayed_elections.txt) use [separate election definitions](../../common/succession_election/LR_decayed_elections.txt). CK3 restricts electors to rulers. Both pools admit capable, free adult relatives, direct vassals and councillors outside the clergy. Gender exclusions disqualify candidates while preferences add weight. Both electorates consider personal opinion and house ties.

* **Palace Election.** The emperor has three base votes. Direct vassals qualify through the existing Palace house list, the council, the diarchy or powerful vassal status. Palace membership and council service each add one vote and the diarch gains two. Voters favour Palace families, imperial kin, council service, intrigue and generalship.
* **Senatorial Succession.** The Princeps gets one base vote like other senators. Direct vassals qualify as heads of houses, powerful vassals, assembly members or holders of LR senatorial provinces. House leadership and a senatorial province each add one vote. Voters favour heads of houses, provincial experience, prestige and diplomacy. This represents the Patres within the administrative government without requiring a republican assembly or adopting the Principate’s designated successor.

## Vanilla compatibility and cultural access

* Installed `common/laws/_laws.info` lines 15–60 and 407–418 distinguish visibility, startup, retention and passing. `potential` controls UI visibility. Startup considers retention and does not require normal player enactment costs. Invalid laws may be removed on the monthly check. The order group in `common/law_groups/00_succession_law_groups.txt` lacks a fixed default like the gender group. Rank changes can inherit a deceased ruler’s law. Missing explicit startup selectors are therefore a risk, not proof of a blank in every save.
* All installed vanilla succession law keys are represented. Before correction, six vanilla realm laws differed in the fields compared, covering confederate partition, partition, republican despotism, both merit appointments and republican elective. LR’s divergences are intentional in several cases. Compare [the catalog](laws.csv) again after a CK3 update, especially for whole-file overrides and other mods replacing those files.
* Ordinary administrative access depends on DLC. Twelve of the 13 standard administrations use EP3 and AUH, with RTP Autocratic covering Roads to Power without AUH. Verify normalization without EP3, where ordinary acclamation is unavailable. Check Japanese availability through `has_tgp` and Gaul through `LR_gradus_has_auh_trigger`. [Release switches](../../common/scripted_triggers/LR_universal_switch_triggers.txt) also restrict non-Roman content. A simulated government may be unavailable in the current campaign.
* Vanilla innovation definitions in `common/culture/innovations` include Hereditary Rule (early medieval line 308), Heraldry (high medieval 268), Primogeniture (late medieval 264) and Table of Princes (tribal 409, Bohemian seniority). Also check the `can_enact_high_partition_succession_law` cultural parameter. LR and the launcher descriptor both replace `common/culture`. These definitions and several relevant traditions resolve from installed vanilla subfolders in Tiger. Verify their presence in the game’s culture view before changing replacement paths or copying definitions. Actual loader behavior remains unverified.
* [Title laws](../../common/laws/01_title_succession_laws.txt) retain Saxon Witenagemot, Scandinavian and tribal elective parameters, Brythonic or Goidelic access to Tanistry and the special imperial election trigger. Gender laws separately consider liege, religious and cultural inheritance rules. A title election or gender law alone cannot supply an absent realm order.

## Validation limits

The 1,512 profiles combine 126 LR keys, three roles and four cumulative innovation levels. Roles are independent county or higher, civilian subject and military subject under a compatible liege. Technology begins empty and adds Hereditary Rule, Heraldry and Primogeniture in sequence. The ordinary profiles assume enabled DLC, no privileged title, forced partition, special cultural access or ceremonial regency, and impassive clan unity. The model checks startup and retention against adoption and visibility. It does not simulate player passing, AI weights, candidate availability, engine ordering or every title override.

All 1,512 now have a matching route. Six late profiles across the two Iqta clan governments allow both unity and single-heir options. Check selection order before imposing a preference. Additional checks covered all five unity stages, split Japanese courts, Gaul, AUH-only cases, Principate, Eastern merit defaults, Dominate acclamation, both elections across nine title profiles, governor appointments and invalid carryovers.

Synthetic tests also exposed unmatched vanilla profiles for independent administrative, celestial, Japanese administrative and meritocratic governments and a Japanese feudal subject. These omit special thrones, ceremonial lieges and LR’s dynastic normalization. Treat these as integration tests pending reproduction, not confirmed omissions. No generic vanilla fallback was added for them.

An English-only CK3-Tiger 1.21.0 run against installed 1.21.2 with project filters removed reported no diagnostics on changed lines. The full mod still produced 322 errors, 2,253 warnings and 2,263 tips, with no fatal diagnostics. This is static validation only.

## In-game acceptance checks

1. Inspect the East in 641, restored Dominate in 936 and Sekretocracy in January and September 1066 where selectable. Record actual holders of `h_byzantium` and `e_byzantium`, realm law, title law, visible heir and first successor. Check Palace Election in the decayed East and Senatorial Succession in the decayed West. Inspect votes, candidates and actual transfers on death. Confirm that restored Dominate retains its own order.
2. Convert a governor to independent rule and back, switch civil and military contracts, then change government. Inspect immediately, the next day, after a monthly tick and after save reload. Repeat with a valid existing order and after inheritance increases rank.
3. Kill a legion commander and a Dux with nominated heirs, including a noble-family head. Verify command transfer, continued landlessness and lease beneficiary. Repeat without an heir and check the intended vacancy or lapse. Verify each office and family separately.
4. Exercise imperial and senatorial transitions, Principate adoption, Argead regency and army acclamation. Test ceremonial and direct courts in Japan and Gaul under alternate DLC combinations.
5. Check innovations and elective traditions in the loaded culture view. Compare Iqta inheritance at each unity level before and after Primogeniture. Recheck existing saves separately from new campaigns.

