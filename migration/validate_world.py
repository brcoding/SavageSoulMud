"""Validate every converted room is reachable, returnable, and linked correctly."""
import json, pathlib, re
root = pathlib.Path(__file__).resolve().parents[1]
areas = [json.loads(p.read_text(encoding='utf-8-sig')) for p in (root/'data'/'areas').glob('*.json')]
rooms = {r['id']:r for a in areas for r in a['rooms']}
assert len(rooms) == sum(len(a['rooms']) for a in areas), 'Duplicate IDs'
directions = {'north','east','south','west','northeast','northwest','southeast','southwest','up','down'}
for a in areas:
    assert re.fullmatch('[A-Za-z0-9]{12}', a['id'])
    for r in a['rooms']:
        assert re.fullmatch('[A-Za-z0-9]{12}', r['id'])
        assert set(r['exits']) <= directions
        assert all(t in rooms for t in r['exits'].values()), r['slug']
        assert set(r.get('doors',{})) <= set(r['exits']), r['slug']
def reachable(origin):
    seen, todo = set(), [origin]
    while todo:
        current = todo.pop()
        if current in seen: continue
        seen.add(current)
        todo.extend(rooms[current]['exits'].values())
    return seen
savsoul = next(a for a in areas if a['slug']=='savsoul')
start = savsoul['starting_room']
converted = [r for r in savsoul['rooms'] if r['slug'] != 'death']
assert {r['id'] for r in converted} <= reachable(start)
assert all(start in reachable(r['id']) for r in converted)
haven = next(a for a in areas if a['slug']=='haven')
whisperwood = next(a for a in areas if a['slug']=='whisperwood')
assert not haven.get('canonical') and not whisperwood.get('canonical')
tavern = next(r for r in haven['rooms'] if r['id']=='C7Ee6NQVAfBr')
gate = next(r for r in converted if r['slug']=='romainstwallgate')
assert 'west' not in tavern['exits'] and 'west' not in tavern.get('doors',{})
assert 'east' not in gate['exits'] and 'east' not in gate.get('doors',{})
print(f'PASS: {len(rooms)} rooms, {len(converted)} converted rooms reachable and returnable, Haven portal removed.')
