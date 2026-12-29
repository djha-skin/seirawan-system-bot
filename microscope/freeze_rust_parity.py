import pathlib,json,chess
from force_ledger import xray_gain
R=pathlib.Path.cwd(); files=['tests/reference.tsv','tests/available-force-children.tsv']
def delta(b):return xray_gain(b)*3//4*(1 if b.turn else -1)
with (R/'tests/local-force-reserves-reference.tsv').open('w') as f:
 for l in open(files[0]):
  b=chess.Board(l.split('\t')[0]);f.write(str(delta(b))+'\n')
seen=set()
with (R/'tests/local-force-reserves-children.tsv').open('w') as f:
 for l in open(files[1]):
  fen=l.split('\t')[0];b=chess.Board(fen)
  assert not b.is_game_over()
  if fen in seen:continue
  f.write(f'{fen}\t{delta(b)}\n');seen.add(fen)
 for row in json.load(open(R/'microscope/world-validation-144.json'))['fixtures']:
  b=chess.Board()
  for m in row['moves_from_start']:b.push_uci(m)
  assert b.fen()==row['fen']
  for m in b.legal_moves:
   b.push(m)
   if not b.is_game_over():
    fen=b.fen()
    if fen not in seen:f.write(f'{fen}\t{delta(b)}\n');seen.add(fen)
   b.pop()
print('frozen',len(seen),'static children')
