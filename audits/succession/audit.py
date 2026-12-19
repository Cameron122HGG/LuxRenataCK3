"""Static CK3 succession profiles. Run from the LR root with the game directory as argument.
This evaluates a limited subset of the script, not engine behavior. See README.md.
"""
import sys
from pathlib import Path
import re,collections,itertools
V=Path(sys.argv[1]).resolve()
assert (V/'common/laws/_laws.info').is_file()
out=Path(__file__).resolve().parent
def read(p):return p.read_text(encoding='utf-8-sig',errors='replace')
def clean(s):return re.sub(r'(?m)#.*','',re.sub(r'"[^"\n]*"','""',s))
def blocks(s):
 s=clean(s)
 for m in re.finditer(r'(?ms)^([a-zA-Z0-9_]+)\s*=\s*\{(.*?)^\}',s):
  yield m[1],m[2],s.count('\n',0,m.start())+1
def db(folder,van=False):
 files={p.name:p for p in (V/'common'/folder).glob('*.txt')}
 if not van:files.update({p.name:p for p in Path('common',folder).glob('*.txt')})
 return {k:(b,p,n) for p in sorted(files.values()) for k,b,n in blocks(read(p))}
def field(b,k,default=''):
 m=re.search(r'\b'+k+r'\s*=\s*([\w.-]+|\{)',b)
 if not m:return default
 if m[1]!='{':return m[1]
 d=1
 for x in re.finditer('[{}]',b[m.end():]):
  d+=1 if x[0]=='{' else -1
  if not d:return ' '.join(b[m.end():m.end()+x.start()].split())
 return 'UNBALANCED'
G=db('governments');L=db('laws');T=db('scripted_triggers')
R={k:b for k,(b,p,n) in L.items() if field(b,'law_group_type')=='succession_order_laws'}
F={k:set(field(b,'flags').split()) for k,(b,p,n) in G.items()}
M={k:field(b,'mechanic_type','-') for k,(b,p,n) in G.items()}

from functools import lru_cache
@lru_cache(None)
def tree(s):
 tokens=iter(re.findall(r'[^\s{}=<>!?]+|[<>?!]?=|[<>]|[{}]',s))
 def block():
  nodes=[]
  for k in tokens:
   if k=='}':break
   op=next(tokens);v=next(tokens)
   nodes.append((k,op,block() if v=='{' else v))
  return nodes
 return block()
@lru_cache(None)
def lawparts(k):return tuple(tree(field(R[k],x)) for x in ['should_start_with','can_keep','can_have','potential'])
@lru_cache(None)
def trig(k):return tree(T[k][0])
def route(g,role='crown',tech=0,title='',ep3=True,unity='impassive',regent=False,visible=False,held=None,argead=None):
 f=F[g];m=M[g];ind=role=='crown'
 flags={'government_is_republic'} if role!='crown' and m=='republic' else set()
 techs=['innovation_hereditary_rule','innovation_heraldry','innovation_primogeniture'][:tech]
 def check(nodes,mode='AND',scope='actor'):
  hit=False; res=[]
  for k,op,v in nodes:
   if k in ['text','save_temporary_scope_as','save_scope_as','subject','object']:continue
   if k=='trigger_if':hit=False
   if k in ('trigger_if','trigger_else_if','trigger_else'):
    if hit:continue
    if k!='trigger_else' and not check(v[0][2],scope=scope):continue
    hit=True;ok=check(v if k=='trigger_else' else v[1:],scope=scope)
   elif k in ('AND','OR','NOR','NOT','NAND'):ok=check(v,k,scope)
   elif k in ('custom_tooltip','custom_description','culture','primary_title','house'):ok=check(v,scope=scope)
   elif k=='liege':ok=check(v,scope='actor' if ind else 'liege')
   elif k=='top_liege':ok=ind if op!='!=' else not ind
   elif k=='this':ok=(scope=='actor')==(op!='!=')
   elif k=='has_government':ok=g==v
   elif k=='government_has_flag':ok=v in (f if scope=='actor' else flags)
   elif k=='government_has_mechanic':ok=m==v
   elif k=='government_allows':ok=field(field(G[g][0],'government_rules'),v)=='yes'
   elif k=='highest_held_title_tier':ok=op=='>=' and v=='tier_county'
   elif k=='has_innovation':ok=v in techs
   elif k=='has_house_unity_stage':ok=v==unity
   elif k=='vassal_contract_has_flag':ok=role=='military' and v.endswith('military_appointment')
   elif k=='current_date':ok=False
   elif k=='has_title':ok=v=='title:'+title or (argead=='united' and v=='title:e_argead_throne')
   elif k=='title:e_argead_throne' and argead:ok=True
   elif k=='exists':ok=v=='primary_title' or (bool(argead) and v=='title:e_argead_throne.holder')
   elif k=='any_vassal_or_below':ok=regent
   elif k=='has_realm_law':ok=v==held
   elif k in ('has_variable','has_global_variable','has_character_flag','is_target_in_global_variable_list','any_vassal_or_below','has_cultural_parameter'):ok=False
   elif k.startswith('title:'):ok=k=='title:'+title+'.holder'
   elif k in ('always','is_independent_ruler','has_ep3_dlc_trigger','is_confederation_member','has_house_unity','is_theocratic_lessee','has_tgp_dlc_trigger','LR_gradus_has_auh_trigger','LR_gradus_dlc_test_hides_auh_trigger','tgp_realm_has_ceremonial_liege_trigger','tgp_has_ceremonial_liege_title_trigger','tgp_is_ceremonial_liege_trigger','tgp_korea_single_heir_succession_override_trigger','should_use_theocratic_elective_succession_law_trigger','should_use_clerical_appointment_law_trigger','can_have_meritocratic_regency_succession_law_trigger','realm_law_is_mandala','is_roman_emperor_trigger','historical_succession_access_single_heir_succession_law_youngest_trigger','historical_succession_access_single_heir_dynasty_house_trigger'):
    ok=(dict(always=True,is_independent_ruler=ind,has_ep3_dlc_trigger=ep3,has_tgp_dlc_trigger=True,LR_gradus_has_auh_trigger=True,has_house_unity=True,is_roman_emperor_trigger=title in ['h_roman_empire','e_byzantium'],realm_law_is_mandala=m=='mandala').get(k,False))==(v=='yes')
   elif k in T:ok=check(trig(k),scope=scope)==(v=='yes')
   else:raise ValueError((k,v,g))
   if mode in ('AND','NAND') and not ok:return mode=='NAND'
   if mode in ('OR','NOR','NOT') and ok:return mode=='OR'
   res.append(ok)
  return mode in ('AND','NOT','NOR')
 out=[]
 for k in R:
  start,keep,have,pot=lawparts(k)
  if held:
   if k==held and check(keep) and (not visible or check(pot)):out.append(k)
   continue
  if check(start) and check(keep) and check(have) and (not visible or check(pot)):out.append(k)
 return out
custom=sorted(set(G)-db('governments',True).keys())

def ref(p,line):
 return ('vanilla/' +p.relative_to(V).as_posix() if p.is_absolute() else p.as_posix())+'#L'+str(line)
import csv
def write_csv(name,headers,rows):
 with (out/name).open('w',encoding='utf-8-sig',newline='') as file:
  w=csv.writer(file)
  w.writerow(headers)
  w.writerows(rows)
def keys(seq):return ' | '.join(seq) or 'No match in profile'
def scan():
 hist=collections.Counter(); changes=collections.defaultdict(list);explicit=collections.Counter(); calls=[];missing=set()
 for folder in ['common','events','history']:
  for p in sorted(Path(folder).rglob('*.txt')):
   if '_notes' in p.parts:continue
   raw=read(p)
   if not any(x in raw for x in ['change_government','government =','succession','add_realm_law','add_title_law']):continue
   src=clean(raw)
   if folder=='history':
    hist.update(re.findall(r'(?<!\w)government\s*=\s*(\w+_government)\b',src))
    for body in re.findall(r'\bsuccession_laws\s*=\s*\{([^{}]+)\}',src):
     for token in body.split():
      if token not in L:missing.add(token)
      else:explicit[token]+=1
   for m in re.finditer(r'\b(change_government|add_realm_law(?:_skip_effects)?|add_title_law(?:_effects)?|remove_realm_law|remove_title_law)\s*=\s*([a-zA-Z0-9_]+)\b',src):
    op,k=m.groups()
    if op=='change_government' and k in G:
     changes[k].append(ref(p,src.count('\n',0,m.start())+1))
    elif k in laws:
     calls.append([k,op,ref(p,src.count('\n',0,m.start())+1)])
    elif 'succession' in k and k not in L:missing.add(k)
 return hist,changes,explicit,calls,missing
laws={k:b for k,(b,p,n) in L.items() if 'succession' in field(b,'law_group_type')}
hist,changes,explicit,calls,missing=scan()
print('Unresolved static succession references',sorted(missing))
write_csv('scripted-law-changes.csv',['Law','Operation','Source'],sorted(calls))
write_csv('government-changes.csv',['Target government','Source'],[(g,loc) for g in sorted(changes) for loc in changes[g]])
vl=db('laws',True)
groups=db('subject_contracts/groups')
backends={'appointment':db('succession_appointment'),'election':db('succession_election')}
idx=set()
rows=[]
for k,b in sorted(laws.items(),key=lambda x:(field(x[1],'law_group_type'),int(field(x[1],'index','0')))):
 group=field(b,'law_group_type');index=field(b,'index','0')
 assert (group,index) not in idx,(group,index,k)
 idx.add((group,index))
 mechanism=field(b,'order_of_succession')
 target=field(b,mechanism+'_type') if mechanism else ''
 if target:assert target in backends[mechanism],(target,k)
 source=ref(*L[k][1:])
 tags=['can_keep','can_have','can_pass','potential','should_start_with','can_title_have','can_realm_have','succession']
 differs='LR addition' if k not in vl else ', '.join(t for t in ['index']+tags if field(vl[k][0],t)!=field(b,t)) or 'Same compared fields'
 rows.append([group,index,k,source,mechanism,target,explicit[k],differs]+[field(b,t) for t in tags])
write_csv('laws.csv',['Group','Index','Law','Source','Order','Backend','History list mentions','Compared with installed CK3']+tags,rows)
print(len(rows),'succession laws;',len(calls),'explicit operations;',sum(map(len,changes.values())),'direct transition references')
def profile(k):
 if k=='potentes_government':return 'Company succession. Rulers excluded. Vassal tests are synthetic.'
 if k=='roman_principate_government':return 'Senate election for assembly head. Non-heads under republics use appointments.'
 if k=='hellenistic_kosmokratoria_government':return 'Army acclamation. Separate Kosmokratoria release gate. Split Argead regency by appointment.'
 if k=='hellenistic_basileia_government':return 'Royal Designation. Merit appointments for governors. Separate Argead regency.'
 if k in ['roman_sekretocracy_government','roman_patriciate_government']:return 'Independent election. Subordinate governors normally convert to Thematic or Ducatus appointments.'
 if k in ['roman_thematic_government','roman_ducatus_government']:return 'Normally a vassal. Independence triggers dynastic normalization.'
 if k=='sacral_feudal_government':return 'Gaul. High Partition now covers Heraldry.'
 if 'government_is_sacral_administrative' in F[k] or 'government_is_japan_administrative' in F[k]:return 'Test excludes special throne and regent. See separate ceremonial cases.'
 if k=='japan_bakufu_government':return 'Soryo flag retained. Japanese provincial contracts.'
 if k=='roman_dominate_government':return 'Roman appointment types for governors. Existing historical acclamation requires separate checks.'
 if k=='great_tribal_government':return 'Feudal mechanic with tribal succession flag.'
 if M[k]=='clan':return 'Impassive house. Stage-specific partition and late oldest-child access can overlap.'
 if M[k]=='republic':return 'County or higher. Vassal under republican liege. Below county use city succession.'
 if k not in custom:return 'Vanilla key. Some routes require titles, DLC or ceremonial roles outside this profile.'
 if M[k]=='administrative':return 'Run with required DLC. Rank availability is separate from succession.'
 return 'Ordinary ruler without cultural exceptions.'
tests=[]
latest={}
for k in sorted(G):
 assert not (set(field(G[k][0],'compatible_government_type_succession').split())-G.keys())
 assert field(G[k][0],'vassal_contract_group') in set(groups)|{''}
 for role,tech in itertools.product(['crown','governor','military'],range(4)):
  result=route(k,role,tech)
  latest[k,role,tech]=keys(result)
  if k in custom:
   ui=route(k,role,tech,visible=True)
   assert result and ui,(k,role,tech,result,ui)
   tests.append([k,role,tech,keys(result),keys(ui)])
assert route('roman_dominate_government',title='h_eastern_roman_empire',held='acclamation_succession_law',visible=True)
for gov,law,titles in [('roman_sekretocracy_government','LR_palace_succession_law',['e_byzantium','h_byzantium','e_tadmor']),('roman_patriciate_government','LR_senatorial_succession_law',['e_warlord_roma','h_spqr','e_syagria','e_emerita','e_lepcis','e_constantinid'])]:
 for title,tech in itertools.product(titles,range(4)):
  assert route(gov,title=title,tech=tech,visible=True)==[law]
  assert route(gov,title=title,tech=tech,held=law,visible=True)==[law]
  for old in ['single_heir_succession_law','acclamation_succession_law','LR_palace_succession_law','LR_senatorial_succession_law']:
   if law!=old:assert not route(gov,title=title,tech=tech,held=old)
 for role,tech in itertools.product(['governor','military'],range(4)):
  assert route(gov,role,tech)==['meritocratic_'+('military_' if role=='military' else '')+'appointment_succession_law']
  assert not route(gov,role,tech,held=law)
  for province in ['roman_thematic_government','roman_ducatus_government']:
   assert route(province,role,tech)==['appointment_succession_law']
   assert not route(province,role,tech,held=law)
for gov,role,stale in [('roman_principate_government','crown','acclamation_succession_law'),('roman_dominate_government','governor','meritocratic_appointment_succession_law'),('roman_thematic_government','governor','LR_roman_civic_appointment_succession_law'),('sacral_administrative_government','governor','appointment_succession_law'),('japan_bakufu_government','governor','appointment_succession_law'),('roman_sekretocracy_government','crown','confederate_partition_succession_law')]:
 assert not route(gov,role,held=stale),(gov,stale)
for k in custom:
 if M[k]=='clan':
  for stage in ['antagonistic','competitive','impassive','friendly','harmonious']:
   assert route(k,unity=stage)==['clan_'+stage+'_partition_succession_law']
for k,title in [('sacral_administrative_government','k_sacral_king_gaul_throne'),('japan_imperial_government','k_chrysanthemum_throne_north'),('japan_imperial_government','k_chrysanthemum_throne')]:
 for role in ['governor','military']:
  assert route(k,role,title=title)==['single_heir_succession_law']
assert route('roman_principate_government',title='h_roman_empire')==['principate_succession_law']
assert route('sacral_feudal_government',tech=2)==['high_partition_succession_law']
assert route('japan_bakufu_government','military',ep3=False)==['japanese_military_appointment_succession_law']
assert route('sacral_imperial_government','governor',ep3=False)==['sacral_appointment_succession_law']
for k in custom:
 if 'government_is_sacral_administrative' in F[k] or 'government_is_japan_administrative' in F[k]:
  assert 'single_heir_succession_law' not in route(k,regent=True)
print(len(custom),'custom governments;',len(tests),'ordinary scenarios;',sum(' | ' in t[3] for t in tests),'overlaps')
write_csv('profiles.csv',['Government','Role','Technology profile','Matching startup + eligibility','Also visible in UI'],tests)

import subprocess
# Cover each royal order with and without late inheritance innovations.
for gov,order in [('hellenistic_basileia_government','LR_royal_designation_succession_law'),('hellenistic_kosmokratoria_government','kosmokratoria_acclamation_succession_law')]:
 for tech in range(4):
  assert route(gov,tech=tech,visible=True)==[order]
  assert route(gov,tech=tech,held=order,visible=True)==[order]
  for role in ('governor','military'):
   assert route(gov,role,tech,visible=True)==['meritocratic_'+('military_' if role=='military' else '')+'appointment_succession_law']
   assert not route(gov,role,tech,held=order)
   assert route('alexandrian_administrative_government',role,tech,visible=True)==['appointment_succession_law']

  assert route(gov,tech=tech,title='h_hellenistic_empire',argead='united')==[order]
  assert not route(gov,title='h_hellenistic_empire',argead='split',held=order)
  assert route(gov,title='h_hellenistic_empire',argead='split',held='LR_argead_regency_succession_law')
  assert not route(gov,title='h_hellenistic_empire',argead='united',held='LR_argead_regency_succession_law')
  for role in ('governor','military'):
   assert not route(gov,role,tech,held='single_heir_succession_law')
   assert not route('alexandrian_administrative_government',role,tech,held='single_heir_succession_law')

def snapshot_files():
 paths=['common/laws/00_succession_laws.txt','common/laws/LR_roman_laws.txt','common/scripted_triggers/00_succession_triggers.txt','common/scripted_triggers/00_law_triggers.txt','common/scripted_triggers/10_tgp_japan_triggers.txt']
 for path in paths:
  old=subprocess.check_output(['git','show','df4b26868:'+path]).decode('utf-8-sig')
  for k,b,n in blocks(old):
   if k in R:R[k]=b
   if k in T:T[k]=(b,Path(path),n)
 lawparts.cache_clear();trig.cache_clear()
snapshot_files()
for new in ('LR_palace_succession_law','LR_senatorial_succession_law','LR_royal_designation_succession_law'):
 R.pop(new,None)

rows=[]
for k in sorted(G,key=lambda k:(k not in custom,M[k],k)):
 b,p,n=G[k]
 pre=route(k)
 rows.append([k,'LR' if k in custom else 'Vanilla key',ref(p,n),M[k],hist[k],len(changes[k]),keys(pre),latest[k,'crown',0],keys(route(k,'governor')),latest[k,'governor',0],latest[k,'military',0],latest[k,'crown',1],latest[k,'crown',2],latest[k,'crown',3],profile(k),field(b,'vassal_contract_group'),field(b,'can_get_government'),field(b,'compatible_government_type_succession'),field(b,'flags')])
write_csv('governments.csv',['Government','Origin','Definition','Mechanic','History mentions','Direct changes','Before independent','Current independent','Before vassal','Current vassal','Military contract','Hereditary Rule','Heraldry','Primogeniture','Notes','Contract group','Government admission','Compatible governments','Flags'],rows)
print('No early independent match before changes',sum(not route(k) for k in custom))

