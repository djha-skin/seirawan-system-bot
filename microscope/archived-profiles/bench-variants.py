import pathlib,sys,subprocess,json,statistics,time,resource,random,hashlib
R=pathlib.Path.cwd();D=R/'microscope/profile-variants';work=R/'microscope/profile-native/workload.py'
names=['baseline','memo','grouped','packed','combined'];keys=['id','depth','score','move','pv','nodes']
def work_signature(rows):return [{k:r[k] for k in keys} for r in rows]
records=[];expected=None
for rep in range(2):
 order=names.copy();random.Random(291247+rep).shuffle(order)
 for name in order:
  print('BENCH',rep,name,flush=True)
  file=D/f'run-{rep}-{name}.jsonl'
  start=time.monotonic();cpu0=resource.getrusage(resource.RUSAGE_CHILDREN)
  with file.open('w') as f:subprocess.run([sys.executable,str(work),str(D/name),'8'],check=True,stdout=f)
  wall=time.monotonic()-start;cpu1=resource.getrusage(resource.RUSAGE_CHILDREN)
  rows=[json.loads(x) for x in file.read_text().splitlines() if x.startswith('{')]
  assert len(rows)==24
  signature=work_signature(rows)
  if expected is None:expected=signature
  diff=[(a['id'],{k:[a[k],b[k]]for k in keys if a[k]!=b[k]})for a,b in zip(expected,signature)if a!=b]
  if diff:
   (D/f'mismatch-{rep}-{name}.json').write_text(json.dumps(diff,indent=2))
   print('MISMATCH',name,len(diff),flush=True)
  row={'name':name,'rep':rep,'roots':len(rows),'parity':len(rows)-len(diff),'nodes':sum(x['nodes'] for x in rows),'search_wall':sum(x['seconds'] for x in rows),'total_wall':wall,'child_cpu':(cpu1.ru_utime+cpu1.ru_stime)-(cpu0.ru_utime+cpu0.ru_stime),'sha256':hashlib.sha256((D/name).read_bytes()).hexdigest()}
  records.append(row);(D/'records.json').write_text(json.dumps(records,indent=2)+'\n');print(json.dumps(row),flush=True)
summary={n:{'median_search_wall':statistics.median(x['search_wall'] for x in records if x['name']==n),'median_child_cpu':statistics.median(x['child_cpu'] for x in records if x['name']==n),'exact_roots_min':min(x['parity'] for x in records if x['name']==n),'sha256':next(x['sha256'] for x in records if x['name']==n)}for n in names}
(D/'summary.json').write_text(json.dumps(summary,indent=2)+'\n');print(json.dumps(summary,indent=2),flush=True)
