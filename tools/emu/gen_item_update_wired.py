"""End-to-end golden generator for 0x582c30 (moving_item_update_wired): runs 0x582c30 unmodified with REAL
0x57c9e0, 0x57e2e0, 0x57e540, 0x580a00, 0x5808c0, 0x581990 (and 0x57eae0, 0x58cf30), and 0x588090.
Only external virtuals (+0x1c/+0x90/+0x94/+0xa0/+0xc8/+0xdc), scene/registry hooks (0x4e5ba7, 0x4d8a20, 0x5ef2b0,
0x5e19b0, 0x5e19d0, 0x5e19f0, 0x5e1a10, 0x4e6749, 0x586b40, 0x5c82f0), and diagnostic reports/logs (0x4e2821, 0x4e260c,
0x61cca9, 0x4e7a19) are hooked.
Row: flags, dt, words (addr:hex), stub_cfg, diff of THIS (0x1000), diff of OTHER (0x1000), events."""
import pathlib, random, struct, math
from collections import Counter
from emu import Emu, OBJ_BASE, STUB

r = random.Random(0x582c301)
e = Emu()
F = lambda *v: struct.pack('<%df' % len(v), *v)
U = lambda *v: struct.pack('<%dI' % len(v), *v)

THIS, OTHER, VT, CLK = OBJ_BASE + 0x10000, OBJ_BASE + 0x12000, OBJ_BASE + 0x14000, OBJ_BASE + 0x16000
NODE1, NODE2, PARENT = OBJ_BASE + 0x17000, OBJ_BASE + 0x17200, OBJ_BASE + 0x17400
NAME1, NAME2 = OBJ_BASE + 0x17600, OBJ_BASE + 0x17700

e.write(0x7025f0, F(1, 0, 0, 0, 1, 0, 0, 0, 1, 0, 0, 0))
e.write(0x702620, F(0, 1, 0))
e.write(0x702630, F(0, 0, 1))
e.write(0x702640, F(1, 0, 0))
e.write(0x702650, F(0, 0, 0))

ev, st = [], {}
hx = lambda a, n: e.read(a, n).hex()
def cstr(a):
    if a == 0: return ''
    return e.read(a, 64).split(b'\x00', 1)[0].hex()

def virt(slot, nargs, fmt):
    addr = STUB + 0x500 + 0x20 * (slot // 4)
    def f(emu):
        ev.append(fmt(emu))
        if slot == 0xdc:
            e.write(emu.arg(0), st['vdc'])
        return 0
    e.hook_thiscall(addr, f, nargs)
    e.set_u32(VT + slot, addr)

virt(0x1c, 1, lambda emu: 'v1c|%x|%x' % (emu.ecx, emu.arg(0)))
virt(0x90, 2, lambda emu: 'v90|%s|%s|%x' % ('a' if emu.ecx == THIS else 'b', hx(emu.arg(0), 12), emu.arg(1)))
virt(0x94, 2, lambda emu: 'v94|%s|%s|%x' % ('a' if emu.ecx == THIS else 'b', hx(emu.arg(0), 12), emu.arg(1)))
virt(0xa0, 1, lambda emu: 'va0|%s' % hx(emu.arg(0), 0xd0))
virt(0xc8, 3, lambda emu: 'vc8|%x|%x|%x' % (emu.arg(0), emu.arg(1), emu.arg(2)))
virt(0xdc, 1, lambda emu: 'vdc')

e.hook_ret(0x4e5ba7, lambda emu: (ev.append('room|%x' % emu.arg(0)), st['room'])[1])
e.hook_ret(0x4d8a20, lambda emu: (ev.append('4d8a20|%x' % emu.arg(0)), 0)[1])
e.hook_ret(0x5ef2b0, lambda emu: (ev.append('find|%x|%s' % (emu.arg(0), cstr(emu.arg(1)))), 0)[1])
e.hook_ret(0x5e19b0, lambda emu: (ev.append('setx|%x|%x|%s' % (emu.arg(0), emu.arg(1), hx(emu.arg(2), 48))), 0)[1])
e.hook_ret(0x5e19d0, lambda emu: (ev.append('wldx|%x' % emu.arg(0)), e.write(emu.arg(1), st['mat_wld']), 0)[2])
e.hook_ret(0x5e19f0, lambda emu: (ev.append('getx|%x' % emu.arg(0)), e.write(emu.arg(1), st['mat_get']), 0)[2])
e.hook_ret(0x5e1a10, lambda emu: (ev.append('case|%x|%x' % (emu.arg(0), emu.arg(1))), 0)[1])
e.hook_ret(0x4e6749, lambda emu: (ev.append('ray|%x' % emu.arg(0)), 0)[1])
e.hook_thiscall(0x586b40, lambda emu: (ev.append('586b40|%x|%s' % (emu.ecx, cstr(emu.arg(0)))), 0)[1], 2)
e.hook_ret(0x5c82f0, lambda emu: (ev.append('5c82f0|%s|%x|%x' % (hx(emu.arg(0), 12), emu.arg(1), emu.arg(2))), 0)[1])
e.hook_ret(0x4e2821, lambda emu: (ev.append('rng|%s|%x|%x' % (hx(emu.arg(0), 12), emu.arg(1), emu.arg(2))), 0)[1])
e.hook_ret(0x4e260c, lambda emu: (ev.append('log'), 0)[1])
e.hook_ret(0x61cca9, lambda emu: 0)
e.hook_ret(0x4e7a19, lambda emu: 0)

def rot():
    a, b, c = [r.uniform(-3, 3) for _ in range(3)]
    ca, sa, cb, sb, cc, sc_ = math.cos(a), math.sin(a), math.cos(b), math.sin(b), math.cos(c), math.sin(c)
    rx = [[1, 0, 0], [0, ca, sa], [0, -sa, ca]]; ry = [[cb, 0, -sb], [0, 1, 0], [sb, 0, cb]]; rz = [[cc, sc_, 0], [-sc_, cc, 0], [0, 0, 1]]
    mul = lambda p, q: [[sum(p[i][k] * q[k][j] for k in range(3)) for j in range(3)] for i in range(3)]
    mm = mul(mul(rx, ry), rz)
    return [x for row in mm for x in row]

def has_nan(blob):
    return any((struct.unpack('<I', blob[i:i + 4])[0] & 0x7f800000) == 0x7f800000 and (struct.unpack('<I', blob[i:i + 4])[0] & 0x7fffff) for i in range(0, len(blob) - 3, 4))

val = lambda k: r.choice([0.0, 1.0, -1.0, r.uniform(-k, k)])
rows = []
skipped = 0
while len(rows) < 300:
    ev.clear()
    e.write(THIS, bytes(0x1000))
    e.write(OTHER, bytes(0x1000))
    for nd in (NODE1, NODE2, PARENT):
        e.write(nd, bytes(0x100))
    w = {}
    put = lambda a, b: w.__setitem__(a, b)
    for body in (THIS, OTHER):
        put(body, U(VT))
        put(body + 0x18c, F(r.choice([1000.0, 5000.0, 12000.0])))
        put(body + 0x194, F(*[r.choice([0.5, 1.0, 2.0]) for _ in range(3)]))
        put(body + 0x1a0, F(*[val(10) for _ in range(3)]))
        put(body + 0x1ac, F(*[val(3) for _ in range(3)]))
        put(body + 0x1b8, F(*[val(3) for _ in range(3)]))
        put(body + 0x1dc, F(*[val(2) for _ in range(3)]))
        put(body + 0x1e8, F(*[val(2) for _ in range(3)]))
        put(body + 0x590, F(r.choice([0.0, 0.5, 1.0])))
        put(body + 0x594, F(r.choice([0.0, 0.5, 1.0])))
        put(body + 0xcc4, F(r.choice([1.0, 10.0, 500.0, 5000.0])))
        put(body + 0xcd0, F(r.choice([0.5, 1.0, 2.0])))
        put(body + 0xcd8, F(*[r.choice([0.5, 1.0, 2.0]) for _ in range(3)]))
        put(body + 0xce4, F(*[val(2) for _ in range(6)]))
        put(body + 0xdf8, U(r.choice([0, 1, 3])))
        put(body + 0x140, U(0x67d000))
        for base in (0x1f4, 0x224, 0x284, 0x6a0, 0x700, 0x730, 0x760, 0xc64, 0xc94):
            put(body + base, F(*(rot() + [val(5) for _ in range(3)])))

    # Pick branch explicitly to guarantee every branch is well-tested
    branch = len(rows) % 6
    k = r.choice([0, 1])
    put(THIS + 0x598, struct.pack('<i', k))
    put(THIS + 0x690, struct.pack('<i', k + 1))
    put(THIS + 0x404, U(0))
    put(THIS + 0x3f4, U(0))
    put(THIS + 0x68c, U(0))
    put(THIS + 0x58c, U(0))
    put(THIS + 0xd88, U(0))
    put(THIS + 0x5a4, F(val(2)))
    put(THIS + 0x5ac, F(val(2)))
    put(THIS + 0x5b0, F(r.choice([0.5, 1.0, 2.0])))
    put(THIS + 0xc48, F(0.0))
    put(THIS + 0x7f4, U(0))
    put(THIS + 0xaa0, U(0))
    put(THIS + 0x698, U(1))
    put(THIS + 0x688, struct.pack('<i', r.choice([0, 1, 0x8000000]) if branch == 2 else 0))

    # Normal vector (unit)
    nv = [val(1) for _ in range(3)]
    nlen = math.sqrt(sum(x * x for x in nv)) or 1.0
    nv = [x / nlen for x in nv]
    if branch == 5:
        nv = [0.0, 0.0, 0.9]
    put(THIS + 0x5b8, F(r.uniform(-0.2, 0.2)))
    put(THIS + 0x5b8 + 4, F(*(rot() + [val(5) for _ in range(3)])))
    put(THIS + 0x5b8 + 0x34, F(*[val(5) for _ in range(3)]))
    put(THIS + 0x5b8 + 0x40, F(*nv))
    put(THIS + 0x5b8 + 0x74, U(OTHER if branch == 2 else 0))

    put(OTHER + 0x188, U(r.choice([1, 2, 3])))
    put(OTHER + 0x5a0, U(r.choice([0, 1])))
    put(0x6f653c, U(OTHER + 0x178 + 4))
    put(OTHER + 0x180, U(0))
    put(0x696be0, F(r.choice([0.5, 1.0, 5.0])))

    flags = 0
    if branch == 0:  # 0x57e2e0 contact_place
        flags = 4
        put(THIS + 0x188, U(2))
    elif branch == 1:  # 0x57e540 contact_friction
        put(THIS + 0x188, U(1))
    elif branch == 2:  # 0x581990 contact_pair
        put(THIS + 0x188, U(2))
    elif branch == 3:  # 0x588090 anim_hit (+ 0x580a00 fallback)
        put(THIS + 0x188, U(2))
        put(THIS + 0x37c, U(4))
        put(THIS + 0x4b8, U(r.choice([1, 2, 3])))
        put(THIS + 0x4bc, U(NODE2))
        put(THIS + 0x4c0, U(NODE1))
        put(THIS + 0x4c4, F(*[val(2) for _ in range(3)]))
        put(NAME1, b'e_post\x00' + bytes(9))
        put(NAME2, b'room\x00' + bytes(11))
        put(NODE1 + 0x0c, U(NAME1))
        put(NODE1 + 0x2c, U(PARENT))
        put(PARENT + 0x0c, U(NAME2))
    elif branch == 4:  # 0x580a00 contact_response
        put(THIS + 0x188, U(2))
        put(THIS + 0x37c, U(0))
        flags = 8
    else:  # 0x5808c0 contact_response_rough
        put(THIS + 0x188, U(2))
        put(THIS + 0x37c, U(0))
        put(THIS + 0x5b8 + 0x48, F(0.9))

    put(0x6974c2, struct.pack('<h', 0))
    put(0x6974c4, U(CLK))
    put(CLK + 0xb90, struct.pack('<d', 1.0 / 60.0))
    put(CLK + 0xb98, struct.pack('<d', 10.0))

    dt = struct.unpack('<f', F(r.choice([1.0 / 60.0, 0.02, 0.05])))[0]
    st['vdc'] = F(*[val(1) for _ in range(3)])
    st['room'] = 0
    st['mat_get'] = F(*(rot() + [val(3) for _ in range(3)]))
    st['mat_wld'] = F(*(rot() + [val(3) for _ in range(3)]))

    for o, b in w.items():
        e.write(o, b)
    a0, b0 = e.read(THIS, 0x1000), e.read(OTHER, 0x1000)
    e.call(0x582c30, [flags, dt], 'if', this=THIS)
    a1, b1 = e.read(THIS, 0x1000), e.read(OTHER, 0x1000)
    if has_nan(a1) or has_nan(b1) or any(has_nan(bytes.fromhex(x.split('|')[2])) for x in ev if x.startswith(('v90|', 'v94|'))) or any(has_nan(bytes.fromhex(x.split('|')[1])) for x in ev if x.startswith(('rng|', '5c82f0|'))):
        skipped += 1
        continue
    dd = lambda x, y: ','.join('%x:%s' % (i, y[i:i + 4].hex()) for i in range(0, len(x), 4) if x[i:i + 4] != y[i:i + 4])
    cfg = '|'.join([st['vdc'].hex(), st['mat_get'].hex(), st['mat_wld'].hex()])
    rows.append('\t'.join([
        '%x' % flags,
        '%x' % struct.unpack('<I', F(dt))[0],
        ','.join('%x:%s' % (o, b.hex()) for o, b in w.items()),
        cfg,
        dd(a0, a1),
        dd(b0, b1),
        ';'.join(ev),
    ]))

pathlib.Path(__file__).with_name('golden_item_update_wired.tsv').write_text('\n'.join(rows) + '\n')
print('skipped:', skipped, 'rows:', len(rows), Counter(t.split('|')[0] for x in rows for t in x.split('\t')[6].split(';') if t))
