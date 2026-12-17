"""Moonshine's save editor bridge: one JSON request on stdin, one JSON reply on stdout.

It drives the Save Garage engine (engine/, GPL-3.0, see NOTICE) on a decrypted save (JSAV) that Moonshine
wrote to a temporary file. It never sees the save key and never writes anywhere but the output path it is given.

  {"op": "hello"}
  {"op": "read", "jsav": path}
  {"op": "catalog"}
  {"op": "plan", "jsav": path, "actions": [name, ...], "options": {...}}
  {"op": "apply", "jsav": path, "out": path, "steps": [{"label": text, "edits": {...}}, ...]}

apply runs the steps one after another; a step the engine refuses is skipped with its reason and the others go
on. Character swapping (charLooks, npcDress, mmChar, lookPiercings) is refused outright.
"""
import copy
import json
import os
import re
import sys
import traceback

ENGINE = sys.argv[1] if len(sys.argv) > 1 else None
sys.path.insert(0, os.path.dirname(os.path.abspath(__file__)))    # -I leaves the script's own folder out
if ENGINE:
    sys.path.insert(0, ENGINE)

REFUSED_KEYS = {'charLooks', 'npcDress', 'mmChar', 'lookPiercings'}
WHO = ('lucia', 'jason')


def _safe(fn, *args, **kw):
    try:
        return fn(*args, **kw)
    except Exception as e:                       # one unreadable part must not hide the rest of the save
        return {'problem': getattr(e, 'code', None) or type(e).__name__, 'detail': str(e)[:200]}


# Engine notes about its own test status are for its developers, not for someone editing a save.
_DEV_NOTE = re.compile(r'experimental|untested|not tested|tested on|\bPS5\b|unconfirmed|unverified', re.I)


def _error(e):
    code = getattr(e, 'code', None) or str(e).split(':', 1)[0][:60] or type(e).__name__
    detail = (getattr(e, 'detail', None) or str(e))[:400]
    if _DEV_NOTE.search(detail):
        detail = code
    return {'code': code, 'detail': detail, 'part': getattr(e, 'part', None), 'field': getattr(e, 'field', None)}


def _load(path):
    with open(path, 'rb') as f:
        return f.read()


# ---------------------------------------------------------------- read
def _money(b):
    import money
    rows = money.scan(b)['items']
    out = []
    for r in rows:
        if r['kind'] == 'other':
            continue
        out.append({k: r.get(k) for k in ('inv', 'idx', 'kind', 'value', 'max', 'maxStacks', 'experimental', 'empty',
                                          'tier', 'stuck', 'tested')} | {'who': WHO[r['inv']] if r['inv'] < 2 else None})
    return out


def _ammo(b):
    import money
    import savedit
    rows = savedit.ammo(savedit.section(b, money.SEC_INV))
    return [{'inv': a['inv'], 'idx': a['idx'], 'who': WHO[a['inv']] if a['inv'] < 2 else None, 'type': a['type'],
             'label': a['label'], 'value': a['value'], 'max': a['max']} for a in rows]


def _consumables(b):
    import consumables
    r = consumables.read(b)
    return [{'who': c['key'], 'problem': c.get('problem'),
             'items': [{k: x.get(k) for k in ('id', 'label', 'value', 'max', 'state', 'experimental')}
                       for x in c.get('consumables', [])]} for c in r['characters']]


def _missing_ammo(b):
    import ammo
    r = ammo.read(b)
    return [{'who': c['key'], 'problem': c.get('problem'),
             'missing': [{k: x.get(k) for k in ('id', 'label', 'full')} for x in c.get('missing', [])]}
            for c in r['characters']]


def _guns(b):
    import guns
    r = guns.read(b)
    keep = ('id', 'label', 'kind', 'type', 'experimental', 'gunLabel')

    def rows(xs):
        return [{k: x.get(k) for k in keep if x.get(k) is not None} for x in xs or []]
    chars = [{'who': c['key'], 'problem': c.get('problem'), 'offered': rows(c.get('offered')),
              'owned': rows(c.get('owned')), 'experimental': rows(c.get('experimental')),
              'legendary': rows(c.get('legendary')), 'copyable': rows(c.get('copyable')),
              'items': c.get('items'), 'itemsFree': c.get('itemsFree')} for c in r['characters']]
    st = r.get('standout') or {}
    return {'characters': chars, 'standout': rows(st.get('weapons'))}


def _wardrobe(b):
    import items
    import outfits
    status = items.clothing_status(b)
    o = outfits.read(b)
    return {'clothing': status,
            'outfits': [{'who': c['key'], 'problem': c.get('problem'), 'free': c.get('free'),
                         'outfits': [{'id': x['id'], 'name': x['name'], 'state': x.get('state'),
                                      'tested': x.get('tested')} for x in c.get('outfits', [])]}
                        for c in o['characters']]}


def _garage(b):
    import garage
    g = garage.read(b)
    owned = [{k: v.get(k) for k in ('model', 'label', 'where', 'storage', 'owner', 'guid', 'modded', 'key', 'spot')}
             for v in g.get('vehicles', [])]
    cat = [{k: c.get(k) for k in ('model', 'label', 'class', 'tag', 'edition', 'owned', 'crashWarn', 'crashWarnCall',
                                    'slotCar', 'callable', 'reason')} for c in g.get('catalogue', [])]
    props = [{k: p.get(k) for k in ('id', 'kind', 'label', 'owned', 'experimental', 'inGame', 'storyGiven', 'sold')}
             for p in g.get('properties', [])]
    return {'vehicles': owned, 'catalogue': cat, 'properties': props, 'maxVehicles': g.get('maxVehicles'),
            'freeSpots': g.get('freeSpots'), 'spots': len(g.get('spots') or []), 'problem': g.get('problem'),
            'upgrades': (g.get('upgrades') or {}).get('items')}


def _map(b):
    import fog
    import radio
    import newsapp
    import phonecontacts
    out = {'fog': _safe(fog.read, b), 'radio': _safe(radio.read, b), 'news': _safe(newsapp.read, b),
           'contacts': _safe(phonecontacts.read, b)}
    f = out['fog']
    if isinstance(f, dict):
        out['fog'] = {k: f.get(k) for k in ('revealed', 'known', 'total', 'namedRegions', 'problem', 'regions', 'visited')
                      if not isinstance(f.get(k), list) or k == 'namedRegions'}
        if isinstance(out['fog'].get('namedRegions'), list):
            out['fog']['namedRegions'] = len(out['fog']['namedRegions'])
    return out


def _completion(b):
    import checklist
    ck = checklist.read(b)
    lines = [{k: l.get(k) for k in ('key', 'label', 'section', 'value', 'of', 'percent', 'unit', 'done', 'module', 'weight')}
             for l in ck['lines']]
    return {'overall': ck.get('overall'), 'lines': lines}


def _trophies(b):
    import trophydata
    r = trophydata.read(b)
    rows = r if isinstance(r, list) else r.get('trophies', [])
    return [{k: t.get(k) for k in ('id', 'name', 'grade', 'hidden', 'settable', 'state', 'reason')} for t in rows]


_CONSOLE_NOTE = re.compile(r'\s*(?:Not )?[Tt]ested on (?:a )?(?:PS5|console)[^.]*\.')


def _stats(b):
    import money
    import savedit
    rows = [{k: s[k] for k in ('id', 'category', 'label', 'help', 'risk', 'unit', 'entries', 'max')}
            for s in savedit.featured(savedit.section(b, money.SEC_STAT))]
    for r in rows:
        r['help'] = _CONSOLE_NOTE.sub('', r['help'] or '').strip()
    return rows


def _story(b):
    import missions
    import storyblock
    m = missions.read(b)
    sb = _safe(storyblock.read, b)
    left = [{'title': x['title'], 'chapter': x['chapter'], 'kind': x.get('kind')}
            for x in (sb.get('missions') or []) if not x.get('done')] if isinstance(sb, dict) else []
    return {'missions': [{k: x.get(k) for k in ('id', 'title', 'chapter', 'order', 'optional', 'done')}
                         for x in m['missions']],
            'chapters': m.get('chapters'), 'heldBack': left}


def story_points(saves):
    """Where each save stands in the story, for the timeline: {id: {chapter, upNext, done, percent}} plus the
    mission list once. A save that can't be read gets {'error': ...} and the others still come back."""
    import missions
    out = {}
    for key, path in saves.items():
        try:
            m = missions.read(_load(path))
            out[key] = {'chapter': m.get('chapter'), 'upNext': m.get('upNext'), 'percent': m.get('percent'),
                        'done': [x['id'] for x in m['missions'] if x.get('done')]}
        except Exception as e:  # one bad save must not hide the rest
            out[key] = {'error': '%s: %s' % (type(e).__name__, e)}
    order = {}
    listing = []
    for m in missions.MISSIONS:
        order[m['chapter']] = order.get(m['chapter'], 0) + 1
        listing.append({'id': m['id'], 'title': m['title'], 'chapter': m['chapter'], 'order': order[m['chapter']],
                        'optional': m['optional']})
    return {'saves': out, 'missions': listing}


# Reads that the summary and the item lists both make on the same save. Opening a save used to run world.read three
# times and player.read five; each is a full scan of its section, so they're kept for the length of one read.
SHARED_READS = ('world', 'player', 'levels', 'checklist', 'garage', 'trophydata', 'collectibles2', 'outfits', 'guns',
                'fog', 'vehicles_compendium')


class _SharedReads:
    def __init__(self, b):
        self.b, self.saved = b, []

    def __enter__(self):
        import importlib
        for name in SHARED_READS:
            try:
                mod = importlib.import_module(name)
            except ImportError:
                continue
            self.saved.append((mod, mod.read))
            mod.read = self._wrap(mod.read)
        return self

    def _wrap(self, real):
        b, cache = self.b, {}

        def read(buf, *args, **kw):
            if buf is not b:
                return real(buf, *args, **kw)
            try:
                key = (args, tuple(sorted(kw.items())))
                hash(key)
            except TypeError:
                return real(buf, *args, **kw)
            if key not in cache:
                cache[key] = real(buf, *args, **kw)
            # callers get their own copy, so one that edits its result can't change what the next one sees
            return copy.deepcopy(cache[key])
        return read

    def __exit__(self, *exc):
        for mod, real in reversed(self.saved):
            mod.read = real


def read(b):
    with _SharedReads(b):
        return _read(b)


def _read(b):
    import rows
    import player
    import levels
    import growth
    import world
    return {
        'money': _safe(_money, b),
        'player': _safe(player.read, b),
        'levels': _safe(levels.read, b),
        'growth': _safe(growth.read, b),
        'world': _safe(world.read, b),
        'ammo': _safe(_ammo, b),
        'missingAmmo': _safe(_missing_ammo, b),
        'consumables': _safe(_consumables, b),
        'guns': _safe(_guns, b),
        'wardrobe': _safe(_wardrobe, b),
        'garage': _safe(_garage, b),
        'map': _safe(_map, b),
        'completion': _safe(_completion, b),
        'trophies': _safe(_trophies, b),
        'stats': _safe(_stats, b),
        'story': _safe(_story, b),
        'rows': _safe(rows.build, b),
    }


def catalog():
    import items
    c = items.catalog()
    who = {'L': ['lucia'], 'J': ['jason'], 'LJ': ['lucia', 'jason']}
    out = []
    for e in c['items']:
        if 'itemdb' in e['tg'] or 'anycamo' in e['tg'] or e['k'] in ('attachment', 'camo', 'finish', 'weapon_kit'):
            continue
        lab = c['labels'].get(e['id'])
        name = e.get('t') or (lab[0] if lab else None) or e.get('n') or e['id']
        out.append({'id': e['id'], 'kind': e['k'], 'cat': e.get('cat'), 'who': who.get(e.get('c'), []),
                    'name': name, 'story': 'story' in e['tg'], 'edited': 'edited' in e['tg'] and 'game' not in e['tg']})
    return {'items': out}


# ---------------------------------------------------------------- one-tap plans
def _pending(b):
    import storyblock
    try:
        return {w: {'%08x' % h for h in s} for w, s in storyblock.pending(b).items()}
    except Exception:
        return {w: set() for w in WHO}


def plan(b, actions, options):
    """The steps each one-tap action stands for, worked out from this save. Each step is applied on its own."""
    import money
    import savedit
    import items
    import guns as gunsmod
    keep_story = options.get('keepStory', True)
    pend = _pending(b) if keep_story else {w: set() for w in WHO}
    steps = []

    def add(action, label, edits):
        steps.append({'action': action, 'label': label, 'edits': edits})

    for a in actions:
        if a == 'money':
            ch = []
            for r in money.scan(b)['items']:
                if r['kind'] in ('bank', 'savings', 'cash', 'stash') and r.get('max') is not None:
                    top = r.get('maxStacks', r['max']) if options.get('moneyStacks') and r['kind'] == 'bank' else r['max']
                    if r['value'] < top:
                        ch.append({'inv': r['inv'], 'idx': r['idx'], 'value': r['value'], 'newValue': top,
                                   **({'stacks': True} if options.get('moneyStacks') and r['kind'] == 'bank' else {})})
            add(a, 'Money to the most the game allows', {'money': ch})
        elif a == 'ammo':
            rows = savedit.ammo(savedit.section(b, money.SEC_INV))
            add(a, 'Fill every ammo type carried', {'ammo': [{'inv': r['inv'], 'idx': r['idx'], 'value': r['value'],
                                                              'newValue': r['max']} for r in rows if r['value'] < r['max']]})
            add(a, 'Add missing ammo types', {'missingAmmo': {w: 'all' for w in WHO}})
            add(a, 'Fill pocket items', {'consumables': {w: 'all' for w in WHO}})
        elif a == 'characters':
            caps = ('healthmax', 'staminamax', 'meleestaminamax', 'specialabilitymax')
            add(a, 'Health, stamina and focus bars to full', {'world': {'growth': {w: {c: 100 for c in caps} for w in WHO}}})
            add(a, 'Strength, cardio and focus levels to the top', {'world': {'levels': {
                'lucia': {'muscle': 4, 'cardio': 3, 'focus': 3}, 'jason': {'muscle': 3, 'cardio': 3, 'focus': 3}}}})
            add(a, 'Skills to 99 and special meter full', {'world': {w: {'skills': 99, 'meter': 'full'} for w in WHO}})
            add(a, 'Health to full', {'world': {'health': 250}})
            add(a, 'Armour to full', {'world': {'armour': 'full'}})
        elif a == 'weapons':
            r = gunsmod.read(b)
            pick = {}
            for c in r['characters']:
                ids = [g['id'] for g in c.get('offered') or [] if g['id'] not in pend[c['key']]]
                if ids:
                    pick[c['key']] = ids
            add(a, 'Every weapon for both characters', {'guns': pick})
            add(a, 'Make owned weapon variants usable', {'fixVariants': True})
        elif a == 'clothes':
            for w in WHO:
                ids = [i for i in items.clothing_ids(w, story=not keep_story, watches=False) if i not in pend[w]]
                add(a, 'Every outfit piece for %s' % w.title(), {'items': {'add': [{'owner': w, 'item': i} for i in ids]}})
            add(a, 'Saved outfits for both', {'outfits': {w: 'all' for w in WHO}})
        elif a == 'map':
            add(a, 'Reveal the whole map', {'world': {'fog': 'known'}})
            add(a, 'Unlock every radio station and track', {'world': {'radio': {'unlock': 'all', 'vault': True}}})
            add(a, 'Mark the news read', {'world': {'news': {'read': 'all'}}})
        elif a == 'completion':
            parts = [
                ('Collectibles', {'collectibles': {'categories': 'all', 'card_items': 'give', 'card_character': 'lucia',
                                                   'watch_items': 'skip'}}),
                ('Challenges', {'challenges': {'categories': 'all'}}),
                ('Gym memberships', {'gyms': {'gyms': 'all'}}),
                ('Basketball hoops', {'hoops': {'hoops': 'all'}}),
                ('Robberies', {'robberies': {'lines': 'all'}}),
                ('Fencing', {'fencing': {'lines': 'all', 'character': 'jason'}}),
                ('Activities', {'activities2': {'lines': 'all', 'level': 'full', 'unverified_ok': True}}),
                ('Places discovered', {'discovery': {'categories': 'all'}}),
                ('Compendium', {'compendium': {'groups': ['animals', 'weapons', 'vehicles'], 'unverified_ok': True}}),
                ('Vehicles studied', {'vehicles': {'count': 'all'}}),
                ('Gang operations', {'gangs': {'counter_only': True}}),
                ('Optional tasks', {'tasks': {'counter_only': True}}),
                ('Shooting range rewards', {'rangeRewards': {'experimental': True, 'give': 'all'}}),
            ]
            for label, c in parts:
                add(a, label, {'completion': c})
            add(a, 'Stunt jumps, base jumps and flights', {'stunts': ['jumps', 'base', 'bridges']})
        elif a == 'trophies':
            add(a, 'Every profile award', {'completion': {'awards': {'awards': 'all'}}})
            add(a, 'Every cheat', {'completion': {'cheats': {'cheats': 'all', 'story_flag': bool(options.get('cheatsEarly'))}}})
        elif a == 'relationship':
            add(a, 'Relationship to the top and locked there', {'relationshipLock': True})
        else:
            raise ValueError('unknown action %r' % a)
    return {'steps': steps, 'heldBack': {w: len(pend[w]) for w in WHO}}


# ---------------------------------------------------------------- relationship lock (Moonshine's own edit)
def relationship_lock(b, lock):
    """Lock: the relationship to its story cap, the top level, and the story's lock flag on, so nothing in play lowers
    it. Unlock: the flag off. The value written is never above the cap the save itself holds."""
    import featurelib as fl
    import player
    s = fl.Save(b)
    t = s.text(player.CHAR)
    root = player._root(t)
    rel, _ = player._relationship(t, root)
    targets = [(player.K_REL_LOCKED, b'true' if rel['locked'] else b'false', b'true' if lock else b'false'),
               (player.K_REL_OFF, b'true' if rel['disabled'] else b'false', b'false' if lock else None)]
    if lock:
        targets += [(player.K_REL, b'%d' % rel['value'], b'%d' % rel['cap']),
                    (player.K_REL_LEVEL, b'%d' % rel['level'], b'%d' % player.REL_FORCE_LEVEL)]
    spans = []
    for k, old, new in targets:
        ks, ke = root[k]
        if t[ks:ke] != old:
            raise fl.FeatureError('verify_failed')
        if new is not None and new != old:
            spans.append((ks, ke, new))
    for ks, ke, new in sorted(spans, key=lambda x: -x[0]):
        t = t[:ks] + new + t[ke:]
    if not spans:
        return b, []
    s.set_text(player.CHAR, t)
    out = s.build()
    back = player.read(out)['relationship']
    if back['locked'] != lock or (lock and back['value'] != rel['cap']):
        raise fl.FeatureError('verify_failed')
    return out, [{'what': 'world', 'label': 'Relationship locked' if lock else 'Relationship unlocked',
                  'from': rel['value'], 'to': back['value']}]


def _indoor_spots(b, edits):
    """A standout asked for 'spot': 'indoor' gets the next free indoor spot of a standard garage the save owns."""
    adds = [a for a in ((edits.get('garage') or {}).get('add') or []) if isinstance(a, dict) and a.get('spot') == 'indoor']
    if not adds:
        return
    import garage
    g = garage.read(b)
    kind = {p['id']: p.get('kind') for p in g.get('properties') or []}
    free = [s['id'] for s in g.get('spots') or []
            if s.get('free') and not s.get('ambient') and not s.get('notInGame') and kind.get(s.get('property')) == 'garage']
    for a in adds:
        if not free:
            from featurelib import FeatureError
            raise FeatureError('no_free_spot', 'Every indoor spot of your garages is taken. Buy another garage, save, '
                                               'then add the rest.')
        a['spot'] = free.pop(0)


def _free_outfit_slots(b, edits):
    """An outfit-editor slot named 'free:<look>' goes into the next empty listed outfit slot: never the hidden slot,
    never the one being worn."""
    oe = edits.get('outfitEditor')
    if not isinstance(oe, dict) or not any(isinstance(k, str) and k.startswith('free:')
                                           for w in oe.values() if isinstance(w, dict) for k in (w.get('slots') or {})):
        return
    import outfiteditor
    import outfits
    r = {c['key']: c for c in outfiteditor.read(b)['characters']}
    hidden = '%08x' % outfits.HIDDEN
    for who, part in oe.items():
        slots = part.get('slots') if isinstance(part, dict) else None
        if not slots:
            continue
        c = r.get(who) or {}
        worn = (c.get('current') or {}).get('slot')
        free = [x['slot'] for x in c.get('slots') or [] if x.get('empty') and x.get('listed') and x['slot'] not in (hidden, worn)
                and x['slot'] not in slots]
        for k in [k for k in slots if isinstance(k, str) and k.startswith('free:')]:
            if not free:
                from featurelib import FeatureError
                raise FeatureError('no_free_outfit_slot', "%s's 10 outfit slots are full. Clear one in the game's wardrobe "
                                                           "or under Saved outfits, then try again." % who.title())
            slots[free.pop(0)] = slots.pop(k)


def _restale_stats(b, orig, changes):
    """An earlier step of this same apply can move a stat (the both-characters total follows Lucia plus Jason, money
    edits follow lifetime earnings). A change whose value matched the save as read still means "set it to this", so
    it is checked against the save as read and then aimed at the value now in the buffer. One that didn't match the
    save as read stays stale."""
    import money
    import savedit
    if b is orig:
        return changes
    before, _ = savedit.stat_rows(savedit.section(orig, money.SEC_STAT))
    now, _ = savedit.stat_rows(savedit.section(b, money.SEC_STAT))
    out = []
    for ch in changes:
        ch = dict(ch)
        g, r = ch.get('group'), ch.get('row')
        try:
            r = int(r)
            was, cur = before[g]['value'][r], now[g]['value'][r]
            fresh = savedit._same(before[g]['type'], was, ch['value'])
        except (KeyError, IndexError, TypeError, ValueError):
            fresh = False
        if fresh:
            ch['value'] = cur
        out.append(ch)
    return out


def _apply_one(b, edits, log, orig=None):
    import savedit
    if isinstance(edits.get('first'), dict):     # what the rest needs in the save already (a standout's base gun)
        b = _apply_one(b, dict(edits.pop('first')), log, orig)
    if isinstance(edits.get('stats'), list) and orig is not None:
        edits['stats'] = _restale_stats(b, orig, edits['stats'])
    if 'stunts' in edits:
        import money
        edits['stats'] = (edits.get('stats') or []) + list(
            savedit.stunt_edits(savedit.section(b, money.SEC_STAT), edits.pop('stunts')))
    lock = edits.pop('relationshipLock', None)
    _indoor_spots(b, edits)
    _free_outfit_slots(b, edits)
    if edits:
        b, more = savedit.apply(b, edits)
        log += more
    if lock is not None:                         # after any new value, so the lock holds the value just set
        b, more = relationship_lock(b, bool(lock))
        log += more
    return b


GARAGE_FULL = ('no_free_spot', 'parking_only', 'vehicle_limit')


def _car_add_kind(parts):
    """('indoor' or 'any', experimental) for a step that only adds vehicles, else None. An experimental add may also
    take a story safehouse's parking, so it can still fit where a plain add got parking_only."""
    adds, exp = [], False
    for p in parts:
        g = p.get('garage')
        if set(p) != {'garage'} or not isinstance(g, dict) or not set(g) <= {'add', 'experimental'} or 'add' not in g:
            return None
        adds += g['add']
        exp = exp or bool(g.get('experimental'))
    if not adds:
        return None
    return ('indoor' if all(isinstance(a, dict) and a.get('spot') == 'indoor' for a in adds) else 'any', exp)


def apply(b, steps):
    results = []
    # Once the garages are full, every later car would be refused the same way; each one still costs a full pass
    # over the save, so a few hundred picked cars would take minutes. Buying a property opens spots again.
    full = {}
    orig = b
    for st in steps:
        edits = dict(st.get('edits') or {})
        label = st.get('label') or ''
        parts = [dict(x) for x in edits.pop('each')] if isinstance(edits.get('each'), list) else [edits]
        bad = REFUSED_KEYS & set().union(*map(set, parts)) if parts else set()
        if bad:
            results.append({'label': label, 'ok': False, 'error': {'code': 'not_offered', 'detail': ', '.join(sorted(bad))}})
            continue
        kind = _car_add_kind(parts)
        known = kind and (full.get(kind) or full.get(('any', True))
                          or (full.get(('any', kind[1])) if kind[0] == 'indoor' else None))
        if known:
            results.append({'label': label, 'ok': False, 'error': known})
            continue
        log, done, err = [], b, None
        try:
            for part in parts:                     # one step: all of its parts land, or none do
                done = _apply_one(done, part, log, orig)
        except Exception as e:
            err = _error(e)
        if any(isinstance(p.get('garage'), dict) and p['garage'].get('properties') for p in parts) and not err:
            full.clear()
        if err:
            if kind and err.get('code') in GARAGE_FULL:
                full[('any', True) if err['code'] == 'vehicle_limit' else kind] = err
            results.append({'label': label, 'ok': False, 'error': err})
            continue
        b = done
        results.append({'label': label, 'ok': True, 'changes': len(log),
                        'log': [{k: x.get(k) for k in ('what', 'label', 'from', 'to') if x.get(k) is not None}
                                for x in log[:200]]})
    return b, results


def main():
    req = json.loads(sys.stdin.buffer.read().decode('utf-8'))
    op = req.get('op')
    if op == 'hello':
        return {'python': '%d.%d.%d' % sys.version_info[:3], 'engine': ENGINE is not None}
    if op == 'catalog':
        return catalog()
    if op == 'story':
        return story_points(req.get('saves') or {})
    b = _load(req['jsav'])
    if op == 'read':
        return read(b)
    if op == 'plan':
        return plan(b, req.get('actions') or [], req.get('options') or {})
    if op == 'apply':
        out, results = apply(b, req.get('steps') or [])
        changed = out != b
        if changed:
            with open(req['out'], 'wb') as f:
                f.write(out)
        return {'changed': changed, 'results': results, 'size': len(out)}
    raise ValueError('unknown op %r' % op)


if __name__ == '__main__':
    try:
        reply = {'ok': True, 'result': main()}
    except Exception as e:
        reply = {'ok': False, 'error': _error(e), 'trace': traceback.format_exc()[-2000:]}
    sys.stdout.buffer.write(json.dumps(reply, default=str, ensure_ascii=False).encode('utf-8'))
