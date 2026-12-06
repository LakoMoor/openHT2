"""0x588090 (MovingItem animated/knockable object hit, thiscall, 0 args) runs unmodified with the real math/matrix/CRT/contact_response helpers;
stubs: virtuals +0x90/+0x94, 0x4d8a20, 0x5ef2b0, 0x5e19b0, 0x5e19d0, 0x5e19f0, 0x5e1a10, 0x4e5ba7, 0x4e6749, 0x586b40, 0x5c82f0, 0x4e260c, 0x61cca9.
Cases whose outputs contain NaN are skipped.
Row: words (addr:hex), stub_cfg, ret_eax (hex), diff of this (0x1000), events."""
import pathlib, random, struct, math
from collections import Counter
from emu import Emu, OBJ_BASE, STUB
from unicorn.x86_const import UC_X86_REG_EAX

r = random.Random(0x588090)
e = Emu()
F = lambda *v: struct.pack('<%df' % len(v), *v)
U = lambda *v: struct.pack('<%dI' % len(v), *v)

THIS, VT = OBJ_BASE + 0x10000, OBJ_BASE + 0x14000
NODE1, NODE2, NODE3, NODE4, PARENT = (OBJ_BASE + 0x15000 + 0x200 * i for i in range(5))
NAME1, NAME2, NAME3 = (OBJ_BASE + 0x16000 + 0x100 * i for i in range(3))
REG_OBJ = OBJ_BASE + 0x17000

e.write(0x7025f0, F(1, 0, 0, 0, 1, 0, 0, 0, 1, 0, 0, 0))
e.write(0x702620, F(0, 1, 0))
e.write(0x702630, F(0, 0, 1))
e.write(0x702640, F(1, 0, 0))
e.write(0x702650, F(0, 0, 0))

ev, st = [], {}
hx = lambda a, n: e.read(a, n).hex()
def cstr(a):
    if a == 0: return ''
    b = e.read(a, 64)
    return b.split(b'\x00', 1)[0].hex()

for slot, name in ((0x90, 'v90'), (0x94, 'v94')):
    addr = STUB + 0x500 + 0x10 * (slot // 4)
    e.hook_thiscall(addr, (lambda nm: lambda emu: (ev.append('%s|%s|%x' % (nm, hx(emu.arg(0), 12), emu.arg(1))), 0)[1])(name), 2)
    e.set_u32(VT + slot, addr)

def h_4d8a20(emu):
    k = emu.arg(0)
    ev.append('4d8a20|%x' % k)
    return st['r4d8a20']

def h_5ef2b0(emu):
    root, name = emu.arg(0), emu.arg(1)
    ev.append('find|%x|%s' % (root, cstr(name)))
    idx = st['find_i']
    st['find_i'] = idx + 1
    res = st['finds'][idx] if idx < len(st['finds']) else 0
    return res

def h_5e19b0(emu):
    ev.append('setx|%x|%x|%s' % (emu.arg(0), emu.arg(1), hx(emu.arg(2), 48)))
    return 0

def h_5e19d0(emu):
    ev.append('wldx|%x' % emu.arg(0))
    e.write(emu.arg(1), st['mat_wld'])
    return 0

def h_5e19f0(emu):
    ev.append('getx|%x' % emu.arg(0))
    e.write(emu.arg(1), st['mat_get'])
    return 0

def h_5e1a10(emu):
    ev.append('case|%x|%x' % (emu.arg(0), emu.arg(1)))
    return 0

def h_4e5ba7(emu):
    ev.append('room|%x|%s|%s' % (emu.arg(0), hx(emu.arg(1), 12), hx(emu.arg(2), 12)))
    return st['room']

def h_4e6749(emu):
    ev.append('ray|%x|%s|%s' % (emu.arg(0), hx(emu.arg(1), 12), hx(emu.arg(2), 12)))
    if st['ray_hit']:
        e.write(emu.arg(3), st['ray_out'])
    return st['ray_hit']

def h_586b40(emu):
    ev.append('586b40|%x|%s|%s' % (emu.ecx, cstr(emu.arg(0)), hx(emu.arg(1), 48)))
    return 0

def h_5c82f0(emu):
    ev.append('5c82f0|%s|%x|%x' % (hx(emu.arg(0), 12), emu.arg(1), emu.arg(2)))
    return 0

e.hook_ret(0x4d8a20, h_4d8a20)
e.hook_ret(0x5ef2b0, h_5ef2b0)
e.hook_ret(0x5e19b0, h_5e19b0)
e.hook_ret(0x5e19d0, h_5e19d0)
e.hook_ret(0x5e19f0, h_5e19f0)
e.hook_ret(0x5e1a10, h_5e1a10)
e.hook_ret(0x4e5ba7, h_4e5ba7)
e.hook_ret(0x4e6749, h_4e6749)
e.hook_thiscall(0x586b40, h_586b40, 2)
e.hook_ret(0x5c82f0, h_5c82f0)
e.hook_ret(0x4e260c, lambda emu: (ev.append('log'), 0)[1])
e.hook_ret(0x61cca9, lambda emu: 0)

def rot():
    a, b, c = [r.uniform(-3, 3) for _ in range(3)]
    ca, sa, cb, sb, cc, sc_ = math.cos(a), math.sin(a), math.cos(b), math.sin(b), math.cos(c), math.sin(c)
    rx = [[1, 0, 0], [0, ca, sa], [0, -sa, ca]]; ry = [[cb, 0, -sb], [0, 1, 0], [sb, 0, cb]]; rz = [[cc, sc_, 0], [-sc_, cc, 0], [0, 0, 1]]
    mul = lambda p, q: [[sum(p[i][k] * q[k][j] for k in range(3)) for j in range(3)] for i in range(3)]
    mm = mul(mul(rx, ry), rz)
    return [x for row in mm for x in row]

def has_nan(blob):
    return any((struct.unpack('<I', blob[i:i + 4])[0] & 0x7f800000) == 0x7f800000 and (struct.unpack('<I', blob[i:i + 4])[0] & 0x7fffff) for i in range(0, len(blob) - 3, 4))

val = lambda k: r.choice([0.0, 1.0, -1.0, r.uniform(-k, k), r.uniform(-k, k)])
rows = []
skipped = 0
while len(rows) < 600:
    ev.clear()
    e.write(THIS, bytes(0x1000))
    for nd in (NODE1, NODE2, NODE3, NODE4, PARENT, REG_OBJ):
        e.write(nd, bytes(0x200))
    w = {}
    put = lambda a, b: w.__setitem__(a, b)
    put(THIS, U(VT))
    what = r.choice([0, 1, 1, 2, 2, 3, 4, 4, 5, 5, 6, 6, 7])
    put(THIS + 0x4b8, U(what))
    put(THIS + 0x4bc, U(NODE2 if what in (1, 4, 5, 6) else r.choice([0, NODE2])))
    put(THIS + 0x4c0, U(0 if r.random() < 0.08 else NODE1))
    put(THIS + 0x4c4, F(*[val(2) for _ in range(3)]))
    if what == 6:
        s1 = r.choice([b'signA\x00', b'e_lamp\x00', b'post1\x00'])
        s2 = r.choice([b'subB\x00', b'head2\x00'])
        put(THIS + 0x4d0, s1 + s2 + bytes(max(0, 32 - len(s1) - len(s2))))
    else:
        put(THIS + 0x4d0, U(r.choice([0, 1, 42])))
    nm1 = r.choice([b'e_sign\x00', b'post\x00', b'e_tl\x00'])
    nm2 = r.choice([b'parent_room\x00', b'e_root\x00'])
    nm3 = r.choice([b'e_head\x00', b'lamp\x00'])
    put(NAME1, nm1 + b'\x00' * (16 - len(nm1)))
    put(NAME2, nm2 + b'\x00' * (16 - len(nm2)))
    put(NAME3, nm3 + b'\x00' * (16 - len(nm3)))
    put(NODE1 + 0x0c, U(NAME1))
    put(NODE1 + 0x2c, U(PARENT if r.random() < 0.85 else 0))
    put(NODE2 + 0x0c, U(NAME3))
    put(NODE2 + 0x2c, U(PARENT if r.random() < 0.85 else 0))
    put(PARENT + 0x0c, U(NAME2))
    put(NODE3 + 0x88, U(1))
    put(NODE4 + 0x88, U(1))

    put(THIS + 0x18c, F(r.choice([10.0, 1000.0, 5000.0, 12000.0, 25000.0, r.uniform(500.0, 20000.0)])))
    put(THIS + 0x584, U(r.choice([0, 0, 1, 5])))
    put(THIS + 0x588, F(r.choice([0.0, 0.2, 0.8, 1.0])))
    put(THIS + 0x194, F(*[r.choice([1.0, 2.0, r.uniform(0.2, 5.0)]) for _ in range(3)]))
    put(THIS + 0x1a0, F(*[val(25) for _ in range(3)]))
    put(THIS + 0x1ac, F(*[val(5) for _ in range(3)]))
    put(THIS + 0x1b8, F(*[val(5) for _ in range(3)]))
    put(THIS + 0x1f4, F(*(rot() + [val(10) for _ in range(3)])))
    put(THIS + 0x218, F(*[val(10) for _ in range(3)]))
    put(THIS + 0x3c4, F(*[val(10) for _ in range(3)]))
    put(THIS + 0x3d0, F(*[val(1) for _ in range(3)]))
    put(THIS + 0x590, F(r.choice([0.0, 0.5, 1.0, r.uniform(0, 2)])))
    put(THIS + 0x594, F(r.choice([0.0, 0.5, 1.0, r.uniform(0, 2)])))
    put(THIS + 0xc64, F(*(rot() + [val(10) for _ in range(3)])))
    put(THIS + 0xc94, F(*(rot() + [val(10) for _ in range(3)])))
    put(THIS + 0xcc4, F(r.choice([10.0, 1000.0, 5000.0, 12000.0, 25000.0, r.uniform(500.0, 20000.0)])))
    put(THIS + 0xcd0, F(r.choice([0.5, 1.0, r.uniform(0.1, 3.0)])))
    put(THIS + 0xcd8, F(*[r.choice([0.5, 1.0, r.uniform(0.2, 2.0)]) for _ in range(3)]))

    st['r4d8a20'] = r.choice([0, REG_OBJ])
    st['find_i'] = 0
    st['finds'] = [r.choice([0, NODE3]), r.choice([0, NODE4]), r.choice([0, NODE2]), r.choice([0, NODE3]), r.choice([0, NODE4]), r.choice([0, NODE2])]
    st['mat_get'] = F(*(rot() + [val(5) for _ in range(3)]))
    st['mat_wld'] = F(*(rot() + [val(5) for _ in range(3)]))
    st['room'] = r.choice([0, 0x2222])
    st['ray_hit'] = r.choice([0, 1])
    st['ray_out'] = F(*[val(5) for _ in range(3)])

    for o, b in w.items():
        e.write(o, b)
    t0 = e.read(THIS, 0x1000)
    e.call(0x588090, [], '', this=THIS)
    ret = e.mu.reg_read(UC_X86_REG_EAX)
    t1 = e.read(THIS, 0x1000)
    n3_88 = struct.unpack('<I', e.read(NODE3 + 0x88, 4))[0]
    n4_88 = struct.unpack('<I', e.read(NODE4 + 0x88, 4))[0]
    n3_28 = struct.unpack('<I', e.read(NODE3 + 0x28, 4))[0]
    n4_28 = struct.unpack('<I', e.read(NODE4 + 0x28, 4))[0]
    reg_128 = struct.unpack('<I', e.read(REG_OBJ + 0x128, 4))[0]
    if has_nan(t1) or any(has_nan(bytes.fromhex(x.split('|')[1])) for x in ev if x.startswith(('v90|', 'v94|', '5c82f0|'))) or any(has_nan(bytes.fromhex(x.split('|')[3])) for x in ev if x.startswith('setx|')):
        skipped += 1
        continue
    dd = lambda x, y: ','.join('%x:%s' % (i, y[i:i + 4].hex()) for i in range(0, len(x), 4) if x[i:i + 4] != y[i:i + 4])
    cfg = '|'.join([
        '%x' % st['r4d8a20'],
        ','.join('%x' % x for x in st['finds']),
        st['mat_get'].hex(),
        st['mat_wld'].hex(),
        '%x' % st['room'],
        '%x' % st['ray_hit'],
        st['ray_out'].hex(),
    ])
    rows.append('\t'.join([
        ','.join('%x:%s' % (o, b.hex()) for o, b in w.items()),
        cfg,
        '%x,%x,%x,%x,%x,%x' % (ret & 0xffffffff, n3_88, n4_88, n3_28, n4_28, reg_128),
        dd(t0, t1),
        ';'.join(ev),
    ]))

pathlib.Path(__file__).with_name('golden_item_8090.tsv').write_text('\n'.join(rows) + '\n')
print('skipped:', skipped, 'rows:', len(rows), Counter(t.split('|')[0] for x in rows for t in x.split('\t')[4].split(';') if t))
