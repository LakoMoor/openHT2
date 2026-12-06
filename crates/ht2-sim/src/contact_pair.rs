//! `0x581990(a, rec, flags, scale)`: a contact of the body `a` with the world object `[rec+0x74]` (`contact_pair`).

use crate::contact_resolve::{contact_resolve, ResolveOwner};
use crate::instruments::{object_matrix_select, world_object_by_id};
use crate::matrix::{mat_look, mat_mul, mat_translation, vec_scale_in_place};
use crate::moving_item::{contact_response, matrix_pose_f32, moving_item_flags_reset, ContactSolveLog, ItemVirtuals};
use crate::mem::Mem;

struct Resp<'a>(&'a mut dyn ResolveOwner);
impl ItemVirtuals for Resp<'_> {
    fn virt(&mut self, m: &mut Mem, this: u32, slot: u32, args: &[u32]) {
        self.0.virt(m, this, slot, args);
    }
}
impl ContactSolveLog for Resp<'_> {
    fn format(&mut self, _m: &mut Mem, _a2: u32, _a24: u32, _a28: u32) {}
    fn log(&mut self, _text: u32) {
        self.0.log();
    }
}

/// `0x581990(a, rec, flags, scale)` (cdecl, frame `0x114`). The object `b` is looked up by `[rec+0x74]` (`0x57c9e0`); when it is missing
/// or its mode `[b+0x188]` is neither 1 nor 2, falls back to single-body contact response `0x580a00(a, rec+0x34, rec+0x40)`. Otherwise,
/// with flag `0x8000000` the pose of `b` is rebuilt from the matrix at `rec+4`: `0x4e2fb4` gives position and three angles, both scaled
/// by `scale` (`0x5ab620`, the first angle negated); the new matrix of `b` (`+0xc64`) is
/// `look(angles, roll = |angles|) * matrix(b) * translation(position)`. Then `0x57eae0(a, rec, b)` resolves the contact, mode 2 clears the
/// flags of `b` (`0x58cf30`), the virtual `+0xc8(b, rec, dt)` of `a` runs and `a+0xc48` gets the game time.
pub fn contact_pair(m: &mut Mem, a: u32, rec: u32, flags: u32, scale: f32, o: &mut dyn ResolveOwner) {
    const S: u32 = 0x7ffe_f000 + 0x55000;
    let p = |off: u32| S + off;
    let b = world_object_by_id(m, m.u32(rec + 0x74));
    if b == 0 {
        contact_response(m, a, rec + 0x34, rec + 0x40, &mut Resp(o));
        return;
    }
    let mode = m.u32(b + 0x188);
    if mode != 2 && mode != 1 {
        contact_response(m, a, rec + 0x34, rec + 0x40, &mut Resp(o));
        return;
    }
    if flags & 0x800_0000 != 0 {
        for off in [0x10, 0x14, 0x18, 0x1c, 0x20, 0x24] {
            m.set_u32(p(off), 0);
        }
        // position (o1..o3) at +0x1c, angles (o4 at +0x18, o5 at +0x10, o6 at +0x14)
        matrix_pose_f32(m, rec + 4, [p(0x1c), p(0x20), p(0x24), p(0x18), p(0x10), p(0x14)]);
        let first = -m.f32(p(0x10));
        m.set_f32(p(0x10), first);
        vec_scale_in_place(m, p(0x10), p(0x28), scale);
        vec_scale_in_place(m, p(0x1c), p(0x28), scale);
        let pos = [m.f32(p(0x1c)), m.f32(p(0x20)), m.f32(p(0x24))];
        mat_translation(m, p(0x34), pos[0], pos[1], pos[2]);
        object_matrix_select(m, b, p(0xc4));
        let ang = [m.f32(p(0x10)), m.f32(p(0x14)), m.f32(p(0x18))];
        let roll = crate::math::vec_len(m, p(0x10)) as f32;
        let zero = [m.f32(0x702650), m.f32(0x702654), m.f32(0x702658)];
        mat_look(m, p(0x64), zero, ang, roll);
        mat_mul(m, p(0x94), p(0x64), p(0xc4));
        mat_mul(m, p(0xf4), p(0x94), p(0x34));
        for i in 0..12 {
            let w = m.u32(p(0xf4) + 4 * i);
            m.set_u32(b + 0xc64 + 4 * i, w);
        }
    }
    contact_resolve(m, a, rec, b, o);
    if m.u32(b + 0x188) == 2 {
        moving_item_flags_reset(m, b);
    }
    let dt = crate::globals::dt(m);
    o.virt(m, a, 0xc8, &[b, rec, dt.to_bits()]);
    let t = crate::globals::time(m);
    m.set_f32(a + 0xc48, t);
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::moving_item::ItemVirtuals;

    fn unhex(s: &str) -> Vec<u8> {
        (0..s.len() / 2).map(|i| u8::from_str_radix(&s[2 * i..2 * i + 2], 16).unwrap()).collect()
    }
    fn hx(m: &Mem, a: u32, n: usize) -> String {
        m.read(a, n).iter().map(|b| format!("{b:02x}")).collect()
    }

    const A: u32 = 0x2a010000;
    const B: u32 = 0x2a012000;
    const REC: u32 = 0x2a015000;

    struct Ow {
        ev: Vec<String>,
    }
    impl ItemVirtuals for Ow {
        fn virt(&mut self, m: &mut Mem, this: u32, slot: u32, args: &[u32]) {
            if slot == 0xc8 {
                self.ev.push(format!("vc8|{:x}|{:x}|{:x}", args[0], args[1], args[2]));
                return;
            }
            let nm = if slot == 0x90 { "v90" } else { "v94" };
            let who = if this == A { "a" } else { "b" };
            self.ev.push(format!("{nm}|{who}|{}|{:x}", hx(m, args[0], 12), args[1]));
        }
    }
    impl ResolveOwner for Ow {
        fn report(&mut self, m: &Mem, vec: u32, text: u32, limit: f32) {
            self.ev.push(format!("rep|{}|{:x}|{:x}", hx(m, vec, 12), text, limit.to_bits()));
        }
        fn log(&mut self) {
            self.ev.push("log".to_string());
        }
    }

    #[test]
    fn native_contact_pair() {
        let mut n = 0;
        for (c, line) in include_str!("../../../tools/emu/golden_contact_1990.tsv").lines().enumerate() {
            let v: Vec<&str> = line.split('\t').collect();
            let mut m = Mem::new();
            for it in v[0].split(',').filter(|s| !s.is_empty()) {
                let (o, x) = it.split_once(':').unwrap();
                m.write(u32::from_str_radix(o, 16).unwrap(), &unhex(x));
            }
            let (a0, b0, r0) = (m.read(A, 0x1000), m.read(B, 0x1000), m.read(REC, 0x100));
            let mut ow = Ow { ev: vec![] };
            let (flags, scale) = (m.u32(REC + 0xf0), m.f32(REC + 0xf4));
            contact_pair(&mut m, A, REC, flags, scale, &mut ow);
            let d = |a: &[u8], b: &[u8]| -> String {
                (0..a.len())
                    .step_by(4)
                    .filter(|&i| a[i..i + 4] != b[i..i + 4])
                    .map(|i| format!("{:x}:{}", i, b[i..i + 4].iter().map(|x| format!("{x:02x}")).collect::<String>()))
                    .collect::<Vec<_>>()
                    .join(",")
            };
            assert_eq!(d(&a0, &m.read(A, 0x1000)), v[1], "case {c}: body A");
            assert_eq!(d(&b0, &m.read(B, 0x1000)), v[2], "case {c}: body B");
            assert_eq!(d(&r0, &m.read(REC, 0x100)), v[3], "case {c}: record");
            assert_eq!(ow.ev.join(";"), v[4], "case {c}: events");
            n += 1;
        }
        assert_eq!(n, 800);
    }
}
