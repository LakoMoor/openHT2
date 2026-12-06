"""Golden generator for 0x5f6820 volume kinds 2 (sphere inside), 3 (cylinder outside), 4 (cylinder inside),
both point (mode=0) and sphere-swept (mode=2) queries.
Row: kind, mode, rad (hex), geom (hex), start (hex), end (hex), ret (hex), out_start (hex), out_end (hex)."""
import pathlib, random, struct, math
from collections import Counter
from emu import Emu, OBJ_BASE
from unicorn.x86_const import UC_X86_REG_EAX

r = random.Random(0x5f6820234)
e = Emu()
F = lambda *v: struct.pack('<%df' % len(v), *v)
U = lambda *v: struct.pack('<%dI' % len(v), *v)

VOL = OBJ_BASE + 0x10000
GEOM = OBJ_BASE + 0x10100
START = OBJ_BASE + 0x10200
END = OBJ_BASE + 0x10220

e.write(0x702650, F(0, 0, 0))

def unit3():
    v = [r.uniform(-1, 1) for _ in range(3)]
    l = math.sqrt(sum(x * x for x in v)) or 1.0
    return [x / l for x in v]

rows = []
hits = Counter()
for kind in (2, 3, 4):
    count = 0
    while count < 200:
        mode = r.choice([0, 2])
        rad = r.choice([0.0, 0.3, 0.8, 1.5]) if mode == 2 else 0.0
        c = [r.uniform(-5, 5) for _ in range(3)]
        if kind == 2:
            sr = r.uniform(1.5, 6.0)
            geom = F(c[0], c[1], c[2], sr)
            s = [c[i] + r.uniform(-sr * 1.4, sr * 1.4) for i in range(3)]
            en = [c[i] + r.uniform(-sr * 1.4, sr * 1.4) for i in range(3)]
        else:
            ax = unit3()
            cr = r.uniform(1.2, 5.0)
            ch = r.uniform(1.5, 6.0)
            geom = F(c[0], c[1], c[2], ax[0], ax[1], ax[2], cr, ch)
            s = [c[i] + r.uniform(-cr * 1.5, cr * 1.5) for i in range(3)]
            en = [c[i] + r.uniform(-cr * 1.5, cr * 1.5) for i in range(3)]
        s_b, e_b, rad_b = F(*s), F(*en), F(rad)
        rad_f = struct.unpack('<f', rad_b)[0]
        e.write(VOL, U(kind, 0, GEOM))
        e.write(GEOM, geom)
        e.write(START, s_b)
        e.write(END, e_b)
        e.call(0x5f6820, [mode, START, END, rad_f], 'iiif', this=VOL)
        ret = e.mu.reg_read(UC_X86_REG_EAX)
        os_b = e.read(START, 12)
        oe_b = e.read(END, 12)
        hits[(kind, mode, ret)] += 1
        rows.append('\t'.join([
            str(kind), str(mode), rad_b.hex(), geom.hex(), s_b.hex(), e_b.hex(),
            '%x' % ret, os_b.hex(), oe_b.hex(),
        ]))
        count += 1

pathlib.Path(__file__).with_name('golden_shape_vol234.tsv').write_text('\n'.join(rows) + '\n')
print('rows:', len(rows), dict(sorted(hits.items())))
