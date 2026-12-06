//! `0x588090` (`MovingItem` animated/knockable roadside object hit, `__thiscall`, 0 args, frame `0x4a4`).
//!
//! Mechanical transliteration of the original 1275 instructions: handles knockable signs/posts/lamps/radars/traffic lights
//! (cases 1, 4, 5, 6), static contact + trigger (case 2), and no-op (case 3 / default).

use crate::math::{mat_inverse, vec_len};
use crate::matrix::*;
use crate::mem::Mem;
use crate::moving_item::{contact_response, matrix_pose_f32, ContactSolveLog, ItemVirtuals};

struct Resp<'a>(&'a mut dyn AnimHitOwner);
impl ItemVirtuals for Resp<'_> {
    fn virt(&mut self, m: &mut Mem, this: u32, slot: u32, args: &[u32]) { self.0.virt(m, this, slot, args); }
}
impl ContactSolveLog for Resp<'_> {
    fn format(&mut self, m: &mut Mem, a2: u32, a24: u32, a28: u32) { self.0.format(m, a2, a24, a28); }
    fn log(&mut self, text: u32) { self.0.log(text); }
}

/// External scene/registry hooks of `0x588090`.
pub trait AnimHitOwner: ItemVirtuals + ContactSolveLog {
    fn lookup_4d8a20(&mut self, m: &mut Mem, key: u32) -> u32;
    fn find_node(&mut self, m: &mut Mem, root: u32, name: u32) -> u32;
    fn node_set_xform(&mut self, m: &mut Mem, node: u32, mode: u32, mat: u32);
    fn node_world_xform(&mut self, m: &mut Mem, node: u32, out: u32);
    fn node_get_xform(&mut self, m: &mut Mem, node: u32, out: u32);
    fn node_set_case(&mut self, m: &mut Mem, node: u32, val: u32);
    fn room(&mut self, m: &mut Mem, a: u32, b: u32, c: u32) -> u32;
    fn ray_cast(&mut self, m: &mut Mem, room: u32, p0: u32, p1: u32, out: u32) -> u32;
    fn notify_586b40(&mut self, m: &mut Mem, this: u32, name: u32, mat: u32);
    fn trigger_5c82f0(&mut self, m: &mut Mem, pos: u32, node: u32, extra: u32);
}

fn fcom(a: f64, b: f64) -> u32 {
    if a.is_nan() || b.is_nan() { 0x4500 } else if a > b { 0 } else if a < b { 0x0100 } else { 0x4000 }
}
#[inline(always)] fn st(fs: &[f64], i: usize) -> f64 { fs[fs.len() - 1 - i] }
#[inline(always)] fn set_st(fs: &mut [f64], i: usize, v: f64) { let n = fs.len() - 1 - i; fs[n] = v; }
fn c_strncmp(m: &Mem, a: u32, b: u32, n: u32) -> u32 {
    for i in 0..n {
        let ca = m.rd8(a.wrapping_add(i));
        let cb = m.rd8(b.wrapping_add(i));
        if ca != cb { return if ca < cb { 0xffff_ffff } else { 1 }; }
        if ca == 0 { return 0; }
    }
    0
}

const RO_CONSTS: &[(u32, &[u8])] = &[
    (0x64b678, &[0x00, 0x00, 0x00, 0x00, 0x00, 0x00, 0x00, 0x00]),
    (0x64c250, &[0x00, 0x00, 0x80, 0x3f]),
    (0x64c258, &[0x00, 0x00, 0x00, 0x3f]),
    (0x64c408, &[0x00, 0x00, 0x80, 0x40]),
    (0x64c450, &[0x00, 0x00, 0x20, 0x41]),
    (0x64c958, &[0xcd, 0xcc, 0xcc, 0xcc, 0xcc, 0xcc, 0xec, 0x3f]),
    (0x64f3e0, &[0x00, 0x40, 0x9c, 0x45]),
    (0x650628, &[0x5c, 0x8f, 0xc2, 0xf5, 0x28, 0x5c, 0xef, 0x3f]),
    (0x650630, &[0x65, 0x73, 0x2d, 0x38, 0x52, 0xc1, 0x00, 0x40]),
    (0x650638, &[0xf9, 0x4c, 0x26, 0x3f]),
    (0x65063c, &[0x6b, 0x0a, 0xc5, 0x3f]),
    (0x67d9e8, &[0x54, 0x4c, 0x5f, 0x6f, 0x70, 0x65, 0x72, 0x61, 0x74, 0x69, 0x76, 0x65, 0x00]),
    (0x67d9f8, &[0x41, 0x6e, 0x6d, 0x43, 0x6f, 0x6c, 0x23, 0x32, 0x00]),
    (0x67da04, &[0x41, 0x6e, 0x6d, 0x43, 0x6f, 0x6c, 0x23, 0x31, 0x00]),
    (0x67da10, &[0x46, 0x6f, 0x6e, 0x61, 0x72, 0x48, 0x65, 0x61, 0x64, 0x4f, 0x6e, 0x00]),
    (0x67da1c, &[0x52, 0x61, 0x64, 0x61, 0x72, 0x48, 0x65, 0x61, 0x64, 0x4f, 0x6e, 0x00]),
    (0x67da28, &[0x65, 0x5f, 0x00]),
    (0x67da2c, &[0x53, 0x70, 0x61, 0x63, 0x65, 0x5b, 0x25, 0x73, 0x5d, 0x20, 0x68, 0x61, 0x73, 0x20, 0x6e, 0x6f, 0x20, 0x70, 0x61, 0x72, 0x65, 0x6e, 0x74, 0x2e, 0x20, 0x28, 0x4e, 0x6f, 0x64, 0x65, 0x5b, 0x25, 0x73, 0x5d, 0x29, 0x00]),
];

/// `0x588090` (`__thiscall`, `this` = MovingItem).
#[allow(unused_assignments, unused_variables, unused_mut, unused_parens, clippy::all)]
pub fn moving_item_anim_hit(m: &mut Mem, this: u32, o: &mut dyn AnimHitOwner) -> u32 {
    for &(a, b) in RO_CONSTS {
        m.write(a, b);
    }
    const S: u32 = 0x7ffe_f000 + 0x58000;
    for i in 0..(0x800 / 4) {
        m.set_u32(S - 0x600 + 4 * i, 0);
    }
    let (mut eax, mut ebx, mut ecx, mut edx, mut esi, mut edi) = (0u32, 0u32, this, 0u32, 0u32, 0u32);
    let (mut esp, mut ebp) = (S, 0u32);
    let (mut cf, mut zf, mut sf, mut of) = (false, false, false, false);
    let mut fs: Vec<f64> = Vec::with_capacity(8);
    let mut sw: u32 = 0;
    let mut pc: u32 = 0x588090;
    loop {
        match pc {
            0x588090 => {
                let (a, b) = (esp, 0x4a4u32); esp = a.wrapping_sub(b); cf = a < b; zf = a == b; sf = (a.wrapping_sub(b) as i32) < 0; of = ((a ^ b) & (a ^ a.wrapping_sub(b)) & 0x8000_0000) != 0;
                let v = ebx; esp = esp.wrapping_sub(4); m.set_u32(esp, v);
                let v = ebp; esp = esp.wrapping_sub(4); m.set_u32(esp, v);
                ebp = ecx;
                let v = esi; esp = esp.wrapping_sub(4); m.set_u32(esp, v);
                let v = edi; esp = esp.wrapping_sub(4); m.set_u32(esp, v);
                eax = m.u32(ebp.wrapping_add(0x4b8u32));
                let a = eax; let r = a.wrapping_sub(1); eax = r; zf = r == 0; sf = (r as i32) < 0; of = a == 0x8000_0000;
                let (a, b) = (eax, 0x5u32); let r = a.wrapping_sub(b); cf = a < b; zf = a == b; sf = (r as i32) < 0; of = ((a ^ b) & (a ^ r) & 0x8000_0000) != 0;
                if !cf && !zf { pc = 0x58937c; continue; }
                pc = match eax { 0 => 0x5880b3, 1 => 0x58930b, 2 => 0x58937c, 3 => 0x5880b3, 4 => 0x5880b3, 5 => 0x5880b3, _ => 0x58937c }; continue;
            }
            0x5880b3 => {
                eax = m.u32(ebp.wrapping_add(0x4bcu32));
                ebx = m.u32(ebp.wrapping_add(0x4c0u32));
                ecx = ebp.wrapping_add(0x4c4u32);
                m.set_u32(esp.wrapping_add(0x68u32), eax);
                let r = ebx & ebx; cf = false; of = false; zf = r == 0; sf = (r as i32) < 0;
                edx = m.u32(ecx);
                m.set_u32(esp.wrapping_add(0x9cu32), ebx);
                m.set_u32(esp.wrapping_add(0x28u32), edx);
                edx = m.u32(ebp.wrapping_add(0x4d0u32));
                eax = m.u32(ecx.wrapping_add(4u32));
                m.set_u32(esp.wrapping_add(0x34u32), edx);
                m.set_u32(esp.wrapping_add(0x2cu32), eax);
                ecx = m.u32(ecx.wrapping_add(8u32));
                m.set_u32(esp.wrapping_add(0x30u32), ecx);
                if zf { pc = 0x58937c; continue; }
                let v = (m.f32(esp.wrapping_add(0x30u32)) as f64); fs.push(v);
                let a = st(&fs, 0) * (m.f32(ebp.wrapping_add(0xcacu32)) as f64); set_st(&mut fs, 0, a);
                let v = (m.f32(esp.wrapping_add(0x2cu32)) as f64); fs.push(v);
                let a = st(&fs, 0) * (m.f32(ebp.wrapping_add(0xca0u32)) as f64); set_st(&mut fs, 0, a);
                eax = ebp.wrapping_add(0x194u32);
                ecx = esp.wrapping_add(0x148u32);
                let v = eax; esp = esp.wrapping_sub(4); m.set_u32(esp, v);
                edx = esp.wrapping_add(0x2acu32);
                let a = fs.pop().unwrap(); let b = st(&fs, 0); set_st(&mut fs, 0, b + a);
                let v = (m.f32(esp.wrapping_add(0x2cu32)) as f64); fs.push(v);
                let a = st(&fs, 0) * (m.f32(ebp.wrapping_add(0xc94u32)) as f64); set_st(&mut fs, 0, a);
                let v = ecx; esp = esp.wrapping_sub(4); m.set_u32(esp, v);
                let v = edx; esp = esp.wrapping_sub(4); m.set_u32(esp, v);
                let a = fs.pop().unwrap(); let b = st(&fs, 0); set_st(&mut fs, 0, b + a);
                let a = st(&fs, 0) + (m.f32(ebp.wrapping_add(0xcb8u32)) as f64); set_st(&mut fs, 0, a);
                let v = fs.pop().unwrap(); m.set_f32(esp.wrapping_add(0x44u32), v as f32);
                let v = (m.f32(esp.wrapping_add(0x34u32)) as f64); fs.push(v);
                let a = st(&fs, 0) * (m.f32(ebp.wrapping_add(0xc98u32)) as f64); set_st(&mut fs, 0, a);
                let v = (m.f32(esp.wrapping_add(0x3cu32)) as f64); fs.push(v);
                let a = st(&fs, 0) * (m.f32(ebp.wrapping_add(0xcb0u32)) as f64); set_st(&mut fs, 0, a);
                let a = fs.pop().unwrap(); let b = st(&fs, 0); set_st(&mut fs, 0, b + a);
                let v = (m.f32(esp.wrapping_add(0x38u32)) as f64); fs.push(v);
                let a = st(&fs, 0) * (m.f32(ebp.wrapping_add(0xca4u32)) as f64); set_st(&mut fs, 0, a);
                let a = fs.pop().unwrap(); let b = st(&fs, 0); set_st(&mut fs, 0, b + a);
                let a = st(&fs, 0) + (m.f32(ebp.wrapping_add(0xcbcu32)) as f64); set_st(&mut fs, 0, a);
                let v = fs.pop().unwrap(); m.set_f32(esp.wrapping_add(0x48u32), v as f32);
                let v = (m.f32(esp.wrapping_add(0x34u32)) as f64); fs.push(v);
                let a = st(&fs, 0) * (m.f32(ebp.wrapping_add(0xc9cu32)) as f64); set_st(&mut fs, 0, a);
                let v = (m.f32(esp.wrapping_add(0x3cu32)) as f64); fs.push(v);
                let a = st(&fs, 0) * (m.f32(ebp.wrapping_add(0xcb4u32)) as f64); set_st(&mut fs, 0, a);
                let a = fs.pop().unwrap(); let b = st(&fs, 0); set_st(&mut fs, 0, b + a);
                let v = (m.f32(esp.wrapping_add(0x38u32)) as f64); fs.push(v);
                let a = st(&fs, 0) * (m.f32(ebp.wrapping_add(0xca8u32)) as f64); set_st(&mut fs, 0, a);
                let a = fs.pop().unwrap(); let b = st(&fs, 0); set_st(&mut fs, 0, b + a);
                let a = st(&fs, 0) + (m.f32(ebp.wrapping_add(0xcc0u32)) as f64); set_st(&mut fs, 0, a);
                let v = fs.pop().unwrap(); m.set_f32(esp.wrapping_add(0x4cu32), v as f32);
                let v = (m.f32(ebp.wrapping_add(0xca0u32)) as f64); fs.push(v);
                let a = st(&fs, 0) * (m.f32(ebp.wrapping_add(0x1bcu32)) as f64); set_st(&mut fs, 0, a);
                let v = (m.f32(ebp.wrapping_add(0xcacu32)) as f64); fs.push(v);
                let a = st(&fs, 0) * (m.f32(ebp.wrapping_add(0x1c0u32)) as f64); set_st(&mut fs, 0, a);
                let a = fs.pop().unwrap(); let b = st(&fs, 0); set_st(&mut fs, 0, b + a);
                let v = (m.f32(ebp.wrapping_add(0x1b8u32)) as f64); fs.push(v);
                let a = st(&fs, 0) * (m.f32(ebp.wrapping_add(0xc94u32)) as f64); set_st(&mut fs, 0, a);
                let a = fs.pop().unwrap(); let b = st(&fs, 0); set_st(&mut fs, 0, b + a);
                let v = fs.pop().unwrap(); m.set_f32(esp.wrapping_add(0x154u32), v as f32);
                let v = (m.f32(ebp.wrapping_add(0xca4u32)) as f64); fs.push(v);
                let a = st(&fs, 0) * (m.f32(ebp.wrapping_add(0x1bcu32)) as f64); set_st(&mut fs, 0, a);
                let v = (m.f32(ebp.wrapping_add(0xc98u32)) as f64); fs.push(v);
                let a = st(&fs, 0) * (m.f32(ebp.wrapping_add(0x1b8u32)) as f64); set_st(&mut fs, 0, a);
                let a = fs.pop().unwrap(); let b = st(&fs, 0); set_st(&mut fs, 0, b + a);
                let v = (m.f32(ebp.wrapping_add(0xcb0u32)) as f64); fs.push(v);
                let a = st(&fs, 0) * (m.f32(ebp.wrapping_add(0x1c0u32)) as f64); set_st(&mut fs, 0, a);
                let a = fs.pop().unwrap(); let b = st(&fs, 0); set_st(&mut fs, 0, b + a);
                let v = fs.pop().unwrap(); m.set_f32(esp.wrapping_add(0x158u32), v as f32);
                let v = (m.f32(ebp.wrapping_add(0xca8u32)) as f64); fs.push(v);
                let a = st(&fs, 0) * (m.f32(ebp.wrapping_add(0x1bcu32)) as f64); set_st(&mut fs, 0, a);
                let v = (m.f32(ebp.wrapping_add(0xc9cu32)) as f64); fs.push(v);
                let a = st(&fs, 0) * (m.f32(ebp.wrapping_add(0x1b8u32)) as f64); set_st(&mut fs, 0, a);
                let a = fs.pop().unwrap(); let b = st(&fs, 0); set_st(&mut fs, 0, b + a);
                let v = (m.f32(ebp.wrapping_add(0xcb4u32)) as f64); fs.push(v);
                let a = st(&fs, 0) * (m.f32(ebp.wrapping_add(0x1c0u32)) as f64); set_st(&mut fs, 0, a);
                let a = fs.pop().unwrap(); let b = st(&fs, 0); set_st(&mut fs, 0, b + a);
                let v = fs.pop().unwrap(); m.set_f32(esp.wrapping_add(0x15cu32), v as f32);
                let d = m.u32(esp); let a = m.u32(esp + 4); let b = m.u32(esp + 8); crate::carv::fn_004e3132(m, d, a, b); eax = d;
                let v = (m.f32(esp.wrapping_add(0x4cu32)) as f64); fs.push(v);
                let a = st(&fs, 0) * (m.f32(eax.wrapping_add(4u32)) as f64); set_st(&mut fs, 0, a);
                let v = (m.f32(esp.wrapping_add(0x48u32)) as f64); fs.push(v);
                let a = st(&fs, 0) * (m.f32(eax.wrapping_add(8u32)) as f64); set_st(&mut fs, 0, a);
                let a = fs.pop().unwrap(); let b = st(&fs, 0); set_st(&mut fs, 0, b - a);
                let v = (m.f32(esp.wrapping_add(0x44u32)) as f64); fs.push(v);
                let a = st(&fs, 0) * (m.f32(eax.wrapping_add(8u32)) as f64); set_st(&mut fs, 0, a);
                let v = (m.f32(esp.wrapping_add(0x4cu32)) as f64); fs.push(v);
                let a = st(&fs, 0) * (m.f32(eax) as f64); set_st(&mut fs, 0, a);
                let a = fs.pop().unwrap(); let b = st(&fs, 0); set_st(&mut fs, 0, b - a);
                let v = (m.f32(esp.wrapping_add(0x48u32)) as f64); fs.push(v);
                let a = st(&fs, 0) * (m.f32(eax) as f64); set_st(&mut fs, 0, a);
                let v = (m.f32(esp.wrapping_add(0x44u32)) as f64); fs.push(v);
                let a = st(&fs, 0) * (m.f32(eax.wrapping_add(4u32)) as f64); set_st(&mut fs, 0, a);
                let a = fs.pop().unwrap(); let b = st(&fs, 0); set_st(&mut fs, 0, b - a);
                let v = st(&fs, 0); fs.push(v);
                let a = st(&fs, 0) * (m.f32(ebp.wrapping_add(0x20cu32)) as f64); set_st(&mut fs, 0, a);
                let v = st(&fs, 2); fs.push(v);
                let a = st(&fs, 0) * (m.f32(ebp.wrapping_add(0x200u32)) as f64); set_st(&mut fs, 0, a);
                let a = fs.pop().unwrap(); let b = st(&fs, 0); set_st(&mut fs, 0, b + a);
                let v = st(&fs, 3); fs.push(v);
                let a = st(&fs, 0) * (m.f32(ebp.wrapping_add(0x1f4u32)) as f64); set_st(&mut fs, 0, a);
                let a = fs.pop().unwrap(); let b = st(&fs, 0); set_st(&mut fs, 0, b + a);
                let v = fs.pop().unwrap(); m.set_f32(esp.wrapping_add(0x1cu32), v as f32);
                let v = st(&fs, 0); fs.push(v);
                let a = st(&fs, 0) * (m.f32(ebp.wrapping_add(0x210u32)) as f64); set_st(&mut fs, 0, a);
                let v = st(&fs, 2); fs.push(v);
                let a = st(&fs, 0) * (m.f32(ebp.wrapping_add(0x204u32)) as f64); set_st(&mut fs, 0, a);
                let a = fs.pop().unwrap(); let b = st(&fs, 0); set_st(&mut fs, 0, b + a);
                let v = st(&fs, 3); fs.push(v);
                let a = st(&fs, 0) * (m.f32(ebp.wrapping_add(0x1f8u32)) as f64); set_st(&mut fs, 0, a);
                let a = fs.pop().unwrap(); let b = st(&fs, 0); set_st(&mut fs, 0, b + a);
                let v = fs.pop().unwrap(); m.set_f32(esp.wrapping_add(0x20u32), v as f32);
                let a = st(&fs, 0) * (m.f32(ebp.wrapping_add(0x214u32)) as f64); set_st(&mut fs, 0, a);
                let a = st(&fs, 0); let b = st(&fs, 1); set_st(&mut fs, 0, b); set_st(&mut fs, 1, a);
                let a = st(&fs, 0) * (m.f32(ebp.wrapping_add(0x208u32)) as f64); set_st(&mut fs, 0, a);
                let a = fs.pop().unwrap(); let b = st(&fs, 0); set_st(&mut fs, 0, b + a);
                let a = st(&fs, 0); let b = st(&fs, 1); set_st(&mut fs, 0, b); set_st(&mut fs, 1, a);
                let a = st(&fs, 0) * (m.f32(ebp.wrapping_add(0x1fcu32)) as f64); set_st(&mut fs, 0, a);
                let a = fs.pop().unwrap(); let b = st(&fs, 0); set_st(&mut fs, 0, b + a);
                let v = (m.f32(esp.wrapping_add(0x1cu32)) as f64); fs.push(v);
                let a = st(&fs, 0) + (m.f32(ebp.wrapping_add(0x1a0u32)) as f64); set_st(&mut fs, 0, a);
                let v = fs.pop().unwrap(); m.set_f32(esp.wrapping_add(0x34u32), v as f32);
                let v = (m.f32(esp.wrapping_add(0x20u32)) as f64); fs.push(v);
                let a = st(&fs, 0) + (m.f32(ebp.wrapping_add(0x1a4u32)) as f64); set_st(&mut fs, 0, a);
                let v = fs.pop().unwrap(); m.set_f32(esp.wrapping_add(0x38u32), v as f32);
                let a = st(&fs, 0) + (m.f32(ebp.wrapping_add(0x1a8u32)) as f64); set_st(&mut fs, 0, a);
                let v = (m.f32(ebp.wrapping_add(0x18cu32)) as f64); fs.push(v);
                let v = (m.f32(esp.wrapping_add(0x34u32)) as f64); fs.push(v);
                let a = st(&fs, 0) * st(&fs, 1); set_st(&mut fs, 0, a);
                let v = fs.pop().unwrap(); m.set_f32(esp.wrapping_add(0x1cu32), v as f32);
                let v = (m.f32(esp.wrapping_add(0x38u32)) as f64); fs.push(v);
                let a = st(&fs, 0) * st(&fs, 1); set_st(&mut fs, 0, a);
                eax = m.u32(esp.wrapping_add(0x1cu32));
                m.set_u32(esp.wrapping_add(0x9cu32), eax);
                eax = esp.wrapping_add(0x9cu32);
                let v = fs.pop().unwrap(); m.set_f32(esp.wrapping_add(0x20u32), v as f32);
                let a = st(&fs, 0); let b = st(&fs, 1); set_st(&mut fs, 0, b); set_st(&mut fs, 1, a);
                let a = st(&fs, 0) * st(&fs, 1); set_st(&mut fs, 0, a);
                ecx = m.u32(esp.wrapping_add(0x20u32));
                let v = eax; esp = esp.wrapping_sub(4); m.set_u32(esp, v);
                m.set_u32(esp.wrapping_add(0xa4u32), ecx);
                let v = fs.pop().unwrap(); m.set_f32(esp.wrapping_add(0x28u32), v as f32);
                edx = m.u32(esp.wrapping_add(0x28u32));
                fs.pop().unwrap();
                m.set_u32(esp.wrapping_add(0xa8u32), edx);
                let a = m.u32(esp); fs.push(vec_len(m, a));
                ecx = m.u32(ebp.wrapping_add(0x4b8u32));
                let (a, b) = (esp, 0x10u32); esp = a.wrapping_add(b); zf = a.wrapping_add(b) == 0;
                m.set_f32(esp.wrapping_add(0x58u32), st(&fs, 0) as f32);
                let (a, b) = (ecx, 0x5u32); let r = a.wrapping_sub(b); cf = a < b; zf = a == b; sf = (r as i32) < 0; of = ((a ^ b) & (a ^ r) & 0x8000_0000) != 0;
                m.set_u32(esp.wrapping_add(0x54u32), 0x469c4000u32);
                if zf { pc = 0x58833e; continue; }
                let (a, b) = (ecx, 0x6u32); let r = a.wrapping_sub(b); cf = a < b; zf = a == b; sf = (r as i32) < 0; of = ((a ^ b) & (a ^ r) & 0x8000_0000) != 0;
                if !zf { pc = 0x588346; continue; }
                pc = 0x58833e;
            }
            0x58833e => {
                m.set_u32(esp.wrapping_add(0x54u32), 0x471c4000u32);
                pc = 0x588346;
            }
            0x588346 => {
                sw = fcom(st(&fs, 0), (m.f32(esp.wrapping_add(0x54u32)) as f64));
                eax = (eax & !0xffff) | (sw & 0xffff);
                let r = ((eax >> 8) & 0xff) & 0x41u32; cf = false; of = false; zf = r == 0; sf = (r as i32) < 0;
                if !zf { pc = 0x588357; continue; }
                let v = (m.f32(esp.wrapping_add(0x54u32)) as f64); fs.push(v);
                pc = 0x588359; continue;
            }
            0x588357 => {
                let v = st(&fs, 0); fs.push(v);
                pc = 0x588359;
            }
            0x588359 => {
                eax = m.u32(ebp.wrapping_add(0x584u32));
                let r = eax & eax; cf = false; of = false; zf = r == 0; sf = (r as i32) < 0;
                if !zf { pc = 0x588369; continue; }
                m.set_u32(ebp.wrapping_add(0x584u32), ecx);
                pc = 0x588369;
            }
            0x588369 => {
                let v = (m.f32(esp.wrapping_add(0x54u32)) as f64); fs.push(v);
                let a = st(&fs, 0) * (m.f32(ebp.wrapping_add(0x588u32)) as f64); set_st(&mut fs, 0, a);
                let b = st(&fs, 1); let a = fs.pop().unwrap(); sw = fcom(a, b);
                eax = (eax & !0xffff) | (sw & 0xffff);
                let r = ((eax >> 8) & 0xff) & 0x1u32; cf = false; of = false; zf = r == 0; sf = (r as i32) < 0;
                if zf { pc = 0x588388; continue; }
                let a = st(&fs, 0) / (m.f32(esp.wrapping_add(0x54u32)) as f64); set_st(&mut fs, 0, a);
                let v = fs.pop().unwrap(); m.set_f32(ebp.wrapping_add(0x588u32), v as f32);
                pc = 0x58838a; continue;
            }
            0x588388 => {
                fs.pop().unwrap();
                pc = 0x58838a;
            }
            0x58838a => {
                let b = (m.f32(0x64f3e0u32) as f64); let a = fs.pop().unwrap(); sw = fcom(a, b);
                eax = (eax & !0xffff) | (sw & 0xffff);
                let r = ((eax >> 8) & 0xff) & 0x1u32; cf = false; of = false; zf = r == 0; sf = (r as i32) < 0;
                if !zf { pc = 0x58937c; continue; }
                esi = esp.wrapping_add(0x208u32);
                edi = 0x4u32;
                pc = 0x5883a7;
            }
            0x5883a7 => {
                ecx = esi;
                m.set_u32(ecx, 0); m.set_u32(ecx + 4, 0); m.set_u32(ecx + 8, 0); eax = ecx;
                let (a, b) = (esi, 0xcu32); esi = a.wrapping_add(b); zf = a.wrapping_add(b) == 0;
                let a = edi; let r = a.wrapping_sub(1); edi = r; zf = r == 0; sf = (r as i32) < 0; of = a == 0x8000_0000;
                if !zf { pc = 0x5883a7; continue; }
                ecx = 0xcu32;
                esi = 0x7025f0u32;
                edi = esp.wrapping_add(0x208u32);
                while ecx != 0 { let w = m.u32(esi); m.set_u32(edi, w); esi = esi.wrapping_add(4); edi = edi.wrapping_add(4); ecx = ecx.wrapping_sub(1); }
                esi = esp.wrapping_add(0xd0u32);
                edi = 0x4u32;
                pc = 0x5883d3;
            }
            0x5883d3 => {
                ecx = esi;
                m.set_u32(ecx, 0); m.set_u32(ecx + 4, 0); m.set_u32(ecx + 8, 0); eax = ecx;
                let (a, b) = (esi, 0xcu32); esi = a.wrapping_add(b); zf = a.wrapping_add(b) == 0;
                let a = edi; let r = a.wrapping_sub(1); edi = r; zf = r == 0; sf = (r as i32) < 0; of = a == 0x8000_0000;
                if !zf { pc = 0x5883d3; continue; }
                ecx = 0xcu32;
                esi = 0x7025f0u32;
                edi = esp.wrapping_add(0xd0u32);
                while ecx != 0 { let w = m.u32(esi); m.set_u32(edi, w); esi = esi.wrapping_add(4); edi = edi.wrapping_add(4); ecx = ecx.wrapping_sub(1); }
                esi = esp.wrapping_add(0xa0u32);
                edi = 0x4u32;
                pc = 0x5883ff;
            }
            0x5883ff => {
                ecx = esi;
                m.set_u32(ecx, 0); m.set_u32(ecx + 4, 0); m.set_u32(ecx + 8, 0); eax = ecx;
                let (a, b) = (esi, 0xcu32); esi = a.wrapping_add(b); zf = a.wrapping_add(b) == 0;
                let a = edi; let r = a.wrapping_sub(1); edi = r; zf = r == 0; sf = (r as i32) < 0; of = a == 0x8000_0000;
                if !zf { pc = 0x5883ff; continue; }
                ecx = 0xcu32;
                esi = 0x7025f0u32;
                edi = esp.wrapping_add(0xa0u32);
                while ecx != 0 { let w = m.u32(esi); m.set_u32(edi, w); esi = esi.wrapping_add(4); edi = edi.wrapping_add(4); ecx = ecx.wrapping_sub(1); }
                ecx = esp.wrapping_add(0x208u32);
                let v = ecx; esp = esp.wrapping_sub(4); m.set_u32(esp, v);
                let v = ebx; esp = esp.wrapping_sub(4); m.set_u32(esp, v);
                o.node_get_xform(m, m.u32(esp), m.u32(esp + 4));
                eax = m.u32(ebx.wrapping_add(0x2cu32));
                let (a, b) = (esp, 0x8u32); esp = a.wrapping_add(b); zf = a.wrapping_add(b) == 0;
                let r = eax & eax; cf = false; of = false; zf = r == 0; sf = (r as i32) < 0;
                m.set_u32(esp.wrapping_add(0x44u32), eax);
                if !zf { pc = 0x588469; continue; }
                edx = m.u32(esp.wrapping_add(0x68u32));
                ecx = m.u32(ebx.wrapping_add(0xcu32));
                eax = m.u32(edx.wrapping_add(0xcu32));
                edx = esp.wrapping_add(0x3ecu32);
                let v = eax; esp = esp.wrapping_sub(4); m.set_u32(esp, v);
                let v = ecx; esp = esp.wrapping_sub(4); m.set_u32(esp, v);
                let v = 0x67da2cu32; esp = esp.wrapping_sub(4); m.set_u32(esp, v);
                let v = edx; esp = esp.wrapping_sub(4); m.set_u32(esp, v);
                eax = 0;
                eax = esp.wrapping_add(0x3fcu32);
                let v = eax; esp = esp.wrapping_sub(4); m.set_u32(esp, v);
                o.log(0); eax = 0;
                let (a, b) = (esp, 0x14u32); esp = a.wrapping_add(b); zf = a.wrapping_add(b) == 0;
                pc = 0x588469;
            }
            0x588469 => {
                let (a, b) = (m.u32(ebp.wrapping_add(0x4b8u32)), 0x5u32); let r = a.wrapping_sub(b); cf = a < b; zf = a == b; sf = (r as i32) < 0; of = ((a ^ b) & (a ^ r) & 0x8000_0000) != 0;
                if !zf { pc = 0x58848a; continue; }
                ecx = m.u32(esp.wrapping_add(0x34u32));
                let v = ecx; esp = esp.wrapping_sub(4); m.set_u32(esp, v);
                eax = o.lookup_4d8a20(m, m.u32(esp));
                let (a, b) = (esp, 0x4u32); esp = a.wrapping_add(b); zf = a.wrapping_add(b) == 0;
                let r = eax & eax; cf = false; of = false; zf = r == 0; sf = (r as i32) < 0;
                if zf { pc = 0x58848a; continue; }
                let r = (m.rd8(eax.wrapping_add(0x128u32)) as u32) | 0x1u32; m.wr8(eax.wrapping_add(0x128u32), (r) as u8); cf = false; of = false; zf = r == 0; sf = (r as i32) < 0;
                pc = 0x58848a;
            }
            0x58848a => {
                let (a, b) = (m.u32(ebp.wrapping_add(0x4b8u32)), 0x6u32); let r = a.wrapping_sub(b); cf = a < b; zf = a == b; sf = (r as i32) < 0; of = ((a ^ b) & (a ^ r) & 0x8000_0000) != 0;
                if !zf { pc = 0x58852f; continue; }
                edx = ebp.wrapping_add(0x4d0u32);
                let r = ecx | 0xffffffffu32; ecx = r; cf = false; of = false; zf = r == 0; sf = (r as i32) < 0;
                edi = edx;
                let r = eax ^ eax; eax = r; cf = false; of = false; zf = r == 0; sf = (r as i32) < 0;
                while ecx != 0 { let b = m.rd8(edi); edi = edi.wrapping_add(1); ecx = ecx.wrapping_sub(1); zf = b == (eax as u8); if zf { break; } }
                let r = !ecx; ecx = r;
                let (a, b) = (edi, ecx); edi = a.wrapping_sub(b); cf = a < b; zf = a == b; sf = (a.wrapping_sub(b) as i32) < 0; of = ((a ^ b) & (a ^ a.wrapping_sub(b)) & 0x8000_0000) != 0;
                ebx = esp.wrapping_add(0x268u32);
                eax = ecx;
                esi = edi;
                edi = ebx;
                let r = ecx >> (0x2u32 & 31); ecx = r; zf = r == 0;
                while ecx != 0 { let w = m.u32(esi); m.set_u32(edi, w); esi = esi.wrapping_add(4); edi = edi.wrapping_add(4); ecx = ecx.wrapping_sub(1); }
                ecx = eax;
                let r = eax ^ eax; eax = r; cf = false; of = false; zf = r == 0; sf = (r as i32) < 0;
                let r = ecx & 0x3u32; ecx = r; cf = false; of = false; zf = r == 0; sf = (r as i32) < 0;
                while ecx != 0 { let b = m.rd8(esi); m.wr8(edi, b); esi = esi.wrapping_add(1); edi = edi.wrapping_add(1); ecx = ecx.wrapping_sub(1); }
                edi = edx;
                let r = ecx | 0xffffffffu32; ecx = r; cf = false; of = false; zf = r == 0; sf = (r as i32) < 0;
                while ecx != 0 { let b = m.rd8(edi); edi = edi.wrapping_add(1); ecx = ecx.wrapping_sub(1); zf = b == (eax as u8); if zf { break; } }
                let r = !ecx; ecx = r;
                let a = ecx; let r = a.wrapping_sub(1); ecx = r; zf = r == 0; sf = (r as i32) < 0; of = a == 0x8000_0000;
                edi = ecx.wrapping_add(edx).wrapping_add(1u32);
                let r = ecx | 0xffffffffu32; ecx = r; cf = false; of = false; zf = r == 0; sf = (r as i32) < 0;
                while ecx != 0 { let b = m.rd8(edi); edi = edi.wrapping_add(1); ecx = ecx.wrapping_sub(1); zf = b == (eax as u8); if zf { break; } }
                let r = !ecx; ecx = r;
                let (a, b) = (edi, ecx); edi = a.wrapping_sub(b); cf = a < b; zf = a == b; sf = (a.wrapping_sub(b) as i32) < 0; of = ((a ^ b) & (a ^ a.wrapping_sub(b)) & 0x8000_0000) != 0;
                edx = esp.wrapping_add(0x1c0u32);
                eax = ecx;
                esi = edi;
                edi = edx;
                let r = ecx >> (0x2u32 & 31); ecx = r; zf = r == 0;
                while ecx != 0 { let w = m.u32(esi); m.set_u32(edi, w); esi = esi.wrapping_add(4); edi = edi.wrapping_add(4); ecx = ecx.wrapping_sub(1); }
                ecx = eax;
                let r = ecx & 0x3u32; ecx = r; cf = false; of = false; zf = r == 0; sf = (r as i32) < 0;
                while ecx != 0 { let b = m.rd8(esi); m.wr8(edi, b); esi = esi.wrapping_add(1); edi = edi.wrapping_add(1); ecx = ecx.wrapping_sub(1); }
                ecx = esp.wrapping_add(0x268u32);
                let v = ecx; esp = esp.wrapping_sub(4); m.set_u32(esp, v);
                let v = 0x0u32; esp = esp.wrapping_sub(4); m.set_u32(esp, v);
                eax = o.find_node(m, m.u32(esp), m.u32(esp + 4));
                let (a, b) = (esp, 0x8u32); esp = a.wrapping_add(b); zf = a.wrapping_add(b) == 0;
                let r = eax & eax; cf = false; of = false; zf = r == 0; sf = (r as i32) < 0;
                if zf { pc = 0x588515; continue; }
                m.set_u32(eax.wrapping_add(0x88u32), 0x0u32);
                pc = 0x588515;
            }
            0x588515 => {
                edx = esp.wrapping_add(0x1c0u32);
                let v = edx; esp = esp.wrapping_sub(4); m.set_u32(esp, v);
                let v = 0x0u32; esp = esp.wrapping_sub(4); m.set_u32(esp, v);
                eax = o.find_node(m, m.u32(esp), m.u32(esp + 4));
                let (a, b) = (esp, 0x8u32); esp = a.wrapping_add(b); zf = a.wrapping_add(b) == 0;
                let r = eax & eax; cf = false; of = false; zf = r == 0; sf = (r as i32) < 0;
                if zf { pc = 0x58852f; continue; }
                let r = (m.rd8(eax.wrapping_add(0x28u32)) as u32) | 0x1u32; m.wr8(eax.wrapping_add(0x28u32), (r) as u8); cf = false; of = false; zf = r == 0; sf = (r as i32) < 0;
                pc = 0x58852f;
            }
            0x58852f => {
                eax = m.u32(ebp.wrapping_add(0x4b8u32));
                let (a, b) = (eax, 0x5u32); let r = a.wrapping_sub(b); cf = a < b; zf = a == b; sf = (r as i32) < 0; of = ((a ^ b) & (a ^ r) & 0x8000_0000) != 0;
                if zf { pc = 0x588543; continue; }
                let (a, b) = (eax, 0x6u32); let r = a.wrapping_sub(b); cf = a < b; zf = a == b; sf = (r as i32) < 0; of = ((a ^ b) & (a ^ r) & 0x8000_0000) != 0;
                if !zf { pc = 0x58862f; continue; }
                pc = 0x588543;
            }
            0x588543 => {
                eax = m.u32(esp.wrapping_add(0x68u32));
                let r = ebx ^ ebx; ebx = r; cf = false; of = false; zf = r == 0; sf = (r as i32) < 0;
                esi = m.u32(eax.wrapping_add(0x2cu32));
                let r = esi & esi; cf = false; of = false; zf = r == 0; sf = (r as i32) < 0;
                if zf { pc = 0x58862f; continue; }
                eax = m.u32(esi.wrapping_add(0xcu32));
                let r = eax & eax; cf = false; of = false; zf = r == 0; sf = (r as i32) < 0;
                if zf { pc = 0x58862f; continue; }
                let v = 0x2u32; esp = esp.wrapping_sub(4); m.set_u32(esp, v);
                let v = 0x67da28u32; esp = esp.wrapping_sub(4); m.set_u32(esp, v);
                let v = eax; esp = esp.wrapping_sub(4); m.set_u32(esp, v);
                eax = c_strncmp(m, m.u32(esp), m.u32(esp + 4), m.u32(esp + 8));
                let (a, b) = (esp, 0xcu32); esp = a.wrapping_add(b); zf = a.wrapping_add(b) == 0;
                let r = eax & eax; cf = false; of = false; zf = r == 0; sf = (r as i32) < 0;
                if !zf { pc = 0x58862f; continue; }
                edi = m.u32(esi.wrapping_add(0xcu32));
                let r = ecx | 0xffffffffu32; ecx = r; cf = false; of = false; zf = r == 0; sf = (r as i32) < 0;
                while ecx != 0 { let b = m.rd8(edi); edi = edi.wrapping_add(1); ecx = ecx.wrapping_sub(1); zf = b == (eax as u8); if zf { break; } }
                let r = !ecx; ecx = r;
                let (a, b) = (edi, ecx); edi = a.wrapping_sub(b); cf = a < b; zf = a == b; sf = (a.wrapping_sub(b) as i32) < 0; of = ((a ^ b) & (a ^ a.wrapping_sub(b)) & 0x8000_0000) != 0;
                edx = esp.wrapping_add(0x1e8u32);
                eax = ecx;
                esi = edi;
                edi = edx;
                let r = ecx >> (0x2u32 & 31); ecx = r; zf = r == 0;
                while ecx != 0 { let w = m.u32(esi); m.set_u32(edi, w); esi = esi.wrapping_add(4); edi = edi.wrapping_add(4); ecx = ecx.wrapping_sub(1); }
                ecx = eax;
                let r = eax ^ eax; eax = r; cf = false; of = false; zf = r == 0; sf = (r as i32) < 0;
                let r = ecx & 0x3u32; ecx = r; cf = false; of = false; zf = r == 0; sf = (r as i32) < 0;
                while ecx != 0 { let b = m.rd8(esi); m.wr8(edi, b); esi = esi.wrapping_add(1); edi = edi.wrapping_add(1); ecx = ecx.wrapping_sub(1); }
                edi = esp.wrapping_add(0x1e8u32);
                let r = ecx | 0xffffffffu32; ecx = r; cf = false; of = false; zf = r == 0; sf = (r as i32) < 0;
                while ecx != 0 { let b = m.rd8(edi); edi = edi.wrapping_add(1); ecx = ecx.wrapping_sub(1); zf = b == (eax as u8); if zf { break; } }
                let r = !ecx; ecx = r;
                let a = ecx; let r = a.wrapping_sub(1); ecx = r; zf = r == 0; sf = (r as i32) < 0; of = a == 0x8000_0000;
                let (a, b) = (ecx, 0x2u32); let r = a.wrapping_sub(b); cf = a < b; zf = a == b; sf = (r as i32) < 0; of = ((a ^ b) & (a ^ r) & 0x8000_0000) != 0;
                if zf || (sf != of) { pc = 0x58862f; continue; }
                edi = esp.wrapping_add(0x1eau32);
                let r = ecx | 0xffffffffu32; ecx = r; cf = false; of = false; zf = r == 0; sf = (r as i32) < 0;
                while ecx != 0 { let b = m.rd8(edi); edi = edi.wrapping_add(1); ecx = ecx.wrapping_sub(1); zf = b == (eax as u8); if zf { break; } }
                let r = !ecx; ecx = r;
                let (a, b) = (edi, ecx); edi = a.wrapping_sub(b); cf = a < b; zf = a == b; sf = (a.wrapping_sub(b) as i32) < 0; of = ((a ^ b) & (a ^ a.wrapping_sub(b)) & 0x8000_0000) != 0;
                edx = esp.wrapping_add(0x1c0u32);
                eax = ecx;
                esi = edi;
                edi = edx;
                let r = ecx >> (0x2u32 & 31); ecx = r; zf = r == 0;
                while ecx != 0 { let w = m.u32(esi); m.set_u32(edi, w); esi = esi.wrapping_add(4); edi = edi.wrapping_add(4); ecx = ecx.wrapping_sub(1); }
                ecx = eax;
                let r = ecx & 0x3u32; ecx = r; cf = false; of = false; zf = r == 0; sf = (r as i32) < 0;
                while ecx != 0 { let b = m.rd8(esi); m.wr8(edi, b); esi = esi.wrapping_add(1); edi = edi.wrapping_add(1); ecx = ecx.wrapping_sub(1); }
                ecx = esp.wrapping_add(0x1c0u32);
                let v = ecx; esp = esp.wrapping_sub(4); m.set_u32(esp, v);
                let v = ebx; esp = esp.wrapping_sub(4); m.set_u32(esp, v);
                eax = o.find_node(m, m.u32(esp), m.u32(esp + 4));
                esi = eax;
                let (a, b) = (esp, 0x8u32); esp = a.wrapping_add(b); zf = a.wrapping_add(b) == 0;
                let r = esi & esi; cf = false; of = false; zf = r == 0; sf = (r as i32) < 0;
                if zf { pc = 0x58862f; continue; }
                let (a, b) = (m.u32(ebp.wrapping_add(0x4b8u32)), 0x5u32); let r = a.wrapping_sub(b); cf = a < b; zf = a == b; sf = (r as i32) < 0; of = ((a ^ b) & (a ^ r) & 0x8000_0000) != 0;
                if !zf { pc = 0x58860b; continue; }
                let v = 0x67da1cu32; esp = esp.wrapping_sub(4); m.set_u32(esp, v);
                let v = esi; esp = esp.wrapping_sub(4); m.set_u32(esp, v);
                eax = o.find_node(m, m.u32(esp), m.u32(esp + 4));
                let (a, b) = (esp, 0x8u32); esp = a.wrapping_add(b); zf = a.wrapping_add(b) == 0;
                ebx = eax;
                pc = 0x58860b;
            }
            0x58860b => {
                let (a, b) = (m.u32(ebp.wrapping_add(0x4b8u32)), 0x6u32); let r = a.wrapping_sub(b); cf = a < b; zf = a == b; sf = (r as i32) < 0; of = ((a ^ b) & (a ^ r) & 0x8000_0000) != 0;
                if !zf { pc = 0x588624; continue; }
                let v = 0x67da10u32; esp = esp.wrapping_sub(4); m.set_u32(esp, v);
                let v = esi; esp = esp.wrapping_sub(4); m.set_u32(esp, v);
                eax = o.find_node(m, m.u32(esp), m.u32(esp + 4));
                let (a, b) = (esp, 0x8u32); esp = a.wrapping_add(b); zf = a.wrapping_add(b) == 0;
                ebx = eax;
                pc = 0x588624;
            }
            0x588624 => {
                let v = 0x1u32; esp = esp.wrapping_sub(4); m.set_u32(esp, v);
                let v = ebx; esp = esp.wrapping_sub(4); m.set_u32(esp, v);
                o.node_set_case(m, m.u32(esp), m.u32(esp + 4));
                let (a, b) = (esp, 0x8u32); esp = a.wrapping_add(b); zf = a.wrapping_add(b) == 0;
                pc = 0x58862f;
            }
            0x58862f => {
                eax = m.u32(esp.wrapping_add(0x44u32));
                edx = esp.wrapping_add(0xd0u32);
                let v = edx; esp = esp.wrapping_sub(4); m.set_u32(esp, v);
                let v = eax; esp = esp.wrapping_sub(4); m.set_u32(esp, v);
                o.node_world_xform(m, m.u32(esp), m.u32(esp + 4));
                ecx = esp.wrapping_add(0xd8u32);
                edx = esp.wrapping_add(0x210u32);
                let v = ecx; esp = esp.wrapping_sub(4); m.set_u32(esp, v);
                eax = esp.wrapping_add(0x308u32);
                let v = edx; esp = esp.wrapping_sub(4); m.set_u32(esp, v);
                let v = eax; esp = esp.wrapping_sub(4); m.set_u32(esp, v);
                let d = m.u32(esp); let a = m.u32(esp + 4); let b = m.u32(esp + 8); mat_mul(m, d, a, b); eax = d;
                let v = (m.f32(esp.wrapping_add(0xa4u32)) as f64); fs.push(v);
                let a = st(&fs, 0) / (m.f32(esp.wrapping_add(0x6cu32)) as f64); set_st(&mut fs, 0, a);
                edx = m.u32(0x702654u32);
                ecx = 0xcu32;
                esi = eax;
                eax = m.u32(0x702658u32);
                edi = esp.wrapping_add(0xb4u32);
                while ecx != 0 { let w = m.u32(esi); m.set_u32(edi, w); esi = esi.wrapping_add(4); edi = edi.wrapping_add(4); ecx = ecx.wrapping_sub(1); }
                m.set_u32(esp.wrapping_add(0xdcu32), edx);
                edx = m.u32(0x702634u32);
                m.set_u32(esp.wrapping_add(0x34u32), edx);
                m.set_u32(esp.wrapping_add(0xe0u32), eax);
                eax = m.u32(0x702638u32);
                ecx = m.u32(0x702650u32);
                m.set_u32(esp.wrapping_add(0x38u32), eax);
                m.set_u32(esp.wrapping_add(0xd8u32), ecx);
                ecx = m.u32(0x702630u32);
                m.set_u32(esp.wrapping_add(0x8cu32), 0x0u32);
                m.set_u32(esp.wrapping_add(0x30u32), ecx);
                m.set_u32(esp.wrapping_add(0x90u32), 0x0u32);
                m.set_u32(esp.wrapping_add(0x94u32), 0x0u32);
                let v = fs.pop().unwrap(); m.set_f32(esp.wrapping_add(0x3cu32), v as f32);
                let v = (m.f32(esp.wrapping_add(0xa8u32)) as f64); fs.push(v);
                let a = st(&fs, 0) / (m.f32(esp.wrapping_add(0x6cu32)) as f64); set_st(&mut fs, 0, a);
                let v = fs.pop().unwrap(); m.set_f32(esp.wrapping_add(0x40u32), v as f32);
                let v = (m.f32(esp.wrapping_add(0xacu32)) as f64); fs.push(v);
                let a = st(&fs, 0) / (m.f32(esp.wrapping_add(0x6cu32)) as f64); set_st(&mut fs, 0, a);
                m.set_f32(esp.wrapping_add(0x44u32), st(&fs, 0) as f32);
                let a = st(&fs, 0) * (m.f32(esp.wrapping_add(0x34u32)) as f64); set_st(&mut fs, 0, a);
                let v = (m.f32(esp.wrapping_add(0x40u32)) as f64); fs.push(v);
                let a = st(&fs, 0) * (m.f32(esp.wrapping_add(0x38u32)) as f64); set_st(&mut fs, 0, a);
                let a = fs.pop().unwrap(); let b = st(&fs, 0); set_st(&mut fs, 0, b - a);
                let v = (m.f32(esp.wrapping_add(0x38u32)) as f64); fs.push(v);
                let a = st(&fs, 0) * (m.f32(esp.wrapping_add(0x3cu32)) as f64); set_st(&mut fs, 0, a);
                let v = (m.f32(esp.wrapping_add(0x44u32)) as f64); fs.push(v);
                let a = st(&fs, 0) * (m.f32(esp.wrapping_add(0x30u32)) as f64); set_st(&mut fs, 0, a);
                let a = fs.pop().unwrap(); let b = st(&fs, 0); set_st(&mut fs, 0, b - a);
                let v = (m.f32(esp.wrapping_add(0x40u32)) as f64); fs.push(v);
                let a = st(&fs, 0) * (m.f32(esp.wrapping_add(0x30u32)) as f64); set_st(&mut fs, 0, a);
                let v = (m.f32(esp.wrapping_add(0x34u32)) as f64); fs.push(v);
                let a = st(&fs, 0) * (m.f32(esp.wrapping_add(0x3cu32)) as f64); set_st(&mut fs, 0, a);
                let a = fs.pop().unwrap(); let b = st(&fs, 0); set_st(&mut fs, 0, b - a);
                let v = st(&fs, 1); fs.push(v);
                let a = st(&fs, 0) * (m.f32(esp.wrapping_add(0x38u32)) as f64); set_st(&mut fs, 0, a);
                let v = st(&fs, 1); fs.push(v);
                let a = st(&fs, 0) * (m.f32(esp.wrapping_add(0x34u32)) as f64); set_st(&mut fs, 0, a);
                let a = fs.pop().unwrap(); let b = st(&fs, 0); set_st(&mut fs, 0, b - a);
                let v = fs.pop().unwrap(); m.set_f32(esp.wrapping_add(0x24u32), v as f32);
                let a = st(&fs, 0) * (m.f32(esp.wrapping_add(0x30u32)) as f64); set_st(&mut fs, 0, a);
                let v = (m.f32(esp.wrapping_add(0x38u32)) as f64); fs.push(v);
                let a = st(&fs, 0) * st(&fs, 3); set_st(&mut fs, 0, a);
                let a = fs.pop().unwrap(); let b = st(&fs, 0); set_st(&mut fs, 0, b - a);
                let v = fs.pop().unwrap(); m.set_f32(esp.wrapping_add(0x28u32), v as f32);
                let v = (m.f32(esp.wrapping_add(0x34u32)) as f64); fs.push(v);
                let a = st(&fs, 0) * st(&fs, 2); set_st(&mut fs, 0, a);
                let a = st(&fs, 0); let b = st(&fs, 1); set_st(&mut fs, 0, b); set_st(&mut fs, 1, a);
                let a = st(&fs, 0) * (m.f32(esp.wrapping_add(0x30u32)) as f64); set_st(&mut fs, 0, a);
                let a = fs.pop().unwrap(); let b = st(&fs, 0); set_st(&mut fs, 0, b - a);
                let v = fs.pop().unwrap(); m.set_f32(esp.wrapping_add(0x2cu32), v as f32);
                fs.pop().unwrap();
                ecx = m.u32(esp.wrapping_add(0x24u32));
                edx = m.u32(esp.wrapping_add(0x28u32));
                eax = m.u32(esp.wrapping_add(0x2cu32));
                m.set_u32(esp.wrapping_add(0x120u32), ecx);
                m.set_u32(esp.wrapping_add(0x124u32), edx);
                ecx = esp.wrapping_add(0x120u32);
                edx = esp.wrapping_add(0x70u32);
                let v = ecx; esp = esp.wrapping_sub(4); m.set_u32(esp, v);
                let v = edx; esp = esp.wrapping_sub(4); m.set_u32(esp, v);
                m.set_u32(esp.wrapping_add(0x130u32), eax);
                let d = m.u32(esp); let a = m.u32(esp + 4); vec_unit(m, d, a); eax = d;
                edx = m.u32(ebp.wrapping_add(0x320u32));
                eax = ebp.wrapping_add(0x3c4u32);
                ecx = ebp.wrapping_add(0x218u32);
                let v = eax; esp = esp.wrapping_sub(4); m.set_u32(esp, v);
                let v = ecx; esp = esp.wrapping_sub(4); m.set_u32(esp, v);
                let v = edx; esp = esp.wrapping_sub(4); m.set_u32(esp, v);
                eax = o.room(m, m.u32(esp), m.u32(esp + 4), m.u32(esp + 8));
                let v = (m.f32(esp.wrapping_add(0x84u32)) as f64); fs.push(v);
                let a = st(&fs, 0) - (m.f32(0x702630u32) as f64); set_st(&mut fs, 0, a);
                let v = (m.f32(esp.wrapping_add(0x88u32)) as f64); fs.push(v);
                let a = st(&fs, 0) - (m.f32(0x702634u32) as f64); set_st(&mut fs, 0, a);
                let v = fs.pop().unwrap(); m.set_f32(esp.wrapping_add(0x64u32), v as f32);
                let v = (m.f32(esp.wrapping_add(0x8cu32)) as f64); fs.push(v);
                let a = st(&fs, 0) - (m.f32(0x702638u32) as f64); set_st(&mut fs, 0, a);
                let v = fs.pop().unwrap(); m.set_f32(esp.wrapping_add(0x68u32), v as f32);
                let v = (m.f32(0x702630u32) as f64); fs.push(v);
                let a = st(&fs, 0) * (m.f32(0x64c408u32) as f64); set_st(&mut fs, 0, a);
                let v = fs.pop().unwrap(); m.set_f32(esp.wrapping_add(0x38u32), v as f32);
                let v = (m.f32(0x702634u32) as f64); fs.push(v);
                let a = st(&fs, 0) * (m.f32(0x64c408u32) as f64); set_st(&mut fs, 0, a);
                let v = fs.pop().unwrap(); m.set_f32(esp.wrapping_add(0x3cu32), v as f32);
                let v = (m.f32(0x702638u32) as f64); fs.push(v);
                let a = st(&fs, 0) * (m.f32(0x64c408u32) as f64); set_st(&mut fs, 0, a);
                let v = fs.pop().unwrap(); m.set_f32(esp.wrapping_add(0x40u32), v as f32);
                let a = st(&fs, 0) * (m.f32(0x64c450u32) as f64); set_st(&mut fs, 0, a);
                let v = (m.f32(esp.wrapping_add(0x64u32)) as f64); fs.push(v);
                let a = st(&fs, 0) * (m.f32(0x64c450u32) as f64); set_st(&mut fs, 0, a);
                let v = fs.pop().unwrap(); m.set_f32(esp.wrapping_add(0x74u32), v as f32);
                let v = (m.f32(esp.wrapping_add(0x68u32)) as f64); fs.push(v);
                let a = st(&fs, 0) * (m.f32(0x64c450u32) as f64); set_st(&mut fs, 0, a);
                let v = fs.pop().unwrap(); m.set_f32(esp.wrapping_add(0x78u32), v as f32);
                let v = (m.f32(esp.wrapping_add(0x11cu32)) as f64); fs.push(v);
                let a = st(&fs, 0) + (m.f32(esp.wrapping_add(0x38u32)) as f64); set_st(&mut fs, 0, a);
                let v = st(&fs, 0); fs.push(v);
                let v = (m.f32(esp.wrapping_add(0x120u32)) as f64); fs.push(v);
                let a = st(&fs, 0) + (m.f32(esp.wrapping_add(0x3cu32)) as f64); set_st(&mut fs, 0, a);
                m.set_f32(esp.wrapping_add(0x5cu32), st(&fs, 0) as f32);
                let v = fs.pop().unwrap(); m.set_f32(esp.wrapping_add(0x64u32), v as f32);
                let v = (m.f32(esp.wrapping_add(0x40u32)) as f64); fs.push(v);
                let a = st(&fs, 0) + (m.f32(esp.wrapping_add(0x124u32)) as f64); set_st(&mut fs, 0, a);
                m.set_f32(esp.wrapping_add(0x6cu32), st(&fs, 0) as f32);
                let v = fs.pop().unwrap(); m.set_f32(esp.wrapping_add(0x68u32), v as f32);
                let a = st(&fs, 0) + st(&fs, 2); set_st(&mut fs, 0, a);
                let v = fs.pop().unwrap(); m.set_f32(esp.wrapping_add(0x38u32), v as f32);
                let v = (m.f32(esp.wrapping_add(0x74u32)) as f64); fs.push(v);
                let a = st(&fs, 0) + (m.f32(esp.wrapping_add(0x64u32)) as f64); set_st(&mut fs, 0, a);
                ecx = m.u32(esp.wrapping_add(0x38u32));
                m.set_u32(esp.wrapping_add(0x17cu32), ecx);
                let v = fs.pop().unwrap(); m.set_f32(esp.wrapping_add(0x3cu32), v as f32);
                let v = (m.f32(esp.wrapping_add(0x78u32)) as f64); fs.push(v);
                let a = st(&fs, 0) + (m.f32(esp.wrapping_add(0x68u32)) as f64); set_st(&mut fs, 0, a);
                edx = m.u32(esp.wrapping_add(0x3cu32));
                m.set_u32(esp.wrapping_add(0x180u32), edx);
                let v = fs.pop().unwrap(); m.set_f32(esp.wrapping_add(0x40u32), v as f32);
                ecx = m.u32(esp.wrapping_add(0x40u32));
                let v = fs.pop().unwrap(); m.set_f32(esp.wrapping_add(0x38u32), v as f32);
                m.set_u32(esp.wrapping_add(0x184u32), ecx);
                fs.pop().unwrap();
                edx = m.u32(esp.wrapping_add(0x5cu32));
                ecx = m.u32(esp.wrapping_add(0x6cu32));
                m.set_u32(esp.wrapping_add(0x3cu32), edx);
                edx = m.u32(esp.wrapping_add(0x38u32));
                m.set_u32(esp.wrapping_add(0x40u32), ecx);
                ecx = m.u32(esp.wrapping_add(0x3cu32));
                m.set_u32(esp.wrapping_add(0x140u32), edx);
                edx = m.u32(esp.wrapping_add(0x40u32));
                m.set_u32(esp.wrapping_add(0x144u32), ecx);
                m.set_u32(esp.wrapping_add(0x148u32), edx);
                ecx = esp.wrapping_add(0x44u32);
                edx = esp.wrapping_add(0xa0u32);
                let v = ecx; esp = esp.wrapping_sub(4); m.set_u32(esp, v);
                let v = edx; esp = esp.wrapping_sub(4); m.set_u32(esp, v);
                ecx = esp.wrapping_add(0x184u32);
                edx = esp.wrapping_add(0x148u32);
                let v = ecx; esp = esp.wrapping_sub(4); m.set_u32(esp, v);
                let v = edx; esp = esp.wrapping_sub(4); m.set_u32(esp, v);
                let v = eax; esp = esp.wrapping_sub(4); m.set_u32(esp, v);
                eax = o.ray_cast(m, m.u32(esp), m.u32(esp + 4), m.u32(esp + 8), m.u32(esp + 12));
                let (a, b) = (esp, 0x3cu32); esp = a.wrapping_add(b); zf = a.wrapping_add(b) == 0;
                let r = (eax & 0xff) & 0x1u32; cf = false; of = false; zf = r == 0; sf = (r as i32) < 0;
                if !zf { pc = 0x588955; continue; }
                let v = (m.f32(esp.wrapping_add(0xf4u32)) as f64); fs.push(v);
                let a = st(&fs, 0) + (m.f32(esp.wrapping_add(0x5cu32)) as f64); set_st(&mut fs, 0, a);
                let v = fs.pop().unwrap(); m.set_f32(esp.wrapping_add(0x10u32), v as f32);
                let v = (m.f32(esp.wrapping_add(0xf8u32)) as f64); fs.push(v);
                let a = st(&fs, 0) + (m.f32(esp.wrapping_add(0x60u32)) as f64); set_st(&mut fs, 0, a);
                eax = m.u32(esp.wrapping_add(0x10u32));
                m.set_u32(esp.wrapping_add(0x78u32), eax);
                let v = fs.pop().unwrap(); m.set_f32(esp.wrapping_add(0x14u32), v as f32);
                let v = (m.f32(esp.wrapping_add(0x64u32)) as f64); fs.push(v);
                let a = st(&fs, 0) + (m.f32(esp.wrapping_add(0xfcu32)) as f64); set_st(&mut fs, 0, a);
                ecx = m.u32(esp.wrapping_add(0x14u32));
                m.set_u32(esp.wrapping_add(0x7cu32), ecx);
                let v = fs.pop().unwrap(); m.set_f32(esp.wrapping_add(0x18u32), v as f32);
                edx = m.u32(esp.wrapping_add(0x18u32));
                m.set_u32(esp.wrapping_add(0x80u32), edx);
                pc = 0x588a77; continue;
            }
            0x588955 => {
                let v = (m.f32(esp.wrapping_add(0x78u32)) as f64); fs.push(v);
                let a = st(&fs, 0) - (m.f32(esp.wrapping_add(0xf4u32)) as f64); set_st(&mut fs, 0, a);
                let v = ecx; esp = esp.wrapping_sub(4); m.set_u32(esp, v);
                let v = fs.pop().unwrap(); m.set_f32(esp.wrapping_add(0x3cu32), v as f32);
                let v = (m.f32(esp.wrapping_add(0x80u32)) as f64); fs.push(v);
                let a = st(&fs, 0) - (m.f32(esp.wrapping_add(0xfcu32)) as f64); set_st(&mut fs, 0, a);
                let v = fs.pop().unwrap(); m.set_f32(esp.wrapping_add(0x40u32), v as f32);
                let v = (m.f32(esp.wrapping_add(0x84u32)) as f64); fs.push(v);
                let a = st(&fs, 0) - (m.f32(esp.wrapping_add(0x100u32)) as f64); set_st(&mut fs, 0, a);
                let v = fs.pop().unwrap(); m.set_f32(esp.wrapping_add(0x44u32), v as f32);
                let v = (m.f32(esp.wrapping_add(0x3cu32)) as f64); fs.push(v);
                let a = st(&fs, 0) * (m.f32(0x702634u32) as f64); set_st(&mut fs, 0, a);
                let v = (m.f32(esp.wrapping_add(0x40u32)) as f64); fs.push(v);
                let a = st(&fs, 0) * (m.f32(0x702630u32) as f64); set_st(&mut fs, 0, a);
                let a = fs.pop().unwrap(); let b = st(&fs, 0); set_st(&mut fs, 0, b - a);
                let v = fs.pop().unwrap(); m.set_f32(esp, v as f32);
                let v = (m.f32(esp.wrapping_add(0x44u32)) as f64); fs.push(v);
                let a = st(&fs, 0) * (m.f32(0x702630u32) as f64); set_st(&mut fs, 0, a);
                let v = (m.f32(esp.wrapping_add(0x3cu32)) as f64); fs.push(v);
                let a = st(&fs, 0) * (m.f32(0x702638u32) as f64); set_st(&mut fs, 0, a);
                let v = ecx; esp = esp.wrapping_sub(4); m.set_u32(esp, v);
                let a = fs.pop().unwrap(); let b = st(&fs, 0); set_st(&mut fs, 0, b - a);
                let v = fs.pop().unwrap(); m.set_f32(esp, v as f32);
                let v = (m.f32(esp.wrapping_add(0x44u32)) as f64); fs.push(v);
                let a = st(&fs, 0) * (m.f32(0x702638u32) as f64); set_st(&mut fs, 0, a);
                let v = (m.f32(esp.wrapping_add(0x48u32)) as f64); fs.push(v);
                let a = st(&fs, 0) * (m.f32(0x702634u32) as f64); set_st(&mut fs, 0, a);
                let v = ecx; esp = esp.wrapping_sub(4); m.set_u32(esp, v);
                ecx = esp.wrapping_add(0x1cu32);
                let a = fs.pop().unwrap(); let b = st(&fs, 0); set_st(&mut fs, 0, b - a);
                let v = fs.pop().unwrap(); m.set_f32(esp, v as f32);
                for i in 0..3u32 { let w = m.u32(esp.wrapping_add(4 * i)); m.set_u32(ecx.wrapping_add(4 * i), w); } esp = esp.wrapping_add(12); eax = ecx;
                let v = (m.f32(esp.wrapping_add(0x3cu32)) as f64); fs.push(v);
                let a = st(&fs, 0) * (m.f32(esp.wrapping_add(0x10u32)) as f64); set_st(&mut fs, 0, a);
                let v = (m.f32(esp.wrapping_add(0x38u32)) as f64); fs.push(v);
                let a = st(&fs, 0) * (m.f32(esp.wrapping_add(0x14u32)) as f64); set_st(&mut fs, 0, a);
                let v = ecx; esp = esp.wrapping_sub(4); m.set_u32(esp, v);
                let a = fs.pop().unwrap(); let b = st(&fs, 0); set_st(&mut fs, 0, b - a);
                let v = fs.pop().unwrap(); m.set_f32(esp, v as f32);
                let v = (m.f32(esp.wrapping_add(0x3cu32)) as f64); fs.push(v);
                let a = st(&fs, 0) * (m.f32(esp.wrapping_add(0x1cu32)) as f64); set_st(&mut fs, 0, a);
                let v = (m.f32(esp.wrapping_add(0x44u32)) as f64); fs.push(v);
                let a = st(&fs, 0) * (m.f32(esp.wrapping_add(0x14u32)) as f64); set_st(&mut fs, 0, a);
                let v = ecx; esp = esp.wrapping_sub(4); m.set_u32(esp, v);
                let a = fs.pop().unwrap(); let b = st(&fs, 0); set_st(&mut fs, 0, b - a);
                let v = fs.pop().unwrap(); m.set_f32(esp, v as f32);
                let v = (m.f32(esp.wrapping_add(0x48u32)) as f64); fs.push(v);
                let a = st(&fs, 0) * (m.f32(esp.wrapping_add(0x1cu32)) as f64); set_st(&mut fs, 0, a);
                let v = (m.f32(esp.wrapping_add(0x44u32)) as f64); fs.push(v);
                let a = st(&fs, 0) * (m.f32(esp.wrapping_add(0x20u32)) as f64); set_st(&mut fs, 0, a);
                let v = ecx; esp = esp.wrapping_sub(4); m.set_u32(esp, v);
                ecx = esp.wrapping_add(0x54u32);
                let a = fs.pop().unwrap(); let b = st(&fs, 0); set_st(&mut fs, 0, b - a);
                let v = fs.pop().unwrap(); m.set_f32(esp, v as f32);
                for i in 0..3u32 { let w = m.u32(esp.wrapping_add(4 * i)); m.set_u32(ecx.wrapping_add(4 * i), w); } esp = esp.wrapping_add(12); eax = ecx;
                eax = m.u32(esp.wrapping_add(0x48u32));
                ecx = m.u32(esp.wrapping_add(0x4cu32));
                edx = m.u32(esp.wrapping_add(0x50u32));
                m.set_u32(esp.wrapping_add(0x124u32), eax);
                m.set_u32(esp.wrapping_add(0x128u32), ecx);
                eax = esp.wrapping_add(0x124u32);
                ecx = esp.wrapping_add(0x2d8u32);
                let v = eax; esp = esp.wrapping_sub(4); m.set_u32(esp, v);
                let v = ecx; esp = esp.wrapping_sub(4); m.set_u32(esp, v);
                m.set_u32(esp.wrapping_add(0x134u32), edx);
                let d = m.u32(esp); let a = m.u32(esp + 4); vec_unit(m, d, a); eax = d;
                edx = m.u32(eax);
                let (a, b) = (esp, 0x8u32); esp = a.wrapping_add(b); zf = a.wrapping_add(b) == 0;
                m.set_u32(esp.wrapping_add(0x1cu32), edx);
                ecx = m.u32(eax.wrapping_add(4u32));
                m.set_u32(esp.wrapping_add(0x20u32), ecx);
                edx = m.u32(eax.wrapping_add(8u32));
                m.set_u32(esp.wrapping_add(0x24u32), edx);
                pc = 0x588a77;
            }
            0x588a77 => {
                let v = (m.f32(esp.wrapping_add(0x2cu32)) as f64); fs.push(v);
                let a = st(&fs, 0) * (m.f32(esp.wrapping_add(0x1cu32)) as f64); set_st(&mut fs, 0, a);
                let v = (m.f32(esp.wrapping_add(0x20u32)) as f64); fs.push(v);
                let a = st(&fs, 0) * (m.f32(esp.wrapping_add(0x28u32)) as f64); set_st(&mut fs, 0, a);
                let v = ecx; esp = esp.wrapping_sub(4); m.set_u32(esp, v);
                let a = fs.pop().unwrap(); let b = st(&fs, 0); set_st(&mut fs, 0, b - a);
                let v = fs.pop().unwrap(); m.set_f32(esp, v as f32);
                let v = (m.f32(esp.wrapping_add(0x28u32)) as f64); fs.push(v);
                let a = st(&fs, 0) * (m.f32(esp.wrapping_add(0x2cu32)) as f64); set_st(&mut fs, 0, a);
                let v = (m.f32(esp.wrapping_add(0x34u32)) as f64); fs.push(v);
                let a = st(&fs, 0) * (m.f32(esp.wrapping_add(0x20u32)) as f64); set_st(&mut fs, 0, a);
                let v = ecx; esp = esp.wrapping_sub(4); m.set_u32(esp, v);
                let a = fs.pop().unwrap(); let b = st(&fs, 0); set_st(&mut fs, 0, b - a);
                let v = fs.pop().unwrap(); m.set_f32(esp, v as f32);
                let v = (m.f32(esp.wrapping_add(0x38u32)) as f64); fs.push(v);
                let a = st(&fs, 0) * (m.f32(esp.wrapping_add(0x28u32)) as f64); set_st(&mut fs, 0, a);
                let v = (m.f32(esp.wrapping_add(0x34u32)) as f64); fs.push(v);
                let a = st(&fs, 0) * (m.f32(esp.wrapping_add(0x2cu32)) as f64); set_st(&mut fs, 0, a);
                let v = ecx; esp = esp.wrapping_sub(4); m.set_u32(esp, v);
                ecx = esp.wrapping_add(0x1cu32);
                let a = fs.pop().unwrap(); let b = st(&fs, 0); set_st(&mut fs, 0, b - a);
                let v = fs.pop().unwrap(); m.set_f32(esp, v as f32);
                for i in 0..3u32 { let w = m.u32(esp.wrapping_add(4 * i)); m.set_u32(ecx.wrapping_add(4 * i), w); } esp = esp.wrapping_add(12); eax = ecx;
                let v = (m.f32(esp.wrapping_add(0x20u32)) as f64); fs.push(v);
                let a = st(&fs, 0) * (m.f32(esp.wrapping_add(0x10u32)) as f64); set_st(&mut fs, 0, a);
                let v = (m.f32(esp.wrapping_add(0x1cu32)) as f64); fs.push(v);
                let a = st(&fs, 0) * (m.f32(esp.wrapping_add(0x14u32)) as f64); set_st(&mut fs, 0, a);
                let v = ecx; esp = esp.wrapping_sub(4); m.set_u32(esp, v);
                let a = fs.pop().unwrap(); let b = st(&fs, 0); set_st(&mut fs, 0, b - a);
                let v = fs.pop().unwrap(); m.set_f32(esp, v as f32);
                let v = (m.f32(esp.wrapping_add(0x20u32)) as f64); fs.push(v);
                let a = st(&fs, 0) * (m.f32(esp.wrapping_add(0x1cu32)) as f64); set_st(&mut fs, 0, a);
                let v = (m.f32(esp.wrapping_add(0x28u32)) as f64); fs.push(v);
                let a = st(&fs, 0) * (m.f32(esp.wrapping_add(0x14u32)) as f64); set_st(&mut fs, 0, a);
                let v = ecx; esp = esp.wrapping_sub(4); m.set_u32(esp, v);
                let a = fs.pop().unwrap(); let b = st(&fs, 0); set_st(&mut fs, 0, b - a);
                let v = fs.pop().unwrap(); m.set_f32(esp, v as f32);
                let v = (m.f32(esp.wrapping_add(0x2cu32)) as f64); fs.push(v);
                let a = st(&fs, 0) * (m.f32(esp.wrapping_add(0x1cu32)) as f64); set_st(&mut fs, 0, a);
                let v = (m.f32(esp.wrapping_add(0x28u32)) as f64); fs.push(v);
                let a = st(&fs, 0) * (m.f32(esp.wrapping_add(0x20u32)) as f64); set_st(&mut fs, 0, a);
                let v = ecx; esp = esp.wrapping_sub(4); m.set_u32(esp, v);
                ecx = esp.wrapping_add(0x54u32);
                let a = fs.pop().unwrap(); let b = st(&fs, 0); set_st(&mut fs, 0, b - a);
                let v = fs.pop().unwrap(); m.set_f32(esp, v as f32);
                for i in 0..3u32 { let w = m.u32(esp.wrapping_add(4 * i)); m.set_u32(ecx.wrapping_add(4 * i), w); } esp = esp.wrapping_add(12); eax = ecx;
                eax = m.u32(esp.wrapping_add(0x48u32));
                ecx = m.u32(esp.wrapping_add(0x4cu32));
                edx = m.u32(esp.wrapping_add(0x50u32));
                m.set_u32(esp.wrapping_add(0x130u32), eax);
                m.set_u32(esp.wrapping_add(0x134u32), ecx);
                eax = esp.wrapping_add(0x130u32);
                ecx = esp.wrapping_add(0x2f0u32);
                let v = eax; esp = esp.wrapping_sub(4); m.set_u32(esp, v);
                let v = ecx; esp = esp.wrapping_sub(4); m.set_u32(esp, v);
                m.set_u32(esp.wrapping_add(0x140u32), edx);
                let d = m.u32(esp); let a = m.u32(esp + 4); vec_unit(m, d, a); eax = d;
                edx = m.u32(eax);
                let (a, b) = (esp, 0x8u32); esp = a.wrapping_add(b); zf = a.wrapping_add(b) == 0;
                let v = (m.f32(esp.wrapping_add(0xc0u32)) as f64); fs.push(v);
                let b = (m.f32(0x64c258u32) as f64); let a = fs.pop().unwrap(); sw = fcom(a, b);
                m.set_u32(esp.wrapping_add(0x5cu32), edx);
                ecx = m.u32(eax.wrapping_add(4u32));
                m.set_u32(esp.wrapping_add(0x60u32), ecx);
                edx = m.u32(eax.wrapping_add(8u32));
                eax = (eax & !0xffff) | (sw & 0xffff);
                m.set_u32(esp.wrapping_add(0x64u32), edx);
                let r = ((eax >> 8) & 0xff) & 0x1u32; cf = false; of = false; zf = r == 0; sf = (r as i32) < 0;
                if !zf { pc = 0x58937c; continue; }
                eax = esp.wrapping_add(0xa0u32);
                ecx = esp.wrapping_add(0x190u32);
                let v = eax; esp = esp.wrapping_sub(4); m.set_u32(esp, v);
                let v = ecx; esp = esp.wrapping_sub(4); m.set_u32(esp, v);
                let d = m.u32(esp); let a = m.u32(esp + 4); eax = mat_inverse(m, d, a);
                let v = (m.f32(esp.wrapping_add(0x68u32)) as f64); fs.push(v);
                let a = st(&fs, 0) * (m.f32(esp.wrapping_add(0xc0u32)) as f64); set_st(&mut fs, 0, a);
                let v = (m.f32(esp.wrapping_add(0x64u32)) as f64); fs.push(v);
                let a = st(&fs, 0) * (m.f32(esp.wrapping_add(0xc4u32)) as f64); set_st(&mut fs, 0, a);
                let (a, b) = (esp, 0x4u32); esp = a.wrapping_add(b); zf = a.wrapping_add(b) == 0;
                let a = fs.pop().unwrap(); let b = st(&fs, 0); set_st(&mut fs, 0, b - a);
                let v = fs.pop().unwrap(); m.set_f32(esp, v as f32);
                let v = (m.f32(esp.wrapping_add(0x60u32)) as f64); fs.push(v);
                let a = st(&fs, 0) * (m.f32(esp.wrapping_add(0xc4u32)) as f64); set_st(&mut fs, 0, a);
                let v = (m.f32(esp.wrapping_add(0x68u32)) as f64); fs.push(v);
                let a = st(&fs, 0) * (m.f32(esp.wrapping_add(0xbcu32)) as f64); set_st(&mut fs, 0, a);
                let v = ecx; esp = esp.wrapping_sub(4); m.set_u32(esp, v);
                let a = fs.pop().unwrap(); let b = st(&fs, 0); set_st(&mut fs, 0, b - a);
                let v = fs.pop().unwrap(); m.set_f32(esp, v as f32);
                let v = (m.f32(esp.wrapping_add(0x6cu32)) as f64); fs.push(v);
                let a = st(&fs, 0) * (m.f32(esp.wrapping_add(0xc4u32)) as f64); set_st(&mut fs, 0, a);
                let v = (m.f32(esp.wrapping_add(0x68u32)) as f64); fs.push(v);
                let a = st(&fs, 0) * (m.f32(esp.wrapping_add(0xc8u32)) as f64); set_st(&mut fs, 0, a);
                let v = ecx; esp = esp.wrapping_sub(4); m.set_u32(esp, v);
                ecx = esp.wrapping_add(0x54u32);
                let a = fs.pop().unwrap(); let b = st(&fs, 0); set_st(&mut fs, 0, b - a);
                let v = fs.pop().unwrap(); m.set_f32(esp, v as f32);
                for i in 0..3u32 { let w = m.u32(esp.wrapping_add(4 * i)); m.set_u32(ecx.wrapping_add(4 * i), w); } esp = esp.wrapping_add(12); eax = ecx;
                edx = m.u32(esp.wrapping_add(0x48u32));
                eax = m.u32(esp.wrapping_add(0x4cu32));
                ecx = m.u32(esp.wrapping_add(0x50u32));
                m.set_u32(esp.wrapping_add(0x13cu32), edx);
                m.set_u32(esp.wrapping_add(0x140u32), eax);
                edx = esp.wrapping_add(0x13cu32);
                eax = esp.wrapping_add(0x84u32);
                let v = edx; esp = esp.wrapping_sub(4); m.set_u32(esp, v);
                let v = eax; esp = esp.wrapping_sub(4); m.set_u32(esp, v);
                m.set_u32(esp.wrapping_add(0x14cu32), ecx);
                let d = m.u32(esp); let a = m.u32(esp + 4); vec_unit(m, d, a); eax = d;
                let v = (m.f32(esp.wrapping_add(0x1a0u32)) as f64); fs.push(v);
                let a = st(&fs, 0) * (m.f32(esp.wrapping_add(0x8cu32)) as f64); set_st(&mut fs, 0, a);
                let v = (m.f32(esp.wrapping_add(0x1b8u32)) as f64); fs.push(v);
                let a = st(&fs, 0) * (m.f32(esp.wrapping_add(0x94u32)) as f64); set_st(&mut fs, 0, a);
                let (a, b) = (esp, 0x4u32); esp = a.wrapping_add(b); zf = a.wrapping_add(b) == 0;
                let a = fs.pop().unwrap(); let b = st(&fs, 0); set_st(&mut fs, 0, b + a);
                let v = (m.f32(esp.wrapping_add(0x1a8u32)) as f64); fs.push(v);
                let a = st(&fs, 0) * (m.f32(esp.wrapping_add(0x8cu32)) as f64); set_st(&mut fs, 0, a);
                let a = fs.pop().unwrap(); let b = st(&fs, 0); set_st(&mut fs, 0, b + a);
                let v = fs.pop().unwrap(); m.set_f32(esp, v as f32);
                let v = (m.f32(esp.wrapping_add(0x198u32)) as f64); fs.push(v);
                let a = st(&fs, 0) * (m.f32(esp.wrapping_add(0x88u32)) as f64); set_st(&mut fs, 0, a);
                let v = (m.f32(esp.wrapping_add(0x1b0u32)) as f64); fs.push(v);
                let a = st(&fs, 0) * (m.f32(esp.wrapping_add(0x90u32)) as f64); set_st(&mut fs, 0, a);
                let v = ecx; esp = esp.wrapping_sub(4); m.set_u32(esp, v);
                let a = fs.pop().unwrap(); let b = st(&fs, 0); set_st(&mut fs, 0, b + a);
                let v = (m.f32(esp.wrapping_add(0x1a8u32)) as f64); fs.push(v);
                let a = st(&fs, 0) * (m.f32(esp.wrapping_add(0x90u32)) as f64); set_st(&mut fs, 0, a);
                let a = fs.pop().unwrap(); let b = st(&fs, 0); set_st(&mut fs, 0, b + a);
                let v = fs.pop().unwrap(); m.set_f32(esp, v as f32);
                let v = (m.f32(esp.wrapping_add(0x198u32)) as f64); fs.push(v);
                let a = st(&fs, 0) * (m.f32(esp.wrapping_add(0x8cu32)) as f64); set_st(&mut fs, 0, a);
                let v = (m.f32(esp.wrapping_add(0x1b0u32)) as f64); fs.push(v);
                let a = st(&fs, 0) * (m.f32(esp.wrapping_add(0x94u32)) as f64); set_st(&mut fs, 0, a);
                let v = ecx; esp = esp.wrapping_sub(4); m.set_u32(esp, v);
                ecx = esp.wrapping_add(0x78u32);
                let a = fs.pop().unwrap(); let b = st(&fs, 0); set_st(&mut fs, 0, b + a);
                let v = (m.f32(esp.wrapping_add(0x1a8u32)) as f64); fs.push(v);
                let a = st(&fs, 0) * (m.f32(esp.wrapping_add(0x94u32)) as f64); set_st(&mut fs, 0, a);
                let a = fs.pop().unwrap(); let b = st(&fs, 0); set_st(&mut fs, 0, b + a);
                let v = fs.pop().unwrap(); m.set_f32(esp, v as f32);
                for i in 0..3u32 { let w = m.u32(esp.wrapping_add(4 * i)); m.set_u32(ecx.wrapping_add(4 * i), w); } esp = esp.wrapping_add(12); eax = ecx;
                let v = (m.f32(esp.wrapping_add(0x5cu32)) as f64); fs.push(v);
                let a = st(&fs, 0) * (m.f32(esp.wrapping_add(0xb8u32)) as f64); set_st(&mut fs, 0, a);
                let v = (m.f32(esp.wrapping_add(0x60u32)) as f64); fs.push(v);
                let a = st(&fs, 0) * (m.f32(esp.wrapping_add(0xbcu32)) as f64); set_st(&mut fs, 0, a);
                let a = fs.pop().unwrap(); let b = st(&fs, 0); set_st(&mut fs, 0, b + a);
                let v = (m.f32(esp.wrapping_add(0x64u32)) as f64); fs.push(v);
                let a = st(&fs, 0) * (m.f32(esp.wrapping_add(0xc0u32)) as f64); set_st(&mut fs, 0, a);
                let a = fs.pop().unwrap(); let b = st(&fs, 0); set_st(&mut fs, 0, b + a);
                let x = fs.pop().unwrap(); fs.push(((1.0 - x * x).sqrt()).atan2(x));
                let a = st(&fs, 0) * m.f64(0x64c958u32); set_st(&mut fs, 0, a);
                let v = (m.f32(esp.wrapping_add(0x54u32)) as f64); fs.push(v);
                let a = st(&fs, 0) - (m.f32(0x64f3e0u32) as f64); set_st(&mut fs, 0, a);
                let v = (m.f32(esp.wrapping_add(0x58u32)) as f64); fs.push(v);
                let a = st(&fs, 0) - (m.f32(0x64f3e0u32) as f64); set_st(&mut fs, 0, a);
                let a = st(&fs, 0) * (m.f32(0x65063cu32) as f64); set_st(&mut fs, 0, a);
                let a = st(&fs, 0) / st(&fs, 1); set_st(&mut fs, 0, a);
                let v = fs.pop().unwrap(); m.set_f32(esp.wrapping_add(0x44u32), v as f32);
                let a = st(&fs, 0) * st(&fs, 1); set_st(&mut fs, 0, a);
                let a = st(&fs, 0) * (m.f32(0x650638u32) as f64); set_st(&mut fs, 0, a);
                let v = fs.pop().unwrap(); m.set_f32(esp.wrapping_add(0x34u32), v as f32);
                let v = (m.f32(esp.wrapping_add(0x44u32)) as f64); fs.push(v);
                let b = st(&fs, 1); let a = fs.pop().unwrap(); sw = fcom(a, b);
                eax = (eax & !0xffff) | (sw & 0xffff);
                let r = ((eax >> 8) & 0xff) & 0x41u32; cf = false; of = false; zf = r == 0; sf = (r as i32) < 0;
                if !zf { pc = 0x588d2c; continue; }
                let v = fs.pop().unwrap(); m.set_f32(esp.wrapping_add(0x44u32), v as f32);
                pc = 0x588d2e; continue;
            }
            0x588d2c => {
                fs.pop().unwrap();
                pc = 0x588d2e;
            }
            0x588d2e => {
                edx = m.u32(esp.wrapping_add(0x44u32));
                ecx = esp.wrapping_add(0x208u32);
                let v = ecx; esp = esp.wrapping_sub(4); m.set_u32(esp, v);
                ecx = m.u32(esp.wrapping_add(0x70u32));
                let v = edx; esp = esp.wrapping_sub(4); m.set_u32(esp, v);
                edx = m.u32(esp.wrapping_add(0x78u32));
                let (a, b) = (esp, 0xcu32); esp = a.wrapping_sub(b); cf = a < b; zf = a == b; sf = (a.wrapping_sub(b) as i32) < 0; of = ((a ^ b) & (a ^ a.wrapping_sub(b)) & 0x8000_0000) != 0;
                let r = ebx ^ ebx; ebx = r; cf = false; of = false; zf = r == 0; sf = (r as i32) < 0;
                eax = esp;
                let (a, b) = (esp, 0xcu32); esp = a.wrapping_sub(b); cf = a < b; zf = a == b; sf = (a.wrapping_sub(b) as i32) < 0; of = ((a ^ b) & (a ^ a.wrapping_sub(b)) & 0x8000_0000) != 0;
                m.set_u32(eax, ecx);
                ecx = m.u32(esp.wrapping_add(0x94u32));
                m.set_u32(eax.wrapping_add(4u32), edx);
                edx = esp;
                m.set_u32(eax.wrapping_add(8u32), ecx);
                eax = m.u32(0x702650u32);
                ecx = m.u32(0x702654u32);
                m.set_u32(edx, eax);
                eax = m.u32(0x702658u32);
                m.set_u32(edx.wrapping_add(4u32), ecx);
                ecx = esp.wrapping_add(0x37cu32);
                let v = ecx; esp = esp.wrapping_sub(4); m.set_u32(esp, v);
                m.set_u32(edx.wrapping_add(8u32), eax);
                let d = m.u32(esp); let p = [m.f32(esp + 4), m.f32(esp + 8), m.f32(esp + 12)]; let dir = [m.f32(esp + 16), m.f32(esp + 20), m.f32(esp + 24)]; let r = m.f32(esp + 28); mat_look(m, d, p, dir, r); eax = d;
                let (a, b) = (esp, 0x20u32); esp = a.wrapping_add(b); zf = a.wrapping_add(b) == 0;
                edx = esp.wrapping_add(0x23cu32);
                let v = eax; esp = esp.wrapping_sub(4); m.set_u32(esp, v);
                let v = edx; esp = esp.wrapping_sub(4); m.set_u32(esp, v);
                let d = m.u32(esp); let a = m.u32(esp + 4); let b = m.u32(esp + 8); mat_mul(m, d, a, b); eax = d;
                eax = esp.wrapping_add(0xdcu32);
                ecx = esp.wrapping_add(0x244u32);
                let v = eax; esp = esp.wrapping_sub(4); m.set_u32(esp, v);
                edx = esp.wrapping_add(0x170u32);
                let v = ecx; esp = esp.wrapping_sub(4); m.set_u32(esp, v);
                let v = edx; esp = esp.wrapping_sub(4); m.set_u32(esp, v);
                let d = m.u32(esp); let a = m.u32(esp + 4); let b = m.u32(esp + 8); mat_mul(m, d, a, b); eax = d;
                let v = (m.f32(esp.wrapping_add(0x34u32)) as f64); fs.push(v);
                let a = st(&fs, 0) * (m.f32(esp.wrapping_add(0x190u32)) as f64); set_st(&mut fs, 0, a);
                let v = (m.f32(esp.wrapping_add(0x38u32)) as f64); fs.push(v);
                let a = st(&fs, 0) * (m.f32(esp.wrapping_add(0x194u32)) as f64); set_st(&mut fs, 0, a);
                let (a, b) = (esp, 0x18u32); esp = a.wrapping_add(b); zf = a.wrapping_add(b) == 0;
                let a = fs.pop().unwrap(); let b = st(&fs, 0); set_st(&mut fs, 0, b + a);
                let v = (m.f32(esp.wrapping_add(0x24u32)) as f64); fs.push(v);
                let a = st(&fs, 0) * (m.f32(esp.wrapping_add(0x180u32)) as f64); set_st(&mut fs, 0, a);
                let a = fs.pop().unwrap(); let b = st(&fs, 0); set_st(&mut fs, 0, b + a);
                let b = (m.f32(0x64c258u32) as f64); let a = fs.pop().unwrap(); sw = fcom(a, b);
                eax = (eax & !0xffff) | (sw & 0xffff);
                let r = ((eax >> 8) & 0xff) & 0x1u32; cf = false; of = false; zf = r == 0; sf = (r as i32) < 0;
                if !zf { pc = 0x588e77; continue; }
                let v = (m.f32(esp.wrapping_add(0x44u32)) as f64); fs.push(v);
                let b = m.f64(0x650630u32); let a = fs.pop().unwrap(); sw = fcom(a, b);
                eax = (eax & !0xffff) | (sw & 0xffff);
                let r = ((eax >> 8) & 0xff) & 0x41u32; cf = false; of = false; zf = r == 0; sf = (r as i32) < 0;
                if zf { pc = 0x588e77; continue; }
                let v = (m.f32(esp.wrapping_add(0x5cu32)) as f64); fs.push(v);
                let a = st(&fs, 0) * (m.f32(esp.wrapping_add(0x178u32)) as f64); set_st(&mut fs, 0, a);
                let v = (m.f32(esp.wrapping_add(0x60u32)) as f64); fs.push(v);
                let a = st(&fs, 0) * (m.f32(esp.wrapping_add(0x17cu32)) as f64); set_st(&mut fs, 0, a);
                let a = fs.pop().unwrap(); let b = st(&fs, 0); set_st(&mut fs, 0, b + a);
                let v = (m.f32(esp.wrapping_add(0x64u32)) as f64); fs.push(v);
                let a = st(&fs, 0) * (m.f32(esp.wrapping_add(0x180u32)) as f64); set_st(&mut fs, 0, a);
                let a = fs.pop().unwrap(); let b = st(&fs, 0); set_st(&mut fs, 0, b + a);
                let b = m.f64(0x64b678u32); let a = fs.pop().unwrap(); sw = fcom(a, b);
                eax = (eax & !0xffff) | (sw & 0xffff);
                let r = ((eax >> 8) & 0xff) & 0x1u32; cf = false; of = false; zf = r == 0; sf = (r as i32) < 0;
                if zf { pc = 0x588e5f; continue; }
                let v = (m.f32(esp.wrapping_add(0x5cu32)) as f64); fs.push(v);
                let a = st(&fs, 0) * (m.f32(esp.wrapping_add(0xb8u32)) as f64); set_st(&mut fs, 0, a);
                let v = (m.f32(esp.wrapping_add(0x60u32)) as f64); fs.push(v);
                let a = st(&fs, 0) * (m.f32(esp.wrapping_add(0xbcu32)) as f64); set_st(&mut fs, 0, a);
                let a = fs.pop().unwrap(); let b = st(&fs, 0); set_st(&mut fs, 0, b + a);
                let v = (m.f32(esp.wrapping_add(0x64u32)) as f64); fs.push(v);
                let a = st(&fs, 0) * (m.f32(esp.wrapping_add(0xc0u32)) as f64); set_st(&mut fs, 0, a);
                let a = fs.pop().unwrap(); let b = st(&fs, 0); set_st(&mut fs, 0, b + a);
                let b = m.f64(0x64b678u32); let a = fs.pop().unwrap(); sw = fcom(a, b);
                eax = (eax & !0xffff) | (sw & 0xffff);
                let r = ((eax >> 8) & 0xff) & 0x41u32; cf = false; of = false; zf = r == 0; sf = (r as i32) < 0;
                if zf { pc = 0x588e77; continue; }
                pc = 0x588e5f;
            }
            0x588e5f => {
                let v = (m.f32(esp.wrapping_add(0x180u32)) as f64); fs.push(v);
                let b = (m.f32(0x64c258u32) as f64); let a = fs.pop().unwrap(); sw = fcom(a, b);
                eax = (eax & !0xffff) | (sw & 0xffff);
                let r = ((eax >> 8) & 0xff) & 0x1u32; cf = false; of = false; zf = r == 0; sf = (r as i32) < 0;
                if zf { pc = 0x5892be; continue; }
                pc = 0x588e77;
            }
            0x588e77 => {
                eax = m.u32(esp.wrapping_add(0x68u32));
                ecx = (ecx & !0xff) | (((m.rd8(eax.wrapping_add(0x28u32)) as u32)) & 0xff);
                let r = (ecx & 0xff) | 0x1u32; ecx = (ecx & !0xff) | ((r) & 0xff); cf = false; of = false; zf = r == 0; sf = (r as i32) < 0;
                m.wr8(eax.wrapping_add(0x28u32), ((ecx & 0xff)) as u8);
                let v = ecx; esp = esp.wrapping_sub(4); m.set_u32(esp, v);
                let v = (m.f32(esp.wrapping_add(0x20u32)) as f64); fs.push(v);
                let a = st(&fs, 0) * (m.f32(esp.wrapping_add(0x180u32)) as f64); set_st(&mut fs, 0, a);
                let v = (m.f32(esp.wrapping_add(0x24u32)) as f64); fs.push(v);
                let a = st(&fs, 0) * (m.f32(esp.wrapping_add(0x17cu32)) as f64); set_st(&mut fs, 0, a);
                let a = fs.pop().unwrap(); let b = st(&fs, 0); set_st(&mut fs, 0, b - a);
                let v = fs.pop().unwrap(); m.set_f32(esp, v as f32);
                let v = (m.f32(esp.wrapping_add(0x28u32)) as f64); fs.push(v);
                let a = st(&fs, 0) * (m.f32(esp.wrapping_add(0x17cu32)) as f64); set_st(&mut fs, 0, a);
                let v = (m.f32(esp.wrapping_add(0x20u32)) as f64); fs.push(v);
                let a = st(&fs, 0) * (m.f32(esp.wrapping_add(0x184u32)) as f64); set_st(&mut fs, 0, a);
                let v = ecx; esp = esp.wrapping_sub(4); m.set_u32(esp, v);
                let a = fs.pop().unwrap(); let b = st(&fs, 0); set_st(&mut fs, 0, b - a);
                let v = fs.pop().unwrap(); m.set_f32(esp, v as f32);
                let v = (m.f32(esp.wrapping_add(0x28u32)) as f64); fs.push(v);
                let a = st(&fs, 0) * (m.f32(esp.wrapping_add(0x188u32)) as f64); set_st(&mut fs, 0, a);
                let v = (m.f32(esp.wrapping_add(0x2cu32)) as f64); fs.push(v);
                let a = st(&fs, 0) * (m.f32(esp.wrapping_add(0x184u32)) as f64); set_st(&mut fs, 0, a);
                let v = ecx; esp = esp.wrapping_sub(4); m.set_u32(esp, v);
                ecx = esp.wrapping_add(0x1cu32);
                let a = fs.pop().unwrap(); let b = st(&fs, 0); set_st(&mut fs, 0, b - a);
                let v = fs.pop().unwrap(); m.set_f32(esp, v as f32);
                for i in 0..3u32 { let w = m.u32(esp.wrapping_add(4 * i)); m.set_u32(ecx.wrapping_add(4 * i), w); } esp = esp.wrapping_add(12); eax = ecx;
                let v = (m.f32(esp.wrapping_add(0x20u32)) as f64); fs.push(v);
                let a = st(&fs, 0) * (m.f32(esp.wrapping_add(0x10u32)) as f64); set_st(&mut fs, 0, a);
                let v = (m.f32(esp.wrapping_add(0x1cu32)) as f64); fs.push(v);
                let a = st(&fs, 0) * (m.f32(esp.wrapping_add(0x14u32)) as f64); set_st(&mut fs, 0, a);
                let v = ecx; esp = esp.wrapping_sub(4); m.set_u32(esp, v);
                let a = fs.pop().unwrap(); let b = st(&fs, 0); set_st(&mut fs, 0, b - a);
                let v = fs.pop().unwrap(); m.set_f32(esp, v as f32);
                let v = (m.f32(esp.wrapping_add(0x20u32)) as f64); fs.push(v);
                let a = st(&fs, 0) * (m.f32(esp.wrapping_add(0x1cu32)) as f64); set_st(&mut fs, 0, a);
                let v = (m.f32(esp.wrapping_add(0x28u32)) as f64); fs.push(v);
                let a = st(&fs, 0) * (m.f32(esp.wrapping_add(0x14u32)) as f64); set_st(&mut fs, 0, a);
                let v = ecx; esp = esp.wrapping_sub(4); m.set_u32(esp, v);
                let a = fs.pop().unwrap(); let b = st(&fs, 0); set_st(&mut fs, 0, b - a);
                let v = fs.pop().unwrap(); m.set_f32(esp, v as f32);
                let v = (m.f32(esp.wrapping_add(0x2cu32)) as f64); fs.push(v);
                let a = st(&fs, 0) * (m.f32(esp.wrapping_add(0x1cu32)) as f64); set_st(&mut fs, 0, a);
                let v = (m.f32(esp.wrapping_add(0x28u32)) as f64); fs.push(v);
                let a = st(&fs, 0) * (m.f32(esp.wrapping_add(0x20u32)) as f64); set_st(&mut fs, 0, a);
                let v = ecx; esp = esp.wrapping_sub(4); m.set_u32(esp, v);
                ecx = esp.wrapping_add(0x44u32);
                let a = fs.pop().unwrap(); let b = st(&fs, 0); set_st(&mut fs, 0, b - a);
                let v = fs.pop().unwrap(); m.set_f32(esp, v as f32);
                for i in 0..3u32 { let w = m.u32(esp.wrapping_add(4 * i)); m.set_u32(ecx.wrapping_add(4 * i), w); } esp = esp.wrapping_add(12); eax = ecx;
                let v = (m.f32(esp.wrapping_add(0x1cu32)) as f64); fs.push(v);
                let a = st(&fs, 0) * (m.f32(esp.wrapping_add(0x3cu32)) as f64); set_st(&mut fs, 0, a);
                let v = (m.f32(esp.wrapping_add(0x20u32)) as f64); fs.push(v);
                let a = st(&fs, 0) * (m.f32(esp.wrapping_add(0x38u32)) as f64); set_st(&mut fs, 0, a);
                let v = ecx; esp = esp.wrapping_sub(4); m.set_u32(esp, v);
                let a = fs.pop().unwrap(); let b = st(&fs, 0); set_st(&mut fs, 0, b - a);
                let v = fs.pop().unwrap(); m.set_f32(esp, v as f32);
                let v = (m.f32(esp.wrapping_add(0x28u32)) as f64); fs.push(v);
                let a = st(&fs, 0) * (m.f32(esp.wrapping_add(0x3cu32)) as f64); set_st(&mut fs, 0, a);
                let v = (m.f32(esp.wrapping_add(0x20u32)) as f64); fs.push(v);
                let a = st(&fs, 0) * (m.f32(esp.wrapping_add(0x44u32)) as f64); set_st(&mut fs, 0, a);
                let v = ecx; esp = esp.wrapping_sub(4); m.set_u32(esp, v);
                let a = fs.pop().unwrap(); let b = st(&fs, 0); set_st(&mut fs, 0, b - a);
                let v = fs.pop().unwrap(); m.set_f32(esp, v as f32);
                let v = (m.f32(esp.wrapping_add(0x28u32)) as f64); fs.push(v);
                let a = st(&fs, 0) * (m.f32(esp.wrapping_add(0x48u32)) as f64); set_st(&mut fs, 0, a);
                let v = (m.f32(esp.wrapping_add(0x2cu32)) as f64); fs.push(v);
                let a = st(&fs, 0) * (m.f32(esp.wrapping_add(0x44u32)) as f64); set_st(&mut fs, 0, a);
                let v = ecx; esp = esp.wrapping_sub(4); m.set_u32(esp, v);
                ecx = esp.wrapping_add(0x54u32);
                let a = fs.pop().unwrap(); let b = st(&fs, 0); set_st(&mut fs, 0, b - a);
                let v = fs.pop().unwrap(); m.set_f32(esp, v as f32);
                for i in 0..3u32 { let w = m.u32(esp.wrapping_add(4 * i)); m.set_u32(ecx.wrapping_add(4 * i), w); } esp = esp.wrapping_add(12); eax = ecx;
                eax = m.u32(esp.wrapping_add(0x48u32));
                ecx = m.u32(esp.wrapping_add(0x4cu32));
                edx = m.u32(esp.wrapping_add(0x50u32));
                m.set_u32(esp.wrapping_add(0x28u32), eax);
                eax = esp.wrapping_add(0xd0u32);
                m.set_u32(esp.wrapping_add(0x2cu32), ecx);
                m.set_u32(esp.wrapping_add(0x30u32), edx);
                let v = eax; esp = esp.wrapping_sub(4); m.set_u32(esp, v);
                ecx = esp.wrapping_add(0x2cu32);
                edx = esp.wrapping_add(0x2d0u32);
                let v = ecx; esp = esp.wrapping_sub(4); m.set_u32(esp, v);
                let v = edx; esp = esp.wrapping_sub(4); m.set_u32(esp, v);
                let d = m.u32(esp); let v = m.u32(esp + 4); let t = m.u32(esp + 8); rotate(m, d, v, t); eax = d;
                ecx = m.u32(eax);
                let (a, b) = (esp, 0xcu32); esp = a.wrapping_add(b); zf = a.wrapping_add(b) == 0;
                let v = (m.f32(esp.wrapping_add(0x58u32)) as f64); fs.push(v);
                let b = (m.f32(esp.wrapping_add(0x34u32)) as f64); let a = fs.pop().unwrap(); sw = fcom(a, b);
                m.set_u32(esp.wrapping_add(0x28u32), ecx);
                edx = m.u32(eax.wrapping_add(4u32));
                m.set_u32(esp.wrapping_add(0x2cu32), edx);
                eax = m.u32(eax.wrapping_add(8u32));
                m.set_u32(esp.wrapping_add(0x30u32), eax);
                eax = (eax & !0xffff) | (sw & 0xffff);
                let r = ((eax >> 8) & 0xff) & 0x41u32; cf = false; of = false; zf = r == 0; sf = (r as i32) < 0;
                if !zf { pc = 0x58910f; continue; }
                let v = (m.f32(esp.wrapping_add(0x34u32)) as f64); fs.push(v);
                let a = st(&fs, 0) / (m.f32(esp.wrapping_add(0x58u32)) as f64); set_st(&mut fs, 0, a);
                let v = ecx; esp = esp.wrapping_sub(4); m.set_u32(esp, v);
                let a = (m.f32(0x64c250u32) as f64) - st(&fs, 0); set_st(&mut fs, 0, a);
                m.set_f32(esp.wrapping_add(0x38u32), st(&fs, 0) as f32);
                let v = st(&fs, 0); fs.push(v);
                let a = st(&fs, 0) * (m.f32(ebp.wrapping_add(0x1a8u32)) as f64); set_st(&mut fs, 0, a);
                let v = fs.pop().unwrap(); m.set_f32(esp, v as f32);
                let v = ecx; esp = esp.wrapping_sub(4); m.set_u32(esp, v);
                let v = st(&fs, 0); fs.push(v);
                let a = st(&fs, 0) * (m.f32(ebp.wrapping_add(0x1a4u32)) as f64); set_st(&mut fs, 0, a);
                let v = fs.pop().unwrap(); m.set_f32(esp, v as f32);
                let v = ecx; esp = esp.wrapping_sub(4); m.set_u32(esp, v);
                ecx = esp.wrapping_add(0x54u32);
                let a = st(&fs, 0) * (m.f32(ebp.wrapping_add(0x1a0u32)) as f64); set_st(&mut fs, 0, a);
                let v = fs.pop().unwrap(); m.set_f32(esp, v as f32);
                for i in 0..3u32 { let w = m.u32(esp.wrapping_add(4 * i)); m.set_u32(ecx.wrapping_add(4 * i), w); } esp = esp.wrapping_add(12); eax = ecx;
                eax = m.u32(esp.wrapping_add(0x50u32));
                edx = m.u32(esp.wrapping_add(0x4cu32));
                ecx = m.u32(esp.wrapping_add(0x48u32));
                m.set_u32(esp.wrapping_add(0x108u32), eax);
                m.set_u32(esp.wrapping_add(0x104u32), edx);
                edx = m.u32(ebp);
                eax = esp.wrapping_add(0x100u32);
                m.set_u32(esp.wrapping_add(0x100u32), ecx);
                let v = 0x67da04u32; esp = esp.wrapping_sub(4); m.set_u32(esp, v);
                let v = eax; esp = esp.wrapping_sub(4); m.set_u32(esp, v);
                ecx = ebp;
                let a0 = m.u32(esp); let a1 = m.u32(esp + 4); esp = esp.wrapping_add(8); o.virt(m, ecx, 0x90, &[a0, a1]);
                ecx = m.u32(esp.wrapping_add(0x34u32));
                esi = m.u32(ebp);
                let v = 0x67d9f8u32; esp = esp.wrapping_sub(4); m.set_u32(esp, v);
                edx = ebp.wrapping_add(0x1acu32);
                let v = ecx; esp = esp.wrapping_sub(4); m.set_u32(esp, v);
                eax = esp.wrapping_add(0x298u32);
                let v = edx; esp = esp.wrapping_sub(4); m.set_u32(esp, v);
                let v = eax; esp = esp.wrapping_sub(4); m.set_u32(esp, v);
                let d = m.u32(esp); let a = m.u32(esp + 4); let s = m.f32(esp + 8); vec_scale(m, d, a, s); eax = d;
                let (a, b) = (esp, 0xcu32); esp = a.wrapping_add(b); zf = a.wrapping_add(b) == 0;
                ecx = ebp;
                let v = eax; esp = esp.wrapping_sub(4); m.set_u32(esp, v);
                let a0 = m.u32(esp); let a1 = m.u32(esp + 4); esp = esp.wrapping_add(8); o.virt(m, ecx, 0x94, &[a0, a1]);
                let v = (m.f32(esp.wrapping_add(0x58u32)) as f64); fs.push(v);
                let b = (m.f32(esp.wrapping_add(0x54u32)) as f64); let a = fs.pop().unwrap(); sw = fcom(a, b);
                ebx = 0x1u32;
                eax = (eax & !0xffff) | (sw & 0xffff);
                let r = ((eax >> 8) & 0xff) & 0x41u32; cf = false; of = false; zf = r == 0; sf = (r as i32) < 0;
                if !zf { pc = 0x5890a0; continue; }
                ecx = m.u32(esp.wrapping_add(0x6cu32));
                edx = m.u32(esp.wrapping_add(0x70u32));
                eax = m.u32(esp.wrapping_add(0x74u32));
                m.set_u32(esp.wrapping_add(0x28u32), ecx);
                m.set_u32(esp.wrapping_add(0x2cu32), edx);
                pc = 0x58910b; continue;
            }
            0x5890a0 => {
                let v = (m.f32(esp.wrapping_add(0x58u32)) as f64); fs.push(v);
                let a = st(&fs, 0) / (m.f32(esp.wrapping_add(0x54u32)) as f64); set_st(&mut fs, 0, a);
                let v = ecx; esp = esp.wrapping_sub(4); m.set_u32(esp, v);
                ecx = esp.wrapping_add(0x2cu32);
                edx = esp.wrapping_add(0x2c4u32);
                let v = fs.pop().unwrap(); m.set_f32(esp.wrapping_add(0x38u32), v as f32);
                let v = (m.f32(0x64c250u32) as f64); fs.push(v);
                let a = st(&fs, 0) - (m.f32(esp.wrapping_add(0x38u32)) as f64); set_st(&mut fs, 0, a);
                let v = fs.pop().unwrap(); m.set_f32(esp, v as f32);
                let v = ecx; esp = esp.wrapping_sub(4); m.set_u32(esp, v);
                let v = edx; esp = esp.wrapping_sub(4); m.set_u32(esp, v);
                let d = m.u32(esp); let a = m.u32(esp + 4); let s = m.f32(esp + 8); vec_scale(m, d, a, s); eax = d;
                let (a, b) = (esp, 0xcu32); esp = a.wrapping_add(b); zf = a.wrapping_add(b) == 0;
                ecx = esp.wrapping_add(0x6cu32);
                edx = esp.wrapping_add(0x2e4u32);
                let v = eax; esp = esp.wrapping_sub(4); m.set_u32(esp, v);
                eax = m.u32(esp.wrapping_add(0x38u32));
                let v = eax; esp = esp.wrapping_sub(4); m.set_u32(esp, v);
                let v = ecx; esp = esp.wrapping_sub(4); m.set_u32(esp, v);
                let v = edx; esp = esp.wrapping_sub(4); m.set_u32(esp, v);
                let d = m.u32(esp); let a = m.u32(esp + 4); let s = m.f32(esp + 8); vec_scale(m, d, a, s); eax = d;
                let (a, b) = (esp, 0xcu32); esp = a.wrapping_add(b); zf = a.wrapping_add(b) == 0;
                let v = eax; esp = esp.wrapping_sub(4); m.set_u32(esp, v);
                eax = esp.wrapping_add(0x2bcu32);
                let v = eax; esp = esp.wrapping_sub(4); m.set_u32(esp, v);
                let d = m.u32(esp); let a = m.u32(esp + 4); let b = m.u32(esp + 8); vec_add(m, d, a, b); eax = d;
                ecx = m.u32(eax);
                let (a, b) = (esp, 0xcu32); esp = a.wrapping_add(b); zf = a.wrapping_add(b) == 0;
                m.set_u32(esp.wrapping_add(0x28u32), ecx);
                edx = m.u32(eax.wrapping_add(4u32));
                m.set_u32(esp.wrapping_add(0x2cu32), edx);
                eax = m.u32(eax.wrapping_add(8u32));
                pc = 0x58910b;
            }
            0x58910b => {
                m.set_u32(esp.wrapping_add(0x30u32), eax);
                pc = 0x58910f;
            }
            0x58910f => {
                let v = (m.f32(esp.wrapping_add(0x90u32)) as f64); fs.push(v);
                let v = (m.f32(esp.wrapping_add(0x94u32)) as f64); fs.push(v);
                let x = fs.pop().unwrap(); let y = st(&fs, 0); set_st(&mut fs, 0, y.atan2(x));
                ecx = esp.wrapping_add(0x1e8u32);
                edx = esp.wrapping_add(0xd0u32);
                let v = ecx; esp = esp.wrapping_sub(4); m.set_u32(esp, v);
                let v = edx; esp = esp.wrapping_sub(4); m.set_u32(esp, v);
                let a = st(&fs, 0); set_st(&mut fs, 0, -a);
                let v = fs.pop().unwrap(); m.set_f32(esp.wrapping_add(0x4cu32), v as f32);
                let mat = m.u32(esp); let o6 = m.u32(esp + 4); matrix_pose_f32(m, mat, [o6, o6 + 4, o6 + 8, o6 + 12, o6 + 16, o6 + 20]);
                eax = esp.wrapping_add(0xf0u32);
                ecx = esp.wrapping_add(0x64u32);
                let v = eax; esp = esp.wrapping_sub(4); m.set_u32(esp, v);
                let v = ecx; esp = esp.wrapping_sub(4); m.set_u32(esp, v);
                let a = m.u32(esp); let b = m.u32(esp + 4); fs.push(vec_dot(m, a, b));
                let (a, b) = (esp, 0x10u32); esp = a.wrapping_add(b); zf = a.wrapping_add(b) == 0;
                let x = fs.pop().unwrap(); fs.push(((1.0 - x * x).sqrt()).atan2(x));
                let a = st(&fs, 0) * m.f64(0x650628u32); set_st(&mut fs, 0, a);
                ecx = m.u32(esp.wrapping_add(0x6cu32));
                let v = fs.pop().unwrap(); m.set_f32(esp.wrapping_add(0x34u32), v as f32);
                edx = m.u32(esp.wrapping_add(0x34u32));
                let v = edx; esp = esp.wrapping_sub(4); m.set_u32(esp, v);
                edx = m.u32(esp.wrapping_add(0x74u32));
                let (a, b) = (esp, 0xcu32); esp = a.wrapping_sub(b); cf = a < b; zf = a == b; sf = (a.wrapping_sub(b) as i32) < 0; of = ((a ^ b) & (a ^ a.wrapping_sub(b)) & 0x8000_0000) != 0;
                eax = esp;
                let (a, b) = (esp, 0xcu32); esp = a.wrapping_sub(b); cf = a < b; zf = a == b; sf = (a.wrapping_sub(b) as i32) < 0; of = ((a ^ b) & (a ^ a.wrapping_sub(b)) & 0x8000_0000) != 0;
                m.set_u32(eax, ecx);
                ecx = m.u32(esp.wrapping_add(0x90u32));
                m.set_u32(eax.wrapping_add(4u32), edx);
                edx = esp;
                m.set_u32(eax.wrapping_add(8u32), ecx);
                eax = m.u32(0x702650u32);
                ecx = m.u32(0x702654u32);
                m.set_u32(edx, eax);
                eax = m.u32(0x702658u32);
                m.set_u32(edx.wrapping_add(4u32), ecx);
                ecx = esp.wrapping_add(0x3d8u32);
                let v = ecx; esp = esp.wrapping_sub(4); m.set_u32(esp, v);
                m.set_u32(edx.wrapping_add(8u32), eax);
                let d = m.u32(esp); let p = [m.f32(esp + 4), m.f32(esp + 8), m.f32(esp + 12)]; let dir = [m.f32(esp + 16), m.f32(esp + 20), m.f32(esp + 24)]; let r = m.f32(esp + 28); mat_look(m, d, p, dir, r); eax = d;
                let v = (m.f32(esp.wrapping_add(0x64u32)) as f64); fs.push(v);
                let a = st(&fs, 0) - (m.f32(esp.wrapping_add(0x214u32)) as f64); set_st(&mut fs, 0, a);
                let (a, b) = (esp, 0x20u32); esp = a.wrapping_add(b); zf = a.wrapping_add(b) == 0;
                edx = esp.wrapping_add(0x32cu32);
                let v = eax; esp = esp.wrapping_sub(4); m.set_u32(esp, v);
                let v = ecx; esp = esp.wrapping_sub(4); m.set_u32(esp, v);
                let v = fs.pop().unwrap(); m.set_f32(esp, v as f32);
                let v = edx; esp = esp.wrapping_sub(4); m.set_u32(esp, v);
                let d = m.u32(esp); let a = m.f32(esp + 4); mat_rot_z(m, d, a); eax = d;
                let (a, b) = (esp, 0x8u32); esp = a.wrapping_add(b); zf = a.wrapping_add(b) == 0;
                let v = eax; esp = esp.wrapping_sub(4); m.set_u32(esp, v);
                eax = esp.wrapping_add(0x394u32);
                let v = eax; esp = esp.wrapping_sub(4); m.set_u32(esp, v);
                let d = m.u32(esp); let a = m.u32(esp + 4); let b = m.u32(esp + 8); mat_mul(m, d, a, b); eax = d;
                esi = eax;
                eax = m.u32(ebp.wrapping_add(0x4b8u32));
                let (a, b) = (esp, 0xcu32); esp = a.wrapping_add(b); zf = a.wrapping_add(b) == 0;
                ecx = 0xcu32;
                edi = esp.wrapping_add(0x238u32);
                let (a, b) = (eax, 0x4u32); let r = a.wrapping_sub(b); cf = a < b; zf = a == b; sf = (r as i32) < 0; of = ((a ^ b) & (a ^ r) & 0x8000_0000) != 0;
                while ecx != 0 { let w = m.u32(esi); m.set_u32(edi, w); esi = esi.wrapping_add(4); edi = edi.wrapping_add(4); ecx = ecx.wrapping_sub(1); }
                if !zf { pc = 0x5892be; continue; }
                ecx = m.u32(esp.wrapping_add(0x68u32));
                esi = m.u32(ecx.wrapping_add(0x2cu32));
                let r = esi & esi; cf = false; of = false; zf = r == 0; sf = (r as i32) < 0;
                if zf { pc = 0x5892be; continue; }
                eax = m.u32(esi.wrapping_add(0xcu32));
                let r = eax & eax; cf = false; of = false; zf = r == 0; sf = (r as i32) < 0;
                if zf { pc = 0x5892be; continue; }
                let v = 0x2u32; esp = esp.wrapping_sub(4); m.set_u32(esp, v);
                let v = 0x67da28u32; esp = esp.wrapping_sub(4); m.set_u32(esp, v);
                let v = eax; esp = esp.wrapping_sub(4); m.set_u32(esp, v);
                eax = c_strncmp(m, m.u32(esp), m.u32(esp + 4), m.u32(esp + 8));
                let (a, b) = (esp, 0xcu32); esp = a.wrapping_add(b); zf = a.wrapping_add(b) == 0;
                let r = eax & eax; cf = false; of = false; zf = r == 0; sf = (r as i32) < 0;
                if !zf { pc = 0x5892be; continue; }
                edi = m.u32(esi.wrapping_add(0xcu32));
                let r = ecx | 0xffffffffu32; ecx = r; cf = false; of = false; zf = r == 0; sf = (r as i32) < 0;
                while ecx != 0 { let b = m.rd8(edi); edi = edi.wrapping_add(1); ecx = ecx.wrapping_sub(1); zf = b == (eax as u8); if zf { break; } }
                let r = !ecx; ecx = r;
                let (a, b) = (edi, ecx); edi = a.wrapping_sub(b); cf = a < b; zf = a == b; sf = (a.wrapping_sub(b) as i32) < 0; of = ((a ^ b) & (a ^ a.wrapping_sub(b)) & 0x8000_0000) != 0;
                edx = esp.wrapping_add(0x1c0u32);
                eax = ecx;
                esi = edi;
                edi = edx;
                let r = ecx >> (0x2u32 & 31); ecx = r; zf = r == 0;
                while ecx != 0 { let w = m.u32(esi); m.set_u32(edi, w); esi = esi.wrapping_add(4); edi = edi.wrapping_add(4); ecx = ecx.wrapping_sub(1); }
                ecx = eax;
                let r = eax ^ eax; eax = r; cf = false; of = false; zf = r == 0; sf = (r as i32) < 0;
                let r = ecx & 0x3u32; ecx = r; cf = false; of = false; zf = r == 0; sf = (r as i32) < 0;
                while ecx != 0 { let b = m.rd8(esi); m.wr8(edi, b); esi = esi.wrapping_add(1); edi = edi.wrapping_add(1); ecx = ecx.wrapping_sub(1); }
                edi = esp.wrapping_add(0x1c0u32);
                let r = ecx | 0xffffffffu32; ecx = r; cf = false; of = false; zf = r == 0; sf = (r as i32) < 0;
                while ecx != 0 { let b = m.rd8(edi); edi = edi.wrapping_add(1); ecx = ecx.wrapping_sub(1); zf = b == (eax as u8); if zf { break; } }
                let r = !ecx; ecx = r;
                let a = ecx; let r = a.wrapping_sub(1); ecx = r; zf = r == 0; sf = (r as i32) < 0; of = a == 0x8000_0000;
                let (a, b) = (ecx, 0x2u32); let r = a.wrapping_sub(b); cf = a < b; zf = a == b; sf = (r as i32) < 0; of = ((a ^ b) & (a ^ r) & 0x8000_0000) != 0;
                if zf || (sf != of) { pc = 0x5892be; continue; }
                edi = esp.wrapping_add(0x1c2u32);
                let r = ecx | 0xffffffffu32; ecx = r; cf = false; of = false; zf = r == 0; sf = (r as i32) < 0;
                while ecx != 0 { let b = m.rd8(edi); edi = edi.wrapping_add(1); ecx = ecx.wrapping_sub(1); zf = b == (eax as u8); if zf { break; } }
                let r = !ecx; ecx = r;
                let (a, b) = (edi, ecx); edi = a.wrapping_sub(b); cf = a < b; zf = a == b; sf = (a.wrapping_sub(b) as i32) < 0; of = ((a ^ b) & (a ^ a.wrapping_sub(b)) & 0x8000_0000) != 0;
                edx = esp.wrapping_add(0x268u32);
                eax = ecx;
                esi = edi;
                edi = edx;
                let r = ecx >> (0x2u32 & 31); ecx = r; zf = r == 0;
                while ecx != 0 { let w = m.u32(esi); m.set_u32(edi, w); esi = esi.wrapping_add(4); edi = edi.wrapping_add(4); ecx = ecx.wrapping_sub(1); }
                ecx = eax;
                let r = ecx & 0x3u32; ecx = r; cf = false; of = false; zf = r == 0; sf = (r as i32) < 0;
                while ecx != 0 { let b = m.rd8(esi); m.wr8(edi, b); esi = esi.wrapping_add(1); edi = edi.wrapping_add(1); ecx = ecx.wrapping_sub(1); }
                ecx = esp.wrapping_add(0x268u32);
                let v = ecx; esp = esp.wrapping_sub(4); m.set_u32(esp, v);
                let v = 0x0u32; esp = esp.wrapping_sub(4); m.set_u32(esp, v);
                eax = o.find_node(m, m.u32(esp), m.u32(esp + 4));
                let (a, b) = (esp, 0x8u32); esp = a.wrapping_add(b); zf = a.wrapping_add(b) == 0;
                let r = eax & eax; cf = false; of = false; zf = r == 0; sf = (r as i32) < 0;
                if zf { pc = 0x5892be; continue; }
                let v = 0x67d9e8u32; esp = esp.wrapping_sub(4); m.set_u32(esp, v);
                let v = eax; esp = esp.wrapping_sub(4); m.set_u32(esp, v);
                eax = o.find_node(m, m.u32(esp), m.u32(esp + 4));
                let v = 0x0u32; esp = esp.wrapping_sub(4); m.set_u32(esp, v);
                let v = eax; esp = esp.wrapping_sub(4); m.set_u32(esp, v);
                o.node_set_case(m, m.u32(esp), m.u32(esp + 4));
                let (a, b) = (esp, 0x10u32); esp = a.wrapping_add(b); zf = a.wrapping_add(b) == 0;
                pc = 0x5892be;
            }
            0x5892be => {
                esi = m.u32(esp.wrapping_add(0x9cu32));
                edx = esp.wrapping_add(0x238u32);
                let v = edx; esp = esp.wrapping_sub(4); m.set_u32(esp, v);
                let v = 0x0u32; esp = esp.wrapping_sub(4); m.set_u32(esp, v);
                let v = esi; esp = esp.wrapping_sub(4); m.set_u32(esp, v);
                o.node_set_xform(m, m.u32(esp), m.u32(esp + 4), m.u32(esp + 8));
                ecx = m.u32(esi.wrapping_add(0xcu32));
                let (a, b) = (esp, 0xcu32); esp = a.wrapping_add(b); zf = a.wrapping_add(b) == 0;
                eax = esp.wrapping_add(0x208u32);
                let v = eax; esp = esp.wrapping_sub(4); m.set_u32(esp, v);
                let v = ecx; esp = esp.wrapping_sub(4); m.set_u32(esp, v);
                ecx = ebp;
                let a0 = m.u32(esp); let a1 = m.u32(esp + 4); esp = esp.wrapping_add(8); o.notify_586b40(m, ecx, a0, a1);
                eax = m.u32(esi.wrapping_add(0xcu32));
                edx = esp.wrapping_add(0x238u32);
                let v = edx; esp = esp.wrapping_sub(4); m.set_u32(esp, v);
                let v = eax; esp = esp.wrapping_sub(4); m.set_u32(esp, v);
                ecx = ebp;
                let a0 = m.u32(esp); let a1 = m.u32(esp + 4); esp = esp.wrapping_add(8); o.notify_586b40(m, ecx, a0, a1);
                eax = ebx;
                let v = m.u32(esp); esp = esp.wrapping_add(4); edi = v;
                let v = m.u32(esp); esp = esp.wrapping_add(4); esi = v;
                let v = m.u32(esp); esp = esp.wrapping_add(4); ebp = v;
                let v = m.u32(esp); esp = esp.wrapping_add(4); ebx = v;
                let (a, b) = (esp, 0x4a4u32); esp = a.wrapping_add(b); zf = a.wrapping_add(b) == 0;
                return eax;
            }
            0x58930b => {
                esi = ebp.wrapping_add(0x1a0u32);
                ecx = esi;
                edx = m.u32(ecx);
                m.set_u32(esp.wrapping_add(0x48u32), edx);
                edx = ebp.wrapping_add(0x3d0u32);
                eax = m.u32(ecx.wrapping_add(4u32));
                let v = edx; esp = esp.wrapping_sub(4); m.set_u32(esp, v);
                m.set_u32(esp.wrapping_add(0x50u32), eax);
                eax = ebp.wrapping_add(0x3c4u32);
                ecx = m.u32(ecx.wrapping_add(8u32));
                let v = eax; esp = esp.wrapping_sub(4); m.set_u32(esp, v);
                let v = ebp; esp = esp.wrapping_sub(4); m.set_u32(esp, v);
                m.set_u32(esp.wrapping_add(0x5cu32), ecx);
                contact_response(m, m.u32(esp), m.u32(esp + 4), m.u32(esp + 8), &mut Resp(o));
                ecx = m.u32(ebp.wrapping_add(0x18cu32));
                let (a, b) = (esp, 0xcu32); esp = a.wrapping_add(b); zf = a.wrapping_add(b) == 0;
                edx = esp.wrapping_add(0x48u32);
                eax = esp.wrapping_add(0x29cu32);
                let v = ecx; esp = esp.wrapping_sub(4); m.set_u32(esp, v);
                let v = esi; esp = esp.wrapping_sub(4); m.set_u32(esp, v);
                let v = edx; esp = esp.wrapping_sub(4); m.set_u32(esp, v);
                let v = eax; esp = esp.wrapping_sub(4); m.set_u32(esp, v);
                let d = m.u32(esp); let a = m.u32(esp + 4); let b = m.u32(esp + 8); vec_sub(m, d, a, b); eax = d;
                let (a, b) = (esp, 0xcu32); esp = a.wrapping_add(b); zf = a.wrapping_add(b) == 0;
                ecx = esp.wrapping_add(0x14u32);
                let v = eax; esp = esp.wrapping_sub(4); m.set_u32(esp, v);
                let v = ecx; esp = esp.wrapping_sub(4); m.set_u32(esp, v);
                let d = m.u32(esp); let a = m.u32(esp + 4); let s = m.f32(esp + 8); vec_scale(m, d, a, s); eax = d;
                edx = m.u32(ebp.wrapping_add(0x4bcu32));
                let v = 0x0u32; esp = esp.wrapping_sub(4); m.set_u32(esp, v);
                eax = esp.wrapping_add(0x20u32);
                let v = edx; esp = esp.wrapping_sub(4); m.set_u32(esp, v);
                let v = eax; esp = esp.wrapping_sub(4); m.set_u32(esp, v);
                o.trigger_5c82f0(m, m.u32(esp), m.u32(esp + 4), m.u32(esp + 8));
                let (a, b) = (esp, 0x18u32); esp = a.wrapping_add(b); zf = a.wrapping_add(b) == 0;
                pc = 0x58937c;
            }
            0x58937c => {
                let v = m.u32(esp); esp = esp.wrapping_add(4); edi = v;
                let v = m.u32(esp); esp = esp.wrapping_add(4); esi = v;
                let v = m.u32(esp); esp = esp.wrapping_add(4); ebp = v;
                let r = eax ^ eax; eax = r; cf = false; of = false; zf = r == 0; sf = (r as i32) < 0;
                let v = m.u32(esp); esp = esp.wrapping_add(4); ebx = v;
                let (a, b) = (esp, 0x4a4u32); esp = a.wrapping_add(b); zf = a.wrapping_add(b) == 0;
                return eax;
            }
            _ => unreachable!("bad pc 0x{pc:x}"),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn unhex(s: &str) -> Vec<u8> {
        (0..s.len() / 2).map(|i| u8::from_str_radix(&s[2 * i..2 * i + 2], 16).unwrap()).collect()
    }
    fn hx(m: &Mem, a: u32, n: usize) -> String {
        m.read(a, n).iter().map(|b| format!("{b:02x}")).collect()
    }
    fn cstr(m: &Mem, a: u32) -> String {
        if a == 0 { return String::new(); }
        let b = m.read(a, 64);
        let end = b.iter().position(|&x| x == 0).unwrap_or(b.len());
        b[..end].iter().map(|x| format!("{x:02x}")).collect()
    }

    const THIS: u32 = 0x2a010000;
    const NODE3: u32 = 0x2a015400;
    const NODE4: u32 = 0x2a015600;
    const REG_OBJ: u32 = 0x2a017000;

    struct Ow {
        r4d8a20: u32,
        finds: Vec<u32>,
        find_i: usize,
        mat_get: Vec<u8>,
        mat_wld: Vec<u8>,
        room: u32,
        ray_hit: u32,
        ray_out: Vec<u8>,
        ev: Vec<String>,
    }
    impl ItemVirtuals for Ow {
        fn virt(&mut self, m: &mut Mem, _this: u32, slot: u32, args: &[u32]) {
            let nm = if slot == 0x90 { "v90" } else { "v94" };
            self.ev.push(format!("{nm}|{}|{:x}", hx(m, args[0], 12), args[1]));
        }
    }
    impl ContactSolveLog for Ow {
        fn format(&mut self, _m: &mut Mem, _a2: u32, _a24: u32, _a28: u32) {}
        fn log(&mut self, _text: u32) {
            self.ev.push("log".to_string());
        }
    }
    impl AnimHitOwner for Ow {
        fn lookup_4d8a20(&mut self, _m: &mut Mem, key: u32) -> u32 {
            self.ev.push(format!("4d8a20|{key:x}"));
            self.r4d8a20
        }
        fn find_node(&mut self, m: &mut Mem, root: u32, name: u32) -> u32 {
            self.ev.push(format!("find|{root:x}|{}", cstr(m, name)));
            let i = self.find_i;
            self.find_i += 1;
            self.finds.get(i).copied().unwrap_or(0)
        }
        fn node_set_xform(&mut self, m: &mut Mem, node: u32, mode: u32, mat: u32) {
            self.ev.push(format!("setx|{node:x}|{mode:x}|{}", hx(m, mat, 48)));
        }
        fn node_world_xform(&mut self, m: &mut Mem, node: u32, out: u32) {
            self.ev.push(format!("wldx|{node:x}"));
            m.write(out, &self.mat_wld);
        }
        fn node_get_xform(&mut self, m: &mut Mem, node: u32, out: u32) {
            self.ev.push(format!("getx|{node:x}"));
            m.write(out, &self.mat_get);
        }
        fn node_set_case(&mut self, _m: &mut Mem, node: u32, val: u32) {
            self.ev.push(format!("case|{node:x}|{val:x}"));
        }
        fn room(&mut self, m: &mut Mem, a: u32, b: u32, c: u32) -> u32 {
            self.ev.push(format!("room|{a:x}|{}|{}", hx(m, b, 12), hx(m, c, 12)));
            self.room
        }
        fn ray_cast(&mut self, m: &mut Mem, room: u32, p0: u32, p1: u32, out: u32) -> u32 {
            self.ev.push(format!("ray|{room:x}|{}|{}", hx(m, p0, 12), hx(m, p1, 12)));
            if self.ray_hit != 0 {
                m.write(out, &self.ray_out);
            }
            self.ray_hit
        }
        fn notify_586b40(&mut self, m: &mut Mem, this: u32, name: u32, mat: u32) {
            self.ev.push(format!("586b40|{this:x}|{}|{}", cstr(m, name), hx(m, mat, 48)));
        }
        fn trigger_5c82f0(&mut self, m: &mut Mem, pos: u32, node: u32, extra: u32) {
            self.ev.push(format!("5c82f0|{}|{node:x}|{extra:x}", hx(m, pos, 12)));
        }
    }

    #[test]
    fn native_item_anim_hit() {
        let mut n = 0;
        for (c, line) in include_str!("../../../tools/emu/golden_item_8090.tsv").lines().enumerate() {
            let v: Vec<&str> = line.split('\t').collect();
            let mut m = Mem::new();
            let id: [f32; 12] = [1.0, 0.0, 0.0, 0.0, 1.0, 0.0, 0.0, 0.0, 1.0, 0.0, 0.0, 0.0];
            for (i, x) in id.iter().enumerate() { m.set_f32(0x7025f0 + 4 * i as u32, *x); }
            for (a, vec) in [(0x702620, [0.0f32, 1.0, 0.0]), (0x702630, [0.0, 0.0, 1.0]), (0x702640, [1.0, 0.0, 0.0]), (0x702650, [0.0, 0.0, 0.0])] {
                for (i, x) in vec.iter().enumerate() { m.set_f32(a + 4 * i as u32, *x); }
            }
            for it in v[0].split(',').filter(|s| !s.is_empty()) {
                let (o, x) = it.split_once(':').unwrap();
                m.write(u32::from_str_radix(o, 16).unwrap(), &unhex(x));
            }
            let cfg: Vec<&str> = v[1].split('|').collect();
            let mut ow = Ow {
                r4d8a20: u32::from_str_radix(cfg[0], 16).unwrap(),
                finds: cfg[1].split(',').map(|s| u32::from_str_radix(s, 16).unwrap()).collect(),
                find_i: 0,
                mat_get: unhex(cfg[2]),
                mat_wld: unhex(cfg[3]),
                room: u32::from_str_radix(cfg[4], 16).unwrap(),
                ray_hit: u32::from_str_radix(cfg[5], 16).unwrap(),
                ray_out: unhex(cfg[6]),
                ev: vec![],
            };
            let t0 = m.read(THIS, 0x1000);
            let ret = moving_item_anim_hit(&mut m, THIS, &mut ow);
            let got_meta = format!("{:x},{:x},{:x},{:x},{:x},{:x}", ret, m.u32(NODE3 + 0x88), m.u32(NODE4 + 0x88), m.u32(NODE3 + 0x28), m.u32(NODE4 + 0x28), m.u32(REG_OBJ + 0x128));
            assert_eq!(got_meta, v[2], "case {c}: meta");
            let t1 = m.read(THIS, 0x1000);
            let diff = (0..t0.len())
                .step_by(4)
                .filter(|&i| t0[i..i + 4] != t1[i..i + 4])
                .map(|i| format!("{:x}:{}", i, t1[i..i + 4].iter().map(|x| format!("{x:02x}")).collect::<String>()))
                .collect::<Vec<_>>()
                .join(",");
            assert_eq!(diff, v[3], "case {c}: this");
            assert_eq!(ow.ev.join(";"), v[4], "case {c}: events");
            n += 1;
        }
        assert_eq!(n, 600);
    }
}
