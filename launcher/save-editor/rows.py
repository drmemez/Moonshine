"""Every item the editor can change, one row each, grouped the way the Everything tab lists them.

build(b) reads the save through the engine's own readers and returns
  [{key, group, rows: [{id, label, help?, kind: toggle|value, done?, value?, min?, max?, decimals?, presets?, edits}]}]
A row's edits are the bridge's apply edits for that one item; value rows put the amount where '{value}' stands.
Rows of one category merge into one step (lists add up), so a category never mixes an "all" row with single items.
A category that fails to read is left out; the rest still come back.
"""
V = '{value}'
WHO = ('lucia', 'jason')
NAMES = {'lucia': 'Lucia', 'jason': 'Jason'}


def _row(id, label, edits, kind='toggle', **kw):
    r = {'id': str(id), 'label': label, 'kind': kind, 'edits': edits}
    r.update({k: v for k, v in kw.items() if v is not None})
    return r


def _value(id, label, edits, value, lo, hi, presets=None, decimals=False, help=None):
    return _row(id, label, edits, 'value', value=value, min=lo, max=hi, presets=presets, decimals=decimals or None,
                help=help)


def _cat(key, group, rows, help=None, single=False, separate=False):
    """single: picking a row drops the category's other picks. separate: its rows don't merge into one edit (their
    options differ, or one refused must not hold back the rest), so the bridge applies them one after another."""
    if not rows:
        return None
    c = {'key': key, 'group': group, 'rows': rows}
    if help:
        c['help'] = help
    if single:
        c['single'] = True
    if separate:
        c['separate'] = True
    return c


# ---------------------------------------------------------------- quick boosts
def boosts(b):
    import levels
    import growth
    import player
    lv = {c['key']: c for c in levels.read(b)['characters']}
    gr = {c['key']: c for c in growth.read(b)['characters']}
    pl = player.read(b)
    rows = []
    every = {'levels': {}, 'growth': {}}
    for who in WHO:
        lmax = {k: v['max'] for k, v in (lv.get(who) or {}).get('levels', {}).items()}
        bars = {k: v['max'] for k, v in (gr.get(who) or {}).get('capacities', {}).items()}
        e = {'world': {'levels': {who: lmax}, 'growth': {who: bars}, who: {'meter': 'full', 'skills': pl.get('skillMax', 99)}}}
        rows.append(_row('max-' + who, '%s: everything maxed' % NAMES[who], e,
                         help='Muscle, cardio and focus levels, all four bars, every skill and the special meter.'))
        every['levels'][who] = lmax
        every['growth'][who] = bars
    rows.append(_row('levels', 'Both: top levels', {'world': {'levels': every['levels']}},
                     help='Muscle, cardio and focus at their highest level.'))
    rows.append(_row('bars', 'Both: full health, stamina and focus bars', {'world': {'growth': every['growth']}}))
    rows.append(_row('skills', 'Both: every skill at %s' % pl.get('skillMax', 99),
                     {'world': {w: {'skills': pl.get('skillMax', 99)} for w in WHO}}))
    rows.append(_row('meter', 'Both: special meter full', {'world': {w: {'meter': 'full'} for w in WHO}}))
    import world
    wd = world.read(b)
    rows.append(_value('health', 'Health', {'world': {'health': V}}, wd.get('health') or 0, 1, wd.get('healthMax') or 250,
                       presets=[{'label': 'Max', 'value': wd.get('healthMax') or 250}]))
    if wd.get('armourMax'):
        rows.append(_row('armour', 'Body armour full', {'world': {'armour': 'full'}}))
    return _cat('boosts', 'Quick', rows)


# ---------------------------------------------------------------- money
def money_rows(b):
    import money
    kinds = {'cash': 'Cash', 'stash': 'Safehouse stash', 'bank': 'BuckMe: Checking', 'savings': 'BuckMe: Savings',
             'pending': 'BuckMe: Incoming deposits'}
    rows = []
    for r in money.scan(b)['items']:
        if r['kind'] == 'other' or r.get('max') is None:
            continue
        who = NAMES[WHO[r['inv']]] if r['inv'] < 2 else None
        label = ('%s: %s' % (who, kinds.get(r['kind'], r['kind']))) if who and r['kind'] == 'cash' else kinds.get(r['kind'], r['kind'])
        if who and r['kind'] != 'cash':
            label = '%s (%s)' % (label, who)
        # A balance already past the engine's cap (edited before) keeps its own value as the top, so picking the
        # row never lowers it by surprise.
        top = max(r['max'], r['value'] or 0)
        rows.append(_value('%s-%s' % (r['inv'], r['idx']), label,
                           {'money': [{'inv': r['inv'], 'idx': r['idx'], 'value': r['value'], 'newValue': V}]},
                           r['value'] or 0, 0, top, presets=[{'label': 'Max', 'value': r['max']}]))
    return _cat('money', 'Money & inventory', rows)


# ---------------------------------------------------------------- Lucia and Jason: inventory
CLOTH_CATS = (('tops', 'tops'), ('bottoms', 'bottoms'), ('shoes', 'shoes'), ('hats', 'hats'), ('glasses', 'glasses'),
              ('jewellery', 'jewellery'), ('underwear', 'underwear'))
COSMETICS = (('makeup', 'make-up'), ('nail_polish', 'nail polish'), ('toenail_polish', 'toenail polish'),
             ('piercing', 'piercings'), ('grillz', 'grillz'), ('tattoo', 'tattoos'))
PHONE = ('phone_case', 'phone_tint', 'phone_wallpaper', 'phone_ringtone')


def _pending(b):
    import storyblock
    try:
        return {w: {'%08x' % h for h in s} for w, s in storyblock.pending(b).items()}
    except Exception:
        return {w: set() for w in WHO}


def inventory_cats(b):
    import money
    import savedit
    import ammo
    import consumables
    import guns
    import items
    import player
    import levels
    import growth
    out = []
    held = _pending(b)
    inv = {c['key']: c for c in items.read(b)['characters']}
    carried = {}
    for a in savedit.ammo(savedit.section(b, money.SEC_INV)):
        if a['inv'] < 2:
            carried.setdefault(WHO[a['inv']], []).append(a)
    missing = {c['key']: c.get('missing') or [] for c in ammo.read(b)['characters']}
    supplies = {c['key']: c.get('consumables') or [] for c in consumables.read(b)['characters']}
    gr = guns.read(b)
    gun = {c['key']: c for c in gr['characters']}
    pl = player.read(b)
    chars = {c['key']: c for c in pl['characters']}
    lv = {c['key']: c for c in levels.read(b)['characters']}
    bars = {c['key']: c for c in growth.read(b)['characters']}
    cat = items.catalog()
    labels = cat['labels']

    def name(e):
        lab = labels.get(e['id'])
        return e.get('t') or (lab[0] if lab else None) or e.get('n') or e['id']

    for who in WHO:
        nm = NAMES[who]
        hold = held.get(who) or set()
        have = set((inv.get(who) or {}).get('have') or [])
        letter = {'lucia': 'L', 'jason': 'J'}[who]

        rows = [_value('a-' + a['type'], a['label'], {'ammo': [{'inv': a['inv'], 'idx': a['idx'], 'value': a['value'], 'newValue': V}]},
                       a['value'], 1, a['max'], presets=[{'label': 'Max', 'value': a['max']}]) for a in carried.get(who, [])]
        rows += [_row('m-' + a['id'], a['label'], {'missingAmmo': {who: [a['id']]}}, help='Adds a full load (%s).' % a.get('full'))
                 for a in missing.get(who, [])]
        out.append(_cat('ammo-' + who, nm, rows, 'Ammo %s carries. Types not carried yet are added with a full load.' % nm))

        rows = [_value(x['id'], x['label'], {'consumables': {who: {x['id']: V}}}, x.get('value') or 0, 0, x['max'],
                       presets=[{'label': 'None', 'value': 0}, {'label': 'Max', 'value': x['max']}])
                for x in supplies.get(who, []) if x.get('max')]
        out.append(_cat('supplies-' + who, nm, rows, 'Pocket items: food, drinks, medicine and smokes.'))

        g = gun.get(who) or {}
        owned = set(x['id'] for x in g.get('owned') or []) | set((inv.get(who) or {}).get('guns') or {})
        rows, seen = [], set()
        for x in g.get('offered') or []:
            if x['id'] in hold:
                continue
            seen.add(x['id'])
            rows.append(_row(x['id'], x['label'], {'guns': {who: [x['id']]}}, done=(x['id'] in owned) or None,
                             help=x.get('kind') or None))
        for x in g.get('experimental') or []:
            if x['id'] in hold or x['id'] in seen:
                continue
            seen.add(x['id'])
            rows.append(_row(x['id'], x['label'], {'guns': {'experimental': {who: [x['id']]}}}, done=(x['id'] in owned) or None,
                             help=x.get('kind') or None))
        for e in cat['items']:
            if e['k'] == 'weapon' and e['id'] not in seen and e['id'] not in hold and letter in e.get('c', 'LJ'):
                seen.add(e['id'])
                rows.append(_row(e['id'], name(e), {'items': {'add': [{'owner': who, 'item': e['id']}]}},
                                 done=(e['id'] in owned) or None))
        rows.sort(key=lambda r: r['label'].lower())
        out.append(_cat('guns-' + who, nm, rows,
                        'Each weapon goes into the weapon locker with its standard kit, ready to equip. Weapons the story '
                        'hands out in a mission you have not played yet are left out.'))

        rows = [_row('leg-' + x['id'], '%s (%s)' % (x['label'], x['gunLabel']) if x.get('gunLabel') else x['label'],
                     {'guns': {'legendary': {who: [x['id']]}}}) for x in g.get('legendary') or []]
        for v in items.VARIANTS:
            if letter not in v.get('c', 'LJ') or not v.get('g') or 'story' in v.get('tg', []):
                continue
            base = v['g'][0]
            kits = (((inv.get(who) or {}).get('guns') or {}).get(base) or {}).get('kits') or []
            rows.append(_row('kit-' + v['id'], v.get('t') or v.get('ww') or v['id'],
                             {'items': {'add': [{'owner': who, 'item': base}, {'owner': who, 'item': v['id'], 'gun': base}]}},
                             done=(v['id'] in kits) or None, help='Adds the gun too if %s doesn\'t have it.' % nm))
        out.append(_cat('variants-' + who, nm, rows, 'Special editions, reward finishes and named versions of weapons. '
                        'The game keeps at most three on one gun; past that the rest are left off.'))

        c = chars.get(who) or {}
        L = (lv.get(who) or {}).get('levels') or {}
        G = (bars.get(who) or {}).get('capacities') or {}
        rows = [_value('skills', 'Skills (all seven)', {'world': {who: {'skills': V}}}, max(c.get('skills') or [1]), pl.get('skillMin', 1),
                       pl.get('skillMax', 99), presets=[{'label': '60', 'value': 60}, {'label': 'Max', 'value': pl.get('skillMax', 99)}],
                       help='Only raises: a lower number changes nothing.'),
                _row('meter', 'Special meter full', {'world': {who: {'meter': 'full'}}}, done=(c.get('meter') or 0) >= 100 or None)]
        for k, x in L.items():
            rows.append(_value('lv-' + k, '%s level' % k.capitalize(), {'world': {'levels': {who: {k: V}}}}, x.get('value') or 0, 0,
                               x.get('max') or 3, presets=[{'label': 'Max', 'value': x.get('max') or 3}]))
        for k, x in G.items():
            rows.append(_value('bar-' + k, x.get('label') or k, {'world': {'growth': {who: {k: V}}}}, x.get('value') or 0, 0,
                               x.get('max') or 100, presets=[{'label': 'Max', 'value': x.get('max') or 100}]))
        wt = ((lv.get(who) or {}).get('weight') or {})
        if wt:
            rows.append(_value('weight', 'Weight', {'world': {'levels': {who: {'weight': V}}}}, wt.get('value') or 0, 0, wt.get('max') or 3,
                               help='0 is the slimmest build.'))
        vest = c.get('vest') or {}
        if vest.get('canWear'):
            rows.append(_row('vest', 'Put on body armour', {'world': {who: {'wearVest': True}}}))
        if vest.get('owned'):
            rows.append(_row('vest-full', 'Body armour full', {'world': {who: {'vest': True}}},
                             done=(vest.get('max') and vest.get('armour', 0) >= vest['max']) or None))
        out.append(_cat('skills-' + who, nm, rows))

        mine = [e for e in cat['items'] if letter in e.get('c', '') and e['id'] not in hold]

        def pieces(es):
            return sorted((_row(e['id'], name(e), {'items': {'add': [{'owner': who, 'item': e['id']}]}},
                                done=(e['id'] in have) or None) for e in es), key=lambda r: r['label'].lower())
        for key, label in CLOTH_CATS:
            out.append(_cat('clothes-%s-%s' % (key, who), nm, pieces(
                e for e in mine if e['k'] == 'clothing' and e.get('cat') == key and 'itemdb' not in e['tg'] and 'anycamo' not in e['tg'])))
        out.append(_cat('clothes-watches-' + who, nm, pieces(e for e in mine if 'watch' in e['tg'])))
        out.append(_cat('tools-' + who, nm, pieces(
            e for e in mine if (e['k'] == 'clothing' and e.get('cat') in ('other', 'bags')) or e['k'] in PHONE),
            'Helmets, headphones, gloves, bags, body armour and phone cases, colours, wallpapers and ringtones.'))
        for key, label in COSMETICS:
            out.append(_cat('look-%s-%s' % (key, who), nm, pieces(e for e in mine if e['k'] == key),
                            'Adds the choice to the barber, tattoo parlour or mirror. Nothing changes until you pick it in game.'))
    st = []
    for x in ((gr.get('standout') or {}).get('weapons') or []) if not (gr.get('standout') or {}).get('problem') else []:
        e = {'guns': {'standout': [x['id']]}}
        if x.get('gun'):
            e['first'] = {'items': {'add': [{'owner': w, 'item': x['gun']} for w in WHO]}}
        st.append(_row(x['id'], x['label'], e, done=(x.get('state') == 'owned') or None,
                       help=('Based on the %s, which both get too.' % x['gunLabel']) if x.get('gunLabel') else None))
    out.append(_cat('standout-guns', 'Lucia & Jason', st,
                    'One-of-a-kind weapons for both characters. The save has to be one made while playing, with a '
                    'character in the world.'))
    return [c for c in out if c]


BARBER_KINDS = ('style', 'colour', 'beard', 'beardColour', 'brows', 'lashes')


def barber_cats(b):
    """Hair, beard, brows and lashes: one at a time, as the game's barber sells them, and worn at once."""
    import barber
    r = barber.read(b)
    out = []
    for c in r.get('characters') or []:
        who = c['key']
        if c.get('problem'):
            continue
        offer = (r.get('offer') or {}).get(who) or {}
        for kind in BARBER_KINDS:
            have = ((c.get('current') or {}).get(kind) or {}).get('id')
            rows = [_row(x['id'], x['name'], {'barber': {who: {kind: x['id']}}}, done=(x['id'] == have) or None)
                    for x in offer.get(kind) or []]
            out.append(_cat('barber-%s-%s' % (kind, who), NAMES[who], sorted(rows, key=lambda x: x['label'].lower()),
                            'What %s wears now, changed on every look as the barber does it.' % NAMES[who], single=True))
    return [c for c in out if c]


def outfit_cats(b):
    import outfits
    o = outfits.read(b)
    out = []
    for c in o['characters']:
        who = c['key']
        rows = [_row(x['id'], x.get('name') or 'Outfit %s' % x['id'].split('-', 1)[-1], {'outfits': {who: [x['id']]}},
                     done=(x.get('state') == 'has') or None,
                     locked=('Its wardrobe slot already holds another outfit.' if x.get('state') == 'slot_in_use' else None))
                for x in c.get('outfits') or []]
        out.append(_cat('outfits-' + who, NAMES[who], rows,
                        'Ready-made outfits saved to %s\'s wardrobe. Each one has its own place among the 10 outfit '
                        'slots, so two that share a place can\'t both be kept (%s free now).' % (NAMES[who], c.get('free'))))
    return [c for c in out if c]


def wardrobe_tools(b):
    rows = []
    for who in WHO:
        rows.append(_row('strip-' + who, '%s: remove every piece of clothing they own' % NAMES[who],
                         {'removeClothing': {'all': [who]}}, help='Keeps what they wear now. Useful before refilling the wardrobe.'))
    return _cat('wardrobe-tools', 'Lucia & Jason', rows, separate=True)

# ---------------------------------------------------------------- cars and homes
def _car_flags(c):
    if c['tag'] == 'edition':
        return False
    return (c['tag'] == 'garage_unseen' and not c['special']) or c['gameBuild'] or c['noRecord']


def _car_help(c, g):
    bits = []
    if c.get('crashWarn'):
        bits.append(g.get('crashWarnText') or 'This car can crash the game when it spawns.')
    return ' '.join(bits) or None


def garage_cats(b):
    import garage
    g = garage.read(b)
    cat = g.get('catalogue') or []
    free = g.get('freeSpots') or 0
    spots_help = ('Each car takes a free garage spot. Free spots now: %d. Own more garages in Garages & homes first, '
                  'then save, to make room.' % free)
    out = []

    def add_row(c, owner=None, prefix=''):
        a = {'model': c['model']}
        if c['tag'] == 'edition' and c.get('editionCar'):
            a['edition'] = True
        if owner:
            a['owner'] = owner
        e = {'add': [a]}
        if owner or _car_flags(c):
            e['experimental'] = True
        return _row(prefix + c['model'], c['label'], {'garage': e}, done=bool(c.get('owned')) or None,
                    help=_car_help(c, g))

    cars = [c for c in cat if c.get('model') != '5e2e6cb6']
    out.append(_cat('cars', 'Cars & homes', [add_row(c) for c in cars if c['class'] not in ('Bikes',)
                                              and (c['tag'] in ('garage_seen', 'edition') or c['special'])], spots_help,
                    separate=True))
    out.append(_cat('bikes', 'Cars & homes', [add_row(c) for c in cars if c['class'] == 'Bikes'], spots_help,
                    separate=True))
    out.append(_cat('more-vehicles', 'Cars & homes',
                    [add_row(c) for c in cars if c['class'] != 'Bikes' and c['tag'] == 'garage_unseen' and not c['special']
                     and not c.get('armed')],
                    'Vehicles the story never lets you keep: emergency, military, aircraft, boats and more. '
                    + spots_help, separate=True))
    for who in WHO:
        out.append(_cat('car-' + who, 'Cars & homes',
                        [add_row(c, who, who + '-') for c in cars if c['tag'] == 'garage_seen' and c['class'] != 'Bikes'],
                        'Adds the car registered to %s, so it shows as theirs. %s' % (NAMES[who], spots_help),
                        separate=True))

    sto = []
    for s in g.get('standouts') or []:
        a = {'model': s['model'], 'standout': s['preset'], 'spot': 'indoor'}
        if s.get('called'):
            a['slotModel'] = g.get('slotDefault')
        bits = []
        if s.get('crashWarn'):
            bits.append('Can crash the game when called.')
        if s.get('oversized'):
            bits.append('Too big for most garages; it can be damaged when the door opens.')
        sto.append(_row(s['preset'], s['name'], {'garage': {'experimental': True, 'add': [a]}},
                        help=' '.join(bits) or s.get('note') or None))
    out.append(_cat('standouts', 'Cars & homes', sto,
                    'One-of-a-kind builds. Each needs a free indoor spot in a garage you own; garages picked under '
                    'Garages & homes in the same review are bought first. Free spots now: %d.' % free, separate=True))

    pol = []
    for p in g.get('policeLooks') or []:
        a = {'model': p['model']}
        if p.get('policeSpec'):
            a['policeSpec'] = True
        else:
            a['police'] = True
            if p.get('variant'):
                a['variant'] = p['variant']
        e = {'add': [a]}
        if p.get('experimental'):
            e['experimental'] = True
        pol.append(_row(p['id'] + (p.get('variant') or ''), p['label'], {'garage': e}))
    out.append(_cat('police', 'Cars & homes', pol, spots_help, separate=True))

    armed = [c for c in cars if c.get('armed')]
    out.append(_cat('armed', 'Cars & homes',
                    [_row(c['model'], c['label'], {'garage': {'experimental': True, 'add': [
                        {'model': c['model'], 'slotModel': g.get('slotDefault'), 'armed': True}]}},
                        done=bool(c.get('owned')) or None) for c in armed],
                    'Armed vehicles you call in from the phone, like the other called vehicles.', separate=True))

    ed = []
    for e in g.get('editionCars') or []:
        x = {'add': [{'model': e['model'], 'edition': True, 'record': 'donor'}]}
        if e.get('experimental'):
            x['experimental'] = True
        ed.append(_row(e['model'], e['label'], {'garage': x}, done=bool(e.get('owned')) or None,
                       help='Comes with its own garage.'))
    out.append(_cat('edition', 'Cars & homes', ed, separate=True))

    homes = []
    every = [p['id'] for p in g.get('properties') or [] if not p.get('owned') and p.get('kind') != 'impound']
    for p in g.get('properties') or []:
        if p.get('kind') == 'impound':
            continue
        e = {'properties': {'give': [p['id']]}}
        if p.get('experimental'):
            e['experimental'] = True
        kind = {'garage': 'Garage', 'edition': 'Edition garage', 'safehouse': 'Safehouse', 'story': 'Story property'}.get(p.get('kind'))
        homes.append(_row(p['id'], p['label'], {'garage': e}, done=bool(p.get('owned')) or None,
                          help=kind if p.get('inGame', True) else '%s the game never sells' % (kind or 'Property')))
    out.append(_cat('homes', 'Cars & homes', homes,
                    'Garages add parking spots for new cars. Safehouses from the story normally never exist together.'
                    if every else None))

    mine = []
    for v in g.get('vehicles') or []:
        k = v.get('key')
        if not k:
            continue
        name = '%s%s' % (v.get('label') or v.get('model'), ' (%s)' % v['plate'] if v.get('plate') else '')
        if v.get('trackerEdit'):
            e = {'untrack': [k]}
            if v.get('trackerExp'):
                e['experimental'] = True
            mine.append(_row('untrack-' + k, '%s: remove tracker' % name, {'garage': e}))
        if v.get('protectionEdit', True) and v.get('protection') is not None and not all(v.get('protection') or []):
            mine.append(_row('armor-' + k, '%s: bulletproof glass, tyres and body' % name,
                             {'garage': {'experimental': True, 'bulletproof': [{'key': k, 'on': True}]}}))
        up = v.get('upgrades') or {}
        if v.get('upgradeEdit') and up.get('canAdd'):
            mine.append(_row('up-' + k, '%s: %s' % (name, ', '.join(up['canAdd'])),
                             {'garage': {'upgrades': [{'key': k, 'add': list(up['canAdd'])}]}},
                             help='Adds the upgrades this car is missing.'))
        cond = v.get('condition') or {}
        if v.get('conditionEdit') and (cond.get('damaged') or (cond.get('fuel') or 1) < 1 or (cond.get('dirt') or 0) > 0):
            mine.append(_row('fix-' + k, '%s: repair, refuel and clean' % name,
                             {'garage': {'experimental': True, 'condition': [{'key': k, 'repair': True, 'refuel': True, 'clean': True}]}}))
    out.append(_cat('my-cars', 'Cars & homes', mine))

    fin = (g.get('paintFinishes') or {}).get('items') or []
    keys = [v['key'] for v in g.get('vehicles') or [] if (v.get('paintFinish') or {}).get('edit') and v.get('key')]
    if keys:
        out.append(_cat('finish', 'Cars & homes',
                        [_row(f.get('item'), f.get('name') or f.get('item'),
                              {'garage': {'experimental': True, 'finishes': [{'key': k, 'finish': f['item']} for k in keys]}})
                         for f in fin if f.get('item')],
                        'Paint type for every car parked in your garages (%d now): gloss, matte, metallic, chrome and more.'
                        % len(keys), single=True))
    return [c for c in out if c]


# ---------------------------------------------------------------- completion
def completion_cats(b):
    import challenges
    import activities
    import activities2
    import robberies
    import fencing
    import gyms
    import hoops
    import discovery
    import compendium
    out = []

    def safe(fn):
        try:
            return fn(b)
        except Exception:                        # a part this save can't read is just left out
            return None

    ch = safe(challenges.read)
    if ch:
        rows = []
        for c in ch['categories']:
            for x in c['challenges']:
                rows.append(_row(x['id'], '%s: %s' % (c['label'], x['title']),
                                 {'completion': {'challenges': {'challenges': [x['id']]}}},
                                 done=x.get('done') or None, help=x.get('description') or None))
        out.append(_cat('challenges', '100% & collectibles', rows,
                        'Marks challenges complete the way the game records them. Category reward vehicles may not unlock.'))

    act = safe(activities.read)
    a2 = safe(activities2.read)
    rows = []
    if act:
        for s in act['meditation']['spots']:
            if s.get('present', True):
                rows.append(_row('med-' + s['id'], s['label'],
                                 {'completion': {'activities': {'spots': [s['id']], 'character': 'lucia'}}},
                                 done=s.get('done') or None))
    if a2:
        for l in a2['lines']:
            if not l.get('levels'):
                continue
            e = {'lines': [l['key']], 'level': 'full' if 'full' in l['levels'] else l['levels'][0]}
            if l.get('confidence') not in ('verified', 'tested', None):
                e['unverified_ok'] = True
            rows.append(_row('line-' + l['key'], l['label'].capitalize(), {'completion': {'activities2': e}},
                             done=l.get('done_line') or None,
                             help='%s of %s done' % (l.get('counter', 0), l.get('of') or l.get('itemsTotal') or '?')))
        for x in a2.get('extras') or []:
            if x.get('key') == 'unlocks' and x.get('of'):
                rows.append(_row('unlocks', 'Unlock every arcade game, race series and challenge',
                                 {'completion': {'activities2': {'lines': [], 'extras': ['unlocks']}}},
                                 done=(x.get('done') == x.get('of')) or None, help='%d of %d unlocked' % (x['done'], x['of'])))
    out.append(_cat('activities', '100% & collectibles', rows, separate=True))

    if a2:
        ranges = next((l for l in a2['lines'] if l['key'] == 'shootingranges'), None)
        if ranges and ranges.get('items'):
            out.append(_cat('ranges', '100% & collectibles', [
                _row(x['id'], '%s · %s' % (x.get('rangeLabel') or x.get('range'), (x.get('tier') or '').capitalize()),
                     {'completion': {'activities2': {'lines': ['shootingranges'], 'level': 'full', 'courses': [x['id']]}}},
                     done=x.get('medalName') == 'gold' or None) for x in ranges['items']],
                'Gold medal on each shooting range course.'))

    rob = safe(robberies.read)
    fen = safe(fencing.read)
    rows = []
    if rob:
        for l in rob['lines']:
            rows.append(_row('rob-' + l['key'], '%s (%s)' % (l['label'].capitalize(), l.get('of')),
                             {'completion': {'robberies': {'lines': [l['key']], 'vaults': 'likely'}}},
                             done=l.get('done') or None, help='%s of %s done' % (l.get('value'), l.get('of'))))
    if fen:
        for l in fen['lines']:
            rows.append(_row('fence-' + l['key'], '%s fenced' % l['label'].capitalize(),
                             {'completion': {'fencing': {'lines': [l['key']], 'character': 'jason'}}},
                             done=l.get('done') or None, help='$%s of $%s' % (format(l.get('value') or 0, ','), format(l.get('of') or 0, ','))))
    out.append(_cat('robberies', '100% & collectibles', rows))
    if rob:
        out.append(_cat('robbery-spots', '100% & collectibles', [
            _row(x['id'], x['label'], {'completion': {'robberies': {'locations': [x['id']]}}},
                 done=x.get('fullyHit') or None, help=(x.get('type') or '').replace('_', ' ').capitalize() or None)
            for x in rob['locations'] if x.get('writable')], 'Each store, bank and stash robbed in full.'))

    gy = safe(gyms.read)
    if gy:
        out.append(_cat('gyms', '100% & collectibles', [
            _row(x['id'], x['label'], {'completion': {'gyms': {'gyms': [x['id']]}}}, done=x.get('owned') or None,
                 help=x.get('area')) for x in gy['gyms']], 'Gym memberships.'))

    ho = safe(hoops.read)
    if ho:
        out.append(_cat('hoops', '100% & collectibles', [
            _row(str(x['n']), 'Hoop %d · %s' % (x['n'] + 1, x.get('county') or ''),
                 {'completion': {'hoops': {'hoops': [x['n']], 'scored': True, 'county_counters': 'update'}}},
                 done=x.get('scored') or None) for x in ho['hoops']], 'Basketball hoops found and scored.'))

    dc = safe(discovery.read)
    if dc:
        out.append(_cat('places', 'Map & world', [
            _row(x['id'], x['label'], {'completion': {'discovery': {'categories': [x['name'] or x['id']]}}},
                 done=(x.get('state') == 'complete') or None, help='%d of %d found' % (x.get('found', 0), x.get('locations', 0)))
            for x in dc['categories'] if x['kind'] == 'place' and x.get('editable')],
            'Marks every location of a kind as discovered, so they show on the map.'))
        out.append(_cat('regions', 'Map & world', [
            _row(x['id'], 'Map icon group %d' % (i + 1), {'completion': {'discovery': {'categories': [x['id']], 'allow_unknown': True}}},
                 done=(x.get('state') == 'complete') or None, help='%d of %d found' % (x.get('found', 0), x.get('locations', 0)))
            for i, x in enumerate(x for x in dc['categories'] if x['kind'] == 'unknown' and x.get('editable'))],
            'Map categories the game does not name. They fill in the remaining map icons.'))

    cp = safe(compendium.read)
    if cp:
        for t in cp['types']:
            grp = t['group']
            extra = {'unverified_ok': True} if grp in ('vehicles', 'weapons') else {}
            out.append(_cat('compendium-' + grp, '100% & collectibles', [
                _row(x['id'], x.get('label') or x.get('name') or x['id'],
                     {'completion': {'compendium': dict({'groups': [grp], 'ids': [x['id']]}, **extra)}},
                     done=x.get('discovered') or None) for x in t['entries']],
                'Compendium entries marked as discovered.'))
    return [c for c in out if c]


def collectibles_cat(b):
    rows = [
        ('cards', 'Collectible cards: all 480', {'collectibles': {'categories': ['cards'], 'card_items': 'give', 'card_character': 'lucia'}},
         'The cards go into Lucia\'s inventory. Marked cards stay on the map.'),
        ('magazines', 'Magazines, books & comics', {'collectibles': {'categories': ['magazines']}}, None),
        ('bookswaps', 'Book swaps', {'collectibles': {'categories': ['bookswaps'], 'experimental': ['bookswaps']}}, None),
        ('watches', 'Luxury watches', {'collectibles': {'categories': ['watches'], 'watch_items': 'skip'}}, None),
        ('magazinestyles', 'Magazine styles', {'collectibles': {'categories': ['magazinestyles'], 'experimental': ['magazinestyles']}}, None),
        ('flamingos', 'Cocaine flamingos', {'collectibles': {'categories': ['flamingos'], 'experimental': ['flamingos']}}, None),
        ('extras', 'Ahol street art, gold doubloons and meteorites', {'collectibles': {'categories': ['extras'], 'experimental': ['extras']}}, None),
        ('waink', 'WAiNK It places and underwater finds', {'collectibles': {'categories': ['waink', 'underwater'], 'experimental': ['scantargets']}},
         'The game only allows these once the story is at 100%.'),
        ('kenton', "Kenton's treasures", {'collectibles': {'categories': ['kenton'], 'experimental': ['kenton']}},
         "Needs Kenton's missions Rivals and Maritime Disputes done."),
        ('playlists', 'Playlist posters', {'collectibles': {'categories': ['playlists'], 'experimental': ['unidentified']}},
         'Needs the story at 100% and the five Wyman cars.'),
    ]
    out = []
    try:
        import collectibles2
        found = {c['key']: c for c in collectibles2.read(b)['categories']}
    except Exception:
        found = {}
    gates = {'mission_scans': 'Opens once the story is finished.', 'kenton_missions': "Opens after Kenton's missions Rivals and Maritime Disputes."}
    for key, label, e, help in rows:
        c = found.get(key) or {}
        done = c.get('entries') and c.get('found', 0) >= c['entries']
        gate = gates.get(c.get('blocked'), c.get('blocked') and 'The game does not allow this yet.')
        out.append(_row(key, label, {'completion': e}, done=done or None, locked=gate or None,
                        help=None if gate else help or ('%d of %d found' % (c.get('found', 0), c['entries']) if c.get('entries') else None)))
    try:
        import money
        import savedit
        st = savedit.stunts(savedit.section(b, money.SEC_STAT))
        for g in st['groups']:
            out.append(_row('stunts-' + g['id'], '%s (%d)' % (g['label'], g['count']), {'stunts': [g['id']]},
                            done=(g.get('done', 0) >= g['count']) or None, help='%d of %d done' % (g.get('done', 0), g['count'])))
    except Exception:
        pass
    try:
        import vehicles_compendium
        vc = vehicles_compendium.read(b)
        ck = vc.get('checklist') or {}
        out.append(_row('vehicles', 'Base model vehicles', {'completion': {'vehicles': {'count': 'all'}}},
                        done=(ck.get('of') and ck.get('value', 0) >= ck['of']) or None,
                        help='%s of %s' % (ck.get('value'), ck.get('of'))))
    except Exception:
        pass
    out.append(_row('tasks', 'Optional tasks counter', {'completion': {'tasks': {'counter_only': True}}},
                    help='Raises the 100% line only; the tasks themselves are not recorded.'))
    out.append(_row('gangs', 'Gang locations counter', {'completion': {'gangs': {'counter_only': True}}},
                    help='Raises the 100% line only.'))
    out.append(_row('shopintros', 'Mod shop introductions seen', {'completion': {'shopIntros': {'experimental': True, 'mark': 'all'}}}))
    return _cat('collectibles', '100% & collectibles', out,
                'Each line fills one part of the 100% checklist. The overall % is worked out again after saving.')


# ---------------------------------------------------------------- trophies and cheats
TROPHY_EDITS = {
    'cunning_stunts': {'stunts': ['jumps', 'base', 'bridges']},
    'the_shootist': {'completion': {'activities2': {'lines': ['shootingranges'], 'level': 'full'}}},
    'top_fun': {'completion': {'activities2': {'lines': ['drones'], 'level': 'full'}}},
    'earn_cash_not_kudos': {'completion': {'activities2': {'lines': ['races'], 'level': 'full'}}},
    'stick_fiddler': {'completion': {'activities2': {'lines': ['videogames'], 'level': 'full'}}},
    'positive_mental_attitude': {'completion': {'activities': {'spots': 'all', 'character': 'lucia'}}},
    'fair_game': {'completion': {'activities2': {'lines': ['bret'], 'level': 'counter', 'unverified_ok': True}}},
    'one_last_thing': {'completion': {'challenges': {'categories': 'all'}}},
    'whip_it_good': {'completion': {'vehicles': {'count': 'min'}}},
    'maximum_withdrawal': {'completion': {'robberies': {'lines': ['vaults'], 'vaults': 'likely'}}},
    'the_goodtime_state': {'world': {'fog': 'known'}},
    'dime_on_the_dollar': {'completion': {'fencing': {'lines': ['markedbills'], 'character': 'jason'}}},
}


def trophy_cats(b):
    import challenges
    out = []
    try:
        ch = challenges.read_cheats(b)
        out.append(_cat('cheats', 'Trophies & cheats', [
            _row(x['id'], x['name'], {'completion': {'cheats': {'cheats': [x['id']], 'story_flag': False}}},
                 done=x.get('unlocked') or None,
                 help=' '.join(filter(None, [x.get('effect'), ' '.join(x.get('buttons') or [])]))) for x in ch['cheats']],
            'Unlocks cheats in the phone. Using a cheat turns off trophies and saving until you reload.'))
    except Exception:
        pass
    try:
        import trophydata
        tr = trophydata.read(b)
        rows = []
        for t in tr['trophies']:
            plan = TROPHY_EDITS.get(t['id'])
            if not plan:
                continue
            rows.append(_row(t['id'], t['name'], plan, help=t.get('req'), done=(t.get('state') == 'done') or None))
        out.append(_cat('trophies', 'Trophies & cheats', rows,
                        'Does the in-game work each trophy asks for, so the game awards it the next time it checks. '
                        'Nothing here touches your PlayStation or Xbox trophy list directly.', separate=True))
    except Exception:
        pass
    try:
        aw = challenges.read_awards(b)
        out.append(_cat('awards', 'Trophies & cheats', [
            _row(x['id'], 'Award %d' % (i + 1), {'completion': {'awards': {'awards': [x['id']]}}}, done=x.get('done') or None)
            for i, x in enumerate(aw['awards'])], "The game's own award list in the save, in the order the save keeps it."))
    except Exception:
        pass
    return [c for c in out if c]


# ---------------------------------------------------------------- map and world
def world_cats(b):
    import world
    import player
    import fog
    import radio
    import newsapp
    import phonecontacts
    out = []
    rows = []
    wd = world.read(b)
    clk = wd.get('clock') or {}
    rows.append(_value('hour', 'Time of day (hour)', {'world': {'time': {'hour': V, 'minute': 0}}}, clk.get('hour', 12), 0, 23,
                       presets=[{'label': 'Morning', 'value': 7}, {'label': 'Noon', 'value': 12}, {'label': 'Sunset', 'value': 19},
                                {'label': 'Midnight', 'value': 0}]))
    pl = player.read(b)
    rel = pl.get('relationship') or {}
    if rel.get('value') is not None:
        if rel.get('locked'):
            rows.append(_row('rel-unlock', 'Jason & Lucia relationship: unlock and set to max', {'world': {'relationshipForce': True}},
                             help='The story locked it at %s. This lifts the lock and fills it.' % rel['value']))
        else:
            rows.append(_value('rel', 'Jason & Lucia relationship', {'world': {'relationship': V}}, rel['value'],
                               rel.get('lowerCap', 0), rel.get('cap', 100), presets=[{'label': 'Max', 'value': rel.get('cap', 100)}]))
        rows.append(_row('rel-lock', 'Lock the relationship where it is', {'relationshipLock': True},
                         help='Nothing in the story can raise or lower it after this.'))
    f = fog.read(b)
    rows.append(_row('fog', 'Reveal the whole map', {'world': {'fog': 'known'}},
                     done=(f.get('missing') == 0) or None, help='%s of %s map areas uncovered' % (f.get('regions'), f.get('mapTotal'))))
    r = radio.read(b)
    if (r.get('lockedMusic') or 0) + (r.get('lockedTalk') or 0) or not (r.get('vault') or {}).get('unlocked'):
        rows.append(_row('radio', 'Radio: every station and song', {'world': {'radio': {'unlock': 'all', 'vault': True}}}))
    n = newsapp.read(b)
    if n.get('unread'):
        rows.append(_row('news', 'News app: mark every article read', {'world': {'news': {'read': 'all'}}},
                         help='%d unread' % n['unread']))
    out.append(_cat('world', 'Map & world', rows))

    c = phonecontacts.read(b)
    out.append(_cat('contacts', 'Map & world',
                    [_row('add-' + x['id'], x['name'], {'world': {'contacts': {'add': [x['id']]}}},
                          help='On %s\'s phone' % ' and '.join(NAMES.get(p, p) for p in x.get('phones') or []) if x.get('phones') else None)
                     for x in c.get('add') or []]
                    + [_row('back-' + x['id'], '%s (restore)' % x.get('name', x['id']), {'world': {'contacts': {'restore': [x['id']]}}})
                       for x in c.get('restore') or []],
                    'Contacts the phones are missing.'))
    return [c for c in out if c]


# ---------------------------------------------------------------- criminal profile
def profile_cats(b):
    import player
    pl = player.read(b)
    out = []
    lo, hi = pl.get('profileMin', -100), pl.get('profileMax', 4)
    for ch in pl['characters']:
        who = ch['key']
        rows = []
        for p in pl.get('profiles') or []:
            e = {'world': {who: {'profile': p['value'], 'profileLevel': p['level']}}}
            if ch.get('profileHeld') or (ch.get('profileLevel') or 0) > p['level']:
                e['world'][who]['profileForce'] = True
            rows.append(_row(p['key'], p['name'], e, done=(ch.get('profileTier') == p['key']) or None))
        shown = max(lo, min(hi, ch.get('profile') or 0))
        rows.append(_value('score', 'Exact score', {'world': {who: {'profile': V}}}, shown, lo, hi, decimals=True,
                           help='%s is the most professional, %s the most reckless.' % (hi, lo)))
        out.append(_cat('profile-' + who, NAMES[who], rows,
                        'How the police and the world see %s. Pick a profile, or set the exact score.' % NAMES[who], single=True))
    return out


# ---------------------------------------------------------------- stats
STAT_GROUPS = (
    ('combat', 'Stats: combat', {'kills', 'headshots', 'incapacitations', 'deaths', 'weaponaccuracy', 'timeincombat', 'heldduration',
                                 'accuracy', 'destroyed', 'owneddestroyed', 'vehiclesincapacitated'}),
    ('crime', 'Stats: crime & theft', {'reachedwantedlevel', 'evadedwantedlevel', 'timeinwantedlevel', 'longesttimeinwantedlevel', 'busted',
                                       'stolen', 'stolenvehicletype', 'stolenvehiclesbymethod', 'carjackings', 'holdups', 'holdupcash', 'robbed',
                                       'robbedtills', 'robbedsafes', 'robbedlockboxes', 'robbedvaults', 'robbedvaultsunique', 'robbedcashvalue',
                                       'hotwired', 'recognitionlost', 'heatcleared', 'lifetimeheatareaduration', 'ganglocationscleared',
                                       'ganglocationsdiscovered', 'successfulhits', 'valuestolen', 'uniqueencounters', 'vehiclesimpounded',
                                       'paynsprayed', None}),
    ('wellbeing', 'Stats: wellbeing & time', {'totalplayingtimems', 'time', 'timeused', 'dist', 'buffs', 'overpowers', 'numworkoutscompleted',
                                              'totalmeditations', 'uniquemeditations', 'numlevelups', 'numleveldowns', 'numconsumed',
                                              'gymmembershipowned', 'timetraveling'}),
    ('money', 'Stats: money', {'lifetimemoneyearned', 'lifetimemoneyspent', 'lifetimemoneylost', 'lifetimemoneyrecovered',
                               'huntingcashcollected', 'cashwon'}),
    ('progress', 'Stats: progress', {'totalprogressmade', 'challengescompleted', 'sidetaskscompleted', 'uniquestuntscompleted',
                                     'stuntjumpchallengescompleted', 'numfound', 'studied', 'kitscollected', 'hoopscored',
                                     'shootingrangegoldmedals', 'uniqueraceswon', 'propertiesowned'}),
)


def _stat_group(bname, qname):
    if bname == 'favoriteid':
        return None
    if bname == 'numused':
        return 'combat' if qname == 'ammo' else 'wellbeing'
    for key, _, names in STAT_GROUPS:
        if bname in names:
            return key
    return 'other'


def stats_cats(b):
    import money
    import savedit
    sec = savedit.section(b, money.SEC_STAT)
    t = savedit.stats_table(sec)
    names = t['names']
    prot = t['protected']
    rows = {}
    for g in t['groups']:
        for r in range(len(g['value'])):
            label = t['labels'].get('%s:%d' % (g['key'], r))
            if not label:
                continue
            bi, qi, oi = g['base'][r], g['qual'][r], g['owner'][r]
            if g['key'] in prot and bi in prot[g['key']]:
                continue
            grp = _stat_group(names['base'][bi], names['qual'][qi] if qi else '')
            if not grp:
                continue
            val = g['value'][r]
            ref = {'group': g['key'], 'row': r, 'base': bi, 'qual': qi, 'owner': oi, 'value': val, 'label': label}
            nice = label[:1] + label[1:].lower()
            if g['type'] == 'bool':
                row = _row('%s:%d' % (g['key'], r), nice, {'stats': [dict(ref, newValue=True)]}, done=bool(val) or None)
            else:
                flt = g['type'] == 'float'
                hi = savedit.TYPE_RANGE[g['type']][1]
                if oi in (1, 2):
                    hi = hi / 2 if flt else hi // 2      # the both-characters total is the sum and must still fit
                if not flt:
                    hi = min(hi, 2 ** 53 - 1)            # past this a number box can't hold it exactly
                row = _value('%s:%d' % (g['key'], r), nice, {'stats': [dict(ref, newValue=V)]}, val, 0,
                             max(hi, val), decimals=flt,
                             presets=[p for p in ({'label': 'Zero', 'value': 0}, {'label': '1,000', 'value': 1000},
                                                  {'label': '99,999', 'value': 99999}) if p['value'] <= hi])
            rows.setdefault(grp, []).append(row)
    out = []
    for key, label, _ in STAT_GROUPS + (('other', 'Stats: everything else', None),):
        rs = sorted(rows.get(key, []), key=lambda x: x['label'])
        out.append(_cat('stats-' + key, 'Stats', rs,
                        'The numbers on the game\'s own stats screens. A total for both characters updates itself '
                        'when it matched Lucia plus Jason before.'))
    return [c for c in out if c]


def _safe_list(fn, b):
    try:
        r = fn(b)
    except Exception:                            # one part that can't be read must not hide the rest
        return []
    if r is None:
        return []
    return r if isinstance(r, list) else [r]



# ---------------------------------------------------------------- story repairs
NOT_YET = 'This save has not reached it yet.'


def story_repairs(b):
    """Fixes for known places where the story or a side activity gets stuck, each offered only where this save shows
    the problem."""
    def safe(fn):
        try:
            return fn(b)
        except Exception:
            return None
    out = []
    import storyfixes
    for f in (safe(storyfixes.read) or {}).get('fixes', []):
        settled = f['state'] in ('done', 'armed')
        why = {'not_reached': NOT_YET, 'no_sign': "This save doesn't have this problem."}.get(f['state'], "Not needed in this save.")
        out.append(_row('fix-' + f['key'], f['name'], {'completion': {'storyFixes': {f['key']: True}}},
                        done=settled or None, locked=None if f['canFix'] or settled else why,
                        help='Re-arms the story step that was skipped. Load the save, switch to Lucia and walk around '
                             'for two or three minutes: Raul calls.'))
    import heistprep
    hp = safe(heistprep.read)
    if hp:
        intel = hp['intel']
        out.append(_row('fix-montyintel', "Monty's intel missing (The Cartel Heist)", {'completion': {'heistPrep': {'intel': True}}},
                        done=intel['have'] or None, locked=None if intel['canAdd'] or intel['have'] else NOT_YET,
                        help='Records the intel from The Missing Link, so the bank heist can go on.'))
        tw = hp['towers']
        out.append(_row('fix-towers', 'Cell towers rigged (Hidden Charges)', {'completion': {'heistPrep': {'towers': tw['of']}}},
                        done=(tw['count'] >= tw['of']) or None, locked=None if tw['canRaise'] or tw['count'] >= tw['of'] else NOT_YET,
                        help='%d of %d recorded.' % (tw['count'], tw['of'])))
    import storyblock
    sb = safe(storyblock.read)
    for m in (sb or {}).get('missions', []):
        if m.get('done') or not m.get('canFix'):
            continue
        out.append(_row('block-' + m['id'], '%s can’t start' % m['title'], {'completion': {'storyBlock': {'missions': [m['id']]}}},
                        help='The mission gives or sells %s you already own, so it can stall. This takes those items off '
                             'until the mission hands them out.' % ('clothes' if m.get('kind') == 'clothing' else 'guns')))
    import hideoutwatches
    hw = safe(hideoutwatches.read)
    if hw and hw.get('offered'):
        out.append(_row('fix-watches', 'Gang hideout says key items are missing', {'completion': {'hideoutWatches': {'locations': 'all'}}},
                        help='Takes back the one watch that keeps a looted hideout from counting as done.'))
    import socialposts
    for e in (safe(socialposts.read) or {}).get('events', []):
        if e['kind'] == 'task':
            continue
        out.append(_row('event-' + e['key'], 'Missed event: %s' % e['name'], {'completion': {'missedEvents': {e['key']: True}}},
                        done=(e['state'] == 'done' or e.get('alreadyOn')) or None,
                        locked=None if e['canReoffer'] or e['state'] == 'done' else NOT_YET if e['state'] == 'not_reached' else "Not missed in this save.",
                        help='Offers the time-limited event again.'))
    import encounters
    for f in (safe(encounters.read) or {}).get('families', []):
        if not f['canReset']:
            continue
        out.append(_row('enc-' + f['id'], 'Street encounter back: %s' % f['name'], {'completion': {'encounters': {'experimental': True, 'families': [f['id']]}}},
                        help='Clears the cooldown that stops it from ever coming back.'))
    import sidemissions
    sm = safe(sidemissions.read)
    if sm:
        offered = [t for t in sm['tasks'] if t['state'] == 'offered']
        for t in offered:
            if t['title']:
                out.append(_row('side-' + t['id'], 'Pass side task: %s' % t['title'], {'completion': {'sidemissions': {'experimental': True, 'tasks': [t['id']]}}},
                                help='Records it as done the way the game does. Its reward is not given.'))
        rest = [t['id'] for t in offered if not t['title']]
        if rest:
            out.append(_row('side-objectives', 'Pass the other open side objectives (%d)' % len(rest),
                            {'completion': {'sidemissions': {'experimental': True, 'tasks': rest}}},
                            help='Records them as done the way the game does. Rewards are not given.'))
    return [_cat('story-repairs', 'Story repairs', out,
                 'Each fix is only offered where this save shows the problem. Rows you can’t pick say why.', separate=True)]


def build(b, extra=()):
    cats = []
    for fn in (boosts, money_rows, inventory_cats, barber_cats, outfit_cats, wardrobe_tools, *extra, garage_cats, world_cats, profile_cats, collectibles_cat, completion_cats, story_repairs,
               trophy_cats, stats_cats):
        cats += [c for c in _safe_list(fn, b) if c]
    return cats
