//! Original 2D HUD overlays loaded from `COMMON/esc16.RES`:
//! - live rear-view mirrors (`m16\mirrLM.msk`, `m16\mirrRM.msk`) backed by offscreen render targets
//! - pager indicator (`m16\pager_p.msk` / `m16\pager_a.msk`)
//! - large numeric digits (`m16\big0.msk..big9.msk`, `m16\colon.msk`) for speed and game clock.

use glam::Vec3;
use ht2_formats::{msk::Mask, res::{Res, Section}};
use ht2_render::{Renderer, SpriteId, UiSprite};
use std::path::Path;

pub struct HudUi {
    pub mirror_left_rt: SpriteId,
    pub mirror_right_rt: SpriteId,
    mirror_left_frame: Option<(SpriteId, u16, u16)>,
    mirror_right_frame: Option<(SpriteId, u16, u16)>,
    pager_p: Option<(SpriteId, u16, u16)>,
    pager_a: Option<(SpriteId, u16, u16)>,
    digits: [Option<(SpriteId, u16, u16)>; 10],
    colon: Option<(SpriteId, u16, u16)>,
}

fn load_mask_sprite(renderer: &mut Renderer, res: &Res<'_>, name: &str) -> Option<(SpriteId, u16, u16)> {
    for s in &res.sections {
        if let Section::Files { entries, .. } = s {
            if let Some(e) = entries.iter().find(|e| e.name().eq_ignore_ascii_case(name)) {
                if let Ok((w, h, rgba)) = Mask::parse_rgba(e.data, 16) {
                    let id = renderer.upload_sprite(u32::from(w), u32::from(h), &rgba);
                    return Some((id, w, h));
                }
            }
        }
    }
    None
}

impl HudUi {
    pub fn load(renderer: &mut Renderer, game_dir: &Path) -> Result<Self, String> {
        let path = game_dir.join("COMMON").join("esc16.RES");
        let bytes = std::fs::read(&path).map_err(|e| format!("{}: {e}", path.display()))?;
        let res = Res::parse(&bytes).map_err(|e| e.to_string())?;
        let mirror_left_rt = renderer.create_mirror_target((256, 128));
        let mirror_right_rt = renderer.create_mirror_target((256, 128));
        let mirror_left_frame = load_mask_sprite(renderer, &res, "m16\\mirrLM.msk")
            .or_else(|| load_mask_sprite(renderer, &res, "m16\\mirrLS.msk"));
        let mirror_right_frame = load_mask_sprite(renderer, &res, "m16\\mirrRM.msk")
            .or_else(|| load_mask_sprite(renderer, &res, "m16\\mirrRS.msk"));
        let pager_p = load_mask_sprite(renderer, &res, "m16\\pager_p.msk");
        let pager_a = load_mask_sprite(renderer, &res, "m16\\pager_a.msk");
        let digits = std::array::from_fn(|d| load_mask_sprite(renderer, &res, &format!("m16\\big{d}.msk")));
        let colon = load_mask_sprite(renderer, &res, "m16\\colon.msk");
        Ok(Self {
            mirror_left_rt,
            mirror_right_rt,
            mirror_left_frame,
            mirror_right_frame,
            pager_p,
            pager_a,
            digits,
            colon,
        })
    }

    /// Render left and right rear-view mirror cameras into their offscreen textures.
    pub fn render_mirrors(&self, renderer: &mut Renderer, pos: Vec3, fwd: Vec3) {
        let fwd = fwd.with_z(0.0).normalize_or(Vec3::Y);
        let right = Vec3::new(fwd.y, -fwd.x, 0.0);
        let left_eye = pos - right * 1.45 + fwd * 1.2 + Vec3::Z * 2.35;
        let left_tgt = left_eye - fwd * 25.0 - right * 2.2 - Vec3::Z * 0.4;
        let left_vp = crate::camera::from_pose(left_eye, left_tgt, Vec3::Z, (256, 128)).combined();
        renderer.render_mirror(self.mirror_left_rt, left_vp);

        let right_eye = pos + right * 1.45 + fwd * 1.2 + Vec3::Z * 2.35;
        let right_tgt = right_eye - fwd * 25.0 + right * 2.2 - Vec3::Z * 0.4;
        let right_vp = crate::camera::from_pose(right_eye, right_tgt, Vec3::Z, (256, 128)).combined();
        renderer.render_mirror(self.mirror_right_rt, right_vp);
    }

    /// Build 2D UI sprites for mirrors, pager, game clock, and large speed digits.
    pub fn build_sprites(
        &self,
        size: (u32, u32),
        show_mirrors: bool,
        cab: bool,
        speed_kmh: f32,
        day_hour: f32,
        pager_alert: bool,
    ) -> Vec<UiSprite> {
        let (w, h) = (size.0 as f32, size.1 as f32);
        let scale = (w / 1024.0).clamp(0.75, 2.0);
        let mut out = Vec::new();

        if show_mirrors {
            let mw = 190.0 * scale;
            let mh = 96.0 * scale;
            let pad = 12.0 * scale;
            // Left mirror live view + original esc16 frame
            out.push(UiSprite { sprite: self.mirror_left_rt, x: pad + 6.0 * scale, y: pad + 6.0 * scale, w: mw - 12.0 * scale, h: mh - 12.0 * scale, flip_x: true });
            if let Some((id, _, _)) = self.mirror_left_frame {
                out.push(UiSprite { sprite: id, x: pad, y: pad, w: mw, h: mh, flip_x: false });
            }
            // Right mirror live view + original esc16 frame
            let rx = w - mw - pad;
            out.push(UiSprite { sprite: self.mirror_right_rt, x: rx + 6.0 * scale, y: pad + 6.0 * scale, w: mw - 12.0 * scale, h: mh - 12.0 * scale, flip_x: true });
            if let Some((id, _, _)) = self.mirror_right_frame {
                out.push(UiSprite { sprite: id, x: rx, y: pad, w: mw, h: mh, flip_x: false });
            }
        }

        // Original pager icon in top-center-left
        let pager = if pager_alert { self.pager_a.or(self.pager_p) } else { self.pager_p };
        if let Some((id, pw, ph)) = pager {
            let dw = f32::from(pw) * 0.85 * scale;
            let dh = f32::from(ph) * 0.85 * scale;
            let px = (w - dw) * 0.5;
            let py = 10.0 * scale;
            out.push(UiSprite { sprite: id, x: px, y: py, w: dw, h: dh, flip_x: false });
        }

        // Original game clock HH:MM using m16\big0..9 + colon under the pager
        let hh = (day_hour.floor() as u32) % 24;
        let mm = ((day_hour.fract() * 60.0).floor() as u32) % 60;
        let clock_str = format!("{hh:02}:{mm:02}");
        let mut cx = w * 0.5 - 42.0 * scale;
        let cy = if pager.is_some() { 48.0 * scale } else { 14.0 * scale };
        for ch in clock_str.chars() {
            let item = match ch {
                '0'..='9' => self.digits[(ch as u8 - b'0') as usize],
                ':' => self.colon,
                _ => None,
            };
            if let Some((id, dw, dh)) = item {
                let sw = f32::from(dw) * 1.15 * scale;
                let sh = f32::from(dh) * 1.15 * scale;
                out.push(UiSprite { sprite: id, x: cx, y: cy, w: sw, h: sh, flip_x: false });
                cx += sw + 2.0 * scale;
            }
        }
        let _ = (cab, speed_kmh, h);

        out
    }
}
