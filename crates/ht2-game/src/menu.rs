//! End-menu backgrounds and company-rating text from the user's game data.
//! Buttons and multiplayer outcomes still require porting.
use std::path::Path;

pub const MODE_MAIN: u32 = 100;
pub const MODE_PAUSE: u32 = 101;
pub const MODE_ORDERS: u32 = 102;
pub const MODE_DEALER: u32 = 103;
pub const MODE_DRIVER: u32 = 104;
pub const MODE_CONTROLS: u32 = 105;
pub const MODE_EXIT: u32 = 106;
pub const MODE_MAP: u32 = 107;
pub const MODE_LOADING: u32 = 108;

/// Truck dealership catalogue: `(model_prefix, display_name, esc16_preview_mask, price)`.
pub const DEALER_OFFERS: [(&str, &str, &str, f64); 5] = [
    ("Kamaz", "KAMAZ 54115  $28000", "m16\\Kamaz1.msk", 28000.0),
    ("Daf", "DAF 95XF     $45000", "m16\\Daf1.msk", 45000.0),
    ("Scania", "SCANIA R124  $52000", "m16\\Scania1.msk", 52000.0),
    ("Freightliner", "FREIGHTLINER $68000", "m16\\Freightliner1.msk", 68000.0),
    ("BmwM5", "BMW M5       $35000", "m16\\BmwM51.msk", 35000.0),
];

#[derive(Default)]
pub struct Buttons {
    pub cursor: Option<(i32,i32)>,
    pub captured: Option<usize>,
    pub bits: [u32;8],
    pub selected: usize,
    /// Routed actions awaiting their original menu transition implementation.
    pub action: Option<u32>,
}
impl Buttons {
    fn ids_for(mode: u32, len: usize) -> &'static [u32] {
        match mode {
            MODE_PAUSE => &[0xac, 0x110, 0x111, 0xa8, 0xa3, 0xa4],
            MODE_MAIN => &[0xac, 0xa8, 0x130, 0xac, 0x131, 0xac, 0xac, 0x132],
            MODE_ORDERS => &[0x100, 0x101, 0x102, 0x103, 0x104, 0xac],
            MODE_DEALER => &[0x120, 0x121, 0x122, 0x123, 0x124, 0xac],
            MODE_DRIVER => &[0x111, 0xa3],
            MODE_CONTROLS => &[0xa3],
            MODE_EXIT => &[0xa4, 0xa3],
            MODE_MAP => &[0xac],
            _ if len == 3 => &[0xa8, 0xac, 0xa3],
            _ => &[0xa8, 0xa3],
        }
    }
    pub fn event(&mut self, mode: u32, rects: &[(i32,i32,i32,i32)], message: u32) {
        let inside = |i: usize| self.cursor.is_some_and(|(x,y)| {
            let r = rects[i]; x >= r.0 && y >= r.1 && x <= r.2 && y <= r.3
        });
        let target = self.captured.or_else(|| (0..rects.len()).find(|&i| inside(i)));
        if let Some(i) = target {
            let hit = inside(i);
            if hit { self.selected = i; }
            if message == 0x200 { button_move(&mut self.bits[i],self.captured == Some(i),hit); }
            else {
                let ids = Self::ids_for(mode, rects.len());
                let id = ids[i.min(ids.len() - 1)];
                let routed = button_mouse(id,false,&mut self.bits[i],message,hit);
                if message == 0x201 { self.captured = Some(i); }
                if message == 0x202 {
                    if self.captured == Some(i) && routed & 0xe000 == 0x8000 { self.action = Some(id); }
                    self.captured = None;
                }
            }
        }
    }
    /// Keyboard navigation: -1 up, 1 down, 0 activate, 2 escape.
    pub fn key(&mut self, mode: u32, count: usize, dir: i32) {
        if count == 0 { return; }
        match dir {
            -1 => self.selected = if self.selected == 0 { count - 1 } else { self.selected - 1 },
            1 => self.selected = (self.selected + 1) % count,
            0 => {
                let ids = Self::ids_for(mode, count);
                self.action = Some(ids[self.selected.min(ids.len() - 1)]);
            }
            2 if mode == MODE_PAUSE || mode == MODE_ORDERS || mode == MODE_DEALER || mode == MODE_MAP => self.action = Some(0xac),
            2 if mode == MODE_DRIVER || mode == MODE_CONTROLS || mode == MODE_EXIT => self.action = Some(0xa3),
            _ => {}
        }
    }
}

/// Original 800x600 button placements around the Hard Truck 2 logo in `m\back_main.txr`.
const MAIN_MASK_BUTTONS: [(&str, i32, i32); 8] = [
    ("m\\singl", 68, 52),
    ("m\\multi", 26, 186),
    ("m\\chang", 26, 322),
    ("m\\recor", 68, 456),
    ("m\\contr", 608, 52),
    ("m\\graph", 648, 186),
    ("m\\demo", 648, 322),
    ("m\\exit", 608, 456),
];

pub fn button_rects(game: &Path, mode: u32, family: u32, size: (u32,u32)) -> Result<Vec<(i32,i32,i32,i32)>,String> {
    if mode == MODE_MAIN {
        let sx = size.0 as f32 / 800.0;
        let sy = size.1 as f32 / 600.0;
        return Ok(MAIN_MASK_BUTTONS
            .iter()
            .map(|&(_, x, y)| {
                let x0 = (x as f32 * sx) as i32;
                let y0 = (y as f32 * sy) as i32;
                let x1 = ((x + 125) as f32 * sx) as i32;
                let y1 = ((y + 125) as f32 * sy) as i32;
                (x0, y0, x1, y1)
            })
            .collect());
    }
    if mode == MODE_DRIVER || mode == MODE_CONTROLS || mode == MODE_EXIT || mode == MODE_MAP {
        let count = match mode { MODE_DRIVER | MODE_EXIT => 2usize, _ => 1usize };
        let cx = size.0 as i32 / 2;
        let y = size.1 as i32 - 84;
        if count == 2 {
            return Ok(vec![(cx - 220, y, cx - 20, y + 36), (cx + 20, y, cx + 220, y + 36)]);
        }
        return Ok(vec![(cx - 120, y, cx + 120, y + 36)]);
    }
    if mode == MODE_PAUSE || mode == MODE_ORDERS || mode == MODE_DEALER {
        let count = 6usize;
        let half_w = if mode == MODE_ORDERS || mode == MODE_DEALER { 270 } else { 170 };
        let cx = size.0 as i32 / 2;
        let top = size.1 as i32 / 2 - (count as i32 * 44) / 2 + 20;
        return Ok((0..count).map(|i| {
            let y = top + i as i32 * 48;
            (cx - half_w, y, cx + half_w, y + 34)
        }).collect());
    }
    let t = background(game,mode,family)?;
    let offset = ((t.width as i32-size.0 as i32)/2,(t.height as i32-size.1 as i32)/2);
    let names: &[&str] = if mode == 2 { &["ow_rest","ow_cont","ow_main"] } else { &["o_rest","o_main"] };
    let sizes: Vec<_> = names.iter().map(|n| {
        let b = resource(game,family,&format!("m_{family}\\{n}_a.txr"))?;
        let t = ht2_formats::txr::decode(&b).map_err(|e|e.to_string())?;
        Ok((t.width as i32-1,t.height as i32-1))
    }).collect::<Result<_,String>>()?;
    let widths: Vec<_> = sizes.iter().map(|p|p.0).collect();
    Ok(button_positions(&widths,mode==2).iter().zip(sizes).map(|(x,(w,h))| {
        let (x,y)=(589-offset.0+x,687-offset.1);(x,y,x+w,y+h)
    }).collect())
}

/// Mouse-message branch of the original button (`0x5bfa80`). `inside` comes
/// from the widget's hit test; the returned word is the original routed message.
pub fn button_mouse(id: u32, disabled: bool, bits: &mut u32, message: u32,
    inside: bool) -> u32 {
    match message {
        0x201 => {
            if disabled { return message; }
            *bits |= 2;
            id | 0xc000
        }
        0x202 => {
            if disabled { return message; }
            if inside { *bits &= !2; id | 0x8000 } else { id | 0xa000 }
        }
        _ => message,
    }
}

/// Captured mouse movement (`0x5bfb30`); ordinary hover only returns a hit.
pub fn button_move(bits: &mut u32, captured: bool, inside: bool) -> bool {
    if captured {
        if inside { *bits |= 2; } else { *bits &= !2; }
        true
    } else { inside }
}

/// `0x51ef...` builds groups by prepending children; `0x5bdee0` lays them out.
pub fn button_positions(widths: &[i32], winning: bool) -> Vec<i32> {
    let gap = if winning { 0x91 } else { 0x122 } - widths[0];
    let mut x = 0;
    widths.iter().map(|&w| { let at = x; x += w + gap; at }).collect()
}

fn compose_buttons(game: &Path, mode: u32, family: u32, size: (u32,u32),
    offset: (i32,i32), rgba: &mut [u8], input: Option<&Buttons>) -> Result<(), String> {
    let names: &[&str] = if mode == 2 { &["ow_rest", "ow_cont", "ow_main"] }
        else { &["o_rest", "o_main"] };
    let textures: Vec<_> = names.iter().map(|name| {
        let data = resource(game, family, &format!("m_{family}\\{name}_a.txr"))?;
        ht2_formats::txr::decode(&data).map_err(|e| e.to_string())
    }).collect::<Result<_,String>>()?;
    let widths: Vec<_> = textures.iter().map(|t| t.width as i32 - 1).collect();
    for (i,(base, x)) in textures.iter().zip(button_positions(&widths, mode == 2)).enumerate() {
        let pressed = input.is_some_and(|b|b.bits[i]&2!=0);
        let alternate = if pressed {
            Some(ht2_formats::txr::decode(&resource(game,family,&format!("m_{family}\\{}_ap.txr",names[i]))?).map_err(|e|e.to_string())?)
        } else { None };
        let t = alternate.as_ref().unwrap_or(base);
        let (x,y) = (0x24d - offset.0 + x, 0x2af - offset.1);
        for dy in 0..t.height as i32 {
            for dx in 0..t.width as i32 {
                let (px,py) = (x+dx,y+dy);
                if px < 0 || py < 0 || px >= size.0 as i32 || py >= size.1 as i32 { continue; }
                let src = (dy as usize * t.width as usize + dx as usize)*4;
                let dst = (py as usize * size.0 as usize + px as usize)*4;
                rgba[dst..dst+4].copy_from_slice(&t.rgba[src..src+4]);
            }
        }
    }
    Ok(())
}

/// Original `0x574310`: at most 60 eligible companies, descending share, with
/// the human first on ties. Reserve the final visible row for the human if needed.
pub fn rating_rows(players: &[(u32, u32, f64)], human: usize, limit: usize) -> Vec<usize> {
    let mut order: Vec<usize> = players.iter().enumerate()
        .filter(|(_, p)| matches!(p.0, 1 | 2) && p.1 & 0x800 == 0)
        .take(60).map(|(i, _)| i).collect();
    if order.len() > 1 {
        loop {
            let mut changed = false;
            for i in 1..order.len() {
                let (a, b) = (players[order[i - 1]], players[order[i]]);
                if a.2 < b.2 || (a.2 == b.2 && b.0 == 1) {
                    order.swap(i - 1, i);
                    changed = true;
                }
            }
            if !changed { break; }
        }
    }
    let mut rows = Vec::new();
    let mut seen_human = false;
    for &i in &order {
        if rows.len() >= limit { break; }
        rows.push(i);
        seen_human |= players[i].0 == 1;
        if limit >= 2 && rows.len() == limit - 1 && !seen_human { break; }
    }
    if !seen_human { rows.push(human); }
    rows
}

/// A byte-string draw request from `0x574190`; font is the menu FON and color
/// is palette entry 6. Palette conversion and company logos belong to composition.
#[derive(Debug, PartialEq)]
pub struct RatingText {
    pub origin: (i32, i32),
    pub limit: Option<i32>,
    pub bytes: Vec<u8>,
}

/// Text columns of one company-rating row. The caller supplies the original
/// byte-encoded name; the share and fleet are `getPlayerData` +0x68/+0x70.
pub fn rating_text(origin: (i32, i32), name: &[u8], share: f64, members: i32,
    fleet: f64) -> [RatingText; 4] {
    let (x, y) = origin;
    let percentage = (share * 100.0).trunc() as i32;
    [
        RatingText { origin: (x.wrapping_add(0x2d), y.wrapping_add(0x17)), limit: Some(0x46), bytes: name.to_vec() },
        RatingText { origin: (x.wrapping_add(0x87), y.wrapping_add(0x17)), limit: None, bytes: format!("{percentage}%").into_bytes() },
        RatingText { origin: (x.wrapping_add(0xdc), y.wrapping_add(0x17)), limit: None, bytes: members.to_string().into_bytes() },
        RatingText { origin: (x.wrapping_add(0x10e), y.wrapping_add(0x17)), limit: None, bytes: format!("{fleet:4.1}").into_bytes() },
    ]
}

/// `0x51f380`, resources initialized by the end-screen constructor in `0x51f...`.
pub fn background_name(mode: u32, family: u32) -> Result<String, String> {
    let name = match mode { 0 => "BackLoose2", 1 => "BackLoose1", 2 => "BackWin", 5 => "BackLoose5", _ => return Err(format!("menu mode {mode} background not ported")) };
    if family != 15 && family != 16 { return Err("unsupported menu texture family".into()); }
    Ok(format!("m_{family}\\{name}.txr"))
}
pub fn background(game: &Path, mode: u32, family: u32) -> Result<ht2_formats::txr::Texture, String> {
    let name = background_name(mode, family)?;
    ht2_formats::txr::decode(&resource(game, family, &name)?).map_err(|e| e.to_string())
}
fn resource(game: &Path, family: u32, name: &str) -> Result<Vec<u8>, String> {
    let path = game.join("COMMON").join(format!("esc{family}.RES"));
    let data = std::fs::read(&path).map_err(|e| format!("{}: {e}", path.display()))?;
    let archive = ht2_formats::res::Res::parse(&data).map_err(|e| e.to_string())?;
    for section in &archive.sections {
        if let ht2_formats::res::Section::Files { entries, .. } = section {
            if let Some(entry) = entries.iter().find(|e| e.name().eq_ignore_ascii_case(&name)) {
                return Ok(entry.data.to_vec());
            }
        }
    }
    Err(format!("menu resource missing: {name}"))
}

/// Centered backdrop and rating text, following the single-player branch of
/// `0x51f760`. Buttons and multiplayer outcomes are not yet composed.
#[allow(dead_code)]
pub fn screen(game: &Path, mode: u32, family: u32, size: (u32, u32),
    world: Option<&ht2_sim::world::World>) -> Result<Vec<u8>, String> {
    screen_input(game,mode,family,size,world,None)
}
fn load_res_entry(game: &Path, archive_rel: &str, name: &str) -> Result<Vec<u8>, String> {
    let path = game.join(archive_rel);
    let data = std::fs::read(&path).map_err(|e| format!("{}: {e}", path.display()))?;
    let archive = ht2_formats::res::Res::parse(&data).map_err(|e| e.to_string())?;
    for section in &archive.sections {
        if let ht2_formats::res::Section::Files { entries, .. } = section {
            if let Some(entry) = entries.iter().find(|e| e.name().eq_ignore_ascii_case(name)) {
                return Ok(entry.data.to_vec());
            }
        }
    }
    Err(format!("menu resource missing: {name}"))
}

fn to_cp1251(s: &str) -> Vec<u8> {
    s.chars()
        .map(|c| {
            (0u16..=255)
                .find(|&b| ht2_formats::sdte::cp1251_to_string(&[b as u8]).starts_with(c))
                .unwrap_or(b'?' as u16) as u8
        })
        .collect()
}

fn blit_rgba_scaled(dst: &mut [u8], dst_size: (u32, u32), src: &[u8], src_size: (u16, u16), rect: (i32, i32, i32, i32)) {
    let (dw, dh) = (dst_size.0 as i32, dst_size.1 as i32);
    let (sw, sh) = (src_size.0 as usize, src_size.1 as usize);
    let rw = (rect.2 - rect.0).max(1);
    let rh = (rect.3 - rect.1).max(1);
    for y in rect.1.max(0)..rect.3.min(dh) {
        let sy = ((y - rect.1) as usize * sh) / rh as usize;
        for x in rect.0.max(0)..rect.2.min(dw) {
            let sx = ((x - rect.0) as usize * sw) / rw as usize;
            let si = (sy * sw + sx) * 4;
            if src[si + 3] == 0 {
                continue;
            }
            let di = (y as usize * dst_size.0 as usize + x as usize) * 4;
            dst[di..di + 4].copy_from_slice(&src[si..si + 4]);
        }
    }
}

fn draw_overlay_menu(game: &Path, mode: u32, size: (u32, u32), world: Option<&ht2_sim::world::World>, input: Option<&Buttons>) -> Result<Vec<u8>, String> {
    let (w, h) = size;
    if w == 0 || h == 0 || w > 8192 || h > 8192 {
        return Err("unsupported menu surface size".into());
    }
    let bg = ht2_formats::txr::decode(&load_res_entry(game, "LOAD.RES", "m\\back_main.txr")?).map_err(|e| e.to_string())?;
    let mut rgba = vec![0u8; w as usize * h as usize * 4];
    for y in 0..h as usize {
        let sy = (y * bg.height as usize) / h as usize;
        for x in 0..w as usize {
            let sx = (x * bg.width as usize) / w as usize;
            let src = (sy * bg.width as usize + sx) * 4;
            let dst = (y * w as usize + x) * 4;
            rgba[dst..dst + 4].copy_from_slice(&bg.rgba[src..src + 4]);
            if mode == MODE_PAUSE || mode == MODE_ORDERS || mode == MODE_DEALER {
                rgba[dst] = (rgba[dst] as u16 * 3 / 5) as u8;
                rgba[dst + 1] = (rgba[dst + 1] as u16 * 3 / 5) as u8;
                rgba[dst + 2] = (rgba[dst + 2] as u16 * 3 / 5) as u8;
            }
        }
    }
    let rects = button_rects(game, mode, 16, size)?;
    let selected = input.map_or(0, |b| b.selected);
    if mode == MODE_MAIN {
        for (i, (&(prefix, _, _), &rect)) in MAIN_MASK_BUTTONS.iter().zip(&rects).enumerate() {
            let pressed = input.is_some_and(|b| b.bits[i] & 2 != 0);
            let suffix = if pressed { "_ap.msk" } else if i == selected { "_a.msk" } else { "_p.msk" };
            let name = format!("{prefix}{suffix}");
            if let Ok(raw) = load_res_entry(game, "LOAD.RES", &name) {
                if let Ok((mw, mh, mrgba)) = ht2_formats::msk::Mask::parse_rgba(&raw, 16) {
                    blit_rgba_scaled(&mut rgba, size, &mrgba, (mw, mh), rect);
                }
            }
        }
        return Ok(rgba);
    }
    if mode == MODE_PAUSE {
        if let Ok(raw) = resource(game, 16, "m16\\pause.msk") {
            if let Ok((mw, mh, mrgba)) = ht2_formats::msk::Mask::parse_rgba(&raw, 16) {
                let bh = ((mh as f32) * (w as f32 / 1024.0)).round() as i32;
                let bw = w as i32;
                let by = (rects[0].1 - bh - 26).max(16);
                blit_rgba_scaled(&mut rgba, size, &mrgba, (mw, mh), (0, by, bw, by + bh));
            }
        }
    }
    let data = std::fs::read(game.join("MENU.FON")).map_err(|e| e.to_string())?;
    let font = ht2_formats::font::Font::parse(&data).map_err(|e| e.to_string())?;
    let title = match mode {
        MODE_PAUSE => "ПАУЗА",
        MODE_ORDERS => "БИРЖА ЗАКАЗОВ",
        MODE_DEALER => "АВТОСАЛОН",
        _ => "ГЛАВНОЕ МЕНЮ",
    };
    let mut labels: Vec<String> = match mode {
        MODE_PAUSE => vec!["ПРОДОЛЖИТЬ".into(), "СОХРАНИТЬ (F5)".into(), "ЗАГРУЗИТЬ (F9)".into(), "НАЧАТЬ СНАЧАЛА".into(), "ГЛАВНОЕ МЕНЮ".into(), "ВЫХОД".into()],
        MODE_DEALER => {
            let mut v: Vec<String> = DEALER_OFFERS.iter().map(|&(_, label, _, _)| label.to_string()).collect();
            v.push("НАЗАД".into());
            v
        }
        MODE_ORDERS => {
            let mut v = Vec::new();
            if let Some(world) = world {
                for (t, nodes) in world.town_slots.iter().enumerate() {
                    for slots in nodes {
                        let Some(ord) = slots[0].as_ref() else { continue };
                        let Some(to) = ord.to else { continue };
                        let merch = &world.merchandise[ord.merchandise];
                        if merch.flags & 4 != 0 { continue; }
                        let from_name = world.towns.get(t).map_or("?", |x| x.id.as_str());
                        let to_name = world.towns.get(to).map_or("?", |x| x.id.as_str());
                        v.push(format!("{from_name} -> {to_name} : {}", merch.name));
                        if v.len() >= 5 { break; }
                    }
                    if v.len() >= 5 { break; }
                }
            }
            while v.len() < 5 { v.push("---".into()); }
            v.push("НАЗАД".into());
            v
        }
        _ => vec!["НОВАЯ ИГРА".into(), "ПРОДОЛЖИТЬ".into(), "ВЫХОД".into()],
    };
    let draw_text = |rgba: &mut [u8], text: &str, cx: i32, y: i32, color: [u8; 4]| {
        let bytes = to_cp1251(text);
        let tw = font.text_width(&bytes, true) as i32;
        let mask = font.draw_mask((w as u16, h as u16), (cx - tw / 2, y), tw + 2, &bytes, true);
        for (px, m) in rgba.chunks_exact_mut(4).zip(mask) {
            if m != 0 {
                px.copy_from_slice(&color);
            }
        }
    };
    let cx = w as i32 / 2;
    let half_panel = if mode == MODE_ORDERS || mode == MODE_DEALER { 310 } else { 210 };
    let title_y = rects[0].1 - 54;
    let (px0, py0, px1, py1) = ((cx - half_panel).max(0) as usize, (title_y - 20).max(0) as usize, (cx + half_panel).min(w as i32) as usize, (rects.last().unwrap().3 + 22).min(h as i32) as usize);
    for y in py0..py1 {
        for x in px0..px1 {
            let d = (y * w as usize + x) * 4;
            let border = y == py0 || y + 1 == py1 || x == px0 || x + 1 == px1;
            if border {
                rgba[d..d + 4].copy_from_slice(&[220, 180, 70, 255]);
            } else {
                rgba[d] = rgba[d] / 3;
                rgba[d + 1] = rgba[d + 1] / 3;
                rgba[d + 2] = rgba[d + 2] / 3;
            }
        }
    }
    draw_text(&mut rgba, title, cx, title_y, [255, 215, 80, 255]);
    labels.truncate(rects.len());
    for (i, (label, &(x0, y0, x1, y1))) in labels.iter().zip(&rects).enumerate() {
        let active = i == selected;
        for y in (y0.max(0) as usize)..(y1.min(h as i32) as usize) {
            for x in (x0.max(0) as usize)..(x1.min(w as i32) as usize) {
                let d = (y * w as usize + x) * 4;
                if active {
                    rgba[d] = rgba[d].saturating_add(40);
                    rgba[d + 1] = rgba[d + 1].saturating_add(70);
                    rgba[d + 2] = rgba[d + 2].saturating_add(20);
                }
            }
        }
        let color = if active { [80, 255, 80, 255] } else { [235, 235, 235, 255] };
        draw_text(&mut rgba, label, cx, y0 + 10, color);
    }
    if mode == MODE_DEALER {
        let preview_idx = selected.min(DEALER_OFFERS.len() - 1);
        let mask_name = DEALER_OFFERS[preview_idx].2;
        if let Ok(raw) = resource(game, 16, mask_name) {
            if let Ok((mw, mh, mrgba)) = ht2_formats::msk::Mask::parse_rgba(&raw, 16) {
                let pw = i32::from(mw);
                let ph = i32::from(mh);
                let px0 = cx - pw / 2;
                let py0 = (py0 as i32 - ph - 12).max(12);
                blit_rgba_scaled(&mut rgba, size, &mrgba, (mw, mh), (px0, py0, px0 + pw, py0 + ph));
            }
        }
    }
    Ok(rgba)
}

fn draw_submenu(game: &Path, mode: u32, size: (u32, u32), input: Option<&Buttons>) -> Result<Vec<u8>, String> {
    let (w, h) = size;
    let bg_name = match mode {
        MODE_DRIVER => "d\\backDriv.txr",
        MODE_CONTROLS => "c\\backCtrl.txr",
        _ => "e\\backExit.txr",
    };
    let bg = ht2_formats::txr::decode(&load_res_entry(game, "LOAD.RES", bg_name)?).map_err(|e| e.to_string())?;
    let mut rgba = vec![0u8; w as usize * h as usize * 4];
    for y in 0..h as usize {
        let sy = (y * bg.height as usize) / h as usize;
        for x in 0..w as usize {
            let sx = (x * bg.width as usize) / w as usize;
            let src = (sy * bg.width as usize + sx) * 4;
            let dst = (y * w as usize + x) * 4;
            rgba[dst..dst + 4].copy_from_slice(&bg.rgba[src..src + 4]);
        }
    }
    let data = std::fs::read(game.join("MENU.FON")).map_err(|e| e.to_string())?;
    let font = ht2_formats::font::Font::parse(&data).map_err(|e| e.to_string())?;
    let draw_text = |rgba: &mut [u8], text: &str, cx: i32, y: i32, color: [u8; 4]| {
        let bytes = to_cp1251(text);
        let tw = font.text_width(&bytes, true) as i32;
        let mask = font.draw_mask((w as u16, h as u16), (cx - tw / 2, y), tw + 2, &bytes, true);
        for (px, m) in rgba.chunks_exact_mut(4).zip(mask) {
            if m != 0 {
                px.copy_from_slice(&color);
            }
        }
    };
    let cx = w as i32 / 2;
    let sx = w as f32 / 800.0;
    let sy = h as f32 / 600.0;
    match mode {
        MODE_DRIVER => {
            if let Ok(raw) = load_res_entry(game, "LOAD.RES", "d\\photo01.msk") {
                if let Ok((mw, mh, mrgba)) = ht2_formats::msk::Mask::parse_rgba(&raw, 16) {
                    let x0 = (110.0 * sx) as i32;
                    let y0 = (135.0 * sy) as i32;
                    blit_rgba_scaled(&mut rgba, size, &mrgba, (mw, mh), (x0, y0, x0 + (f32::from(mw) * sx) as i32, y0 + (f32::from(mh) * sy) as i32));
                }
            }
            if let Ok(raw) = load_res_entry(game, "LOAD.RES", "d\\logo1.msk") {
                if let Ok((mw, mh, mrgba)) = ht2_formats::msk::Mask::parse_rgba(&raw, 16) {
                    let x0 = (580.0 * sx) as i32;
                    let y0 = (145.0 * sy) as i32;
                    blit_rgba_scaled(&mut rgba, size, &mrgba, (mw, mh), (x0, y0, x0 + (f32::from(mw) * sx) as i32, y0 + (f32::from(mh) * sy) as i32));
                }
            }
            draw_text(&mut rgba, "ПРОФИЛЬ ВОДИТЕЛЯ", cx, (90.0 * sy) as i32, [255, 225, 130, 255]);
            let mut profiles = Vec::new();
            if let Ok(rd) = std::fs::read_dir(game) {
                for ent in rd.flatten() {
                    let p = ent.path();
                    if p.extension().is_some_and(|e| e.eq_ignore_ascii_case("pl1")) {
                        if let Some(stem) = p.file_stem().and_then(|s| s.to_str()) {
                            profiles.push(format!("{stem}.pl1"));
                        }
                    }
                }
            }
            if std::path::Path::new("openht2_quicksave.pl1").is_file() {
                profiles.push("openht2_quicksave.pl1 (QUICKSAVE)".into());
            }
            if profiles.is_empty() {
                profiles.push("ВОДИТЕЛЬ.pl1".into());
            }
            for (i, name) in profiles.iter().take(6).enumerate() {
                draw_text(&mut rgba, name, cx, (185.0 * sy) as i32 + i as i32 * 34, if i == 0 { [110, 255, 110, 255] } else { [230, 230, 230, 255] });
            }
        }
        MODE_CONTROLS => {
            draw_text(&mut rgba, "УПРАВЛЕНИЕ", cx, (78.0 * sy) as i32, [255, 225, 130, 255]);
            let lines = [
                "W / S  - ГАЗ И ТОРМОЗ",
                "A / D  - РУЛЬ ВЛЕВО / ВПРАВО",
                "C      - КАБИНА / ВНЕШНЯЯ КАМЕРА",
                "L      - ФАРЫ",
                "H      - КЛАКСОН",
                "M / TAB- МИНИ-КАРТА / КАРТА ОБЛАСТИ",
                "F1     - ЗЕРКАЛА ЗАДНЕГО ВИДА",
                "F2 / F3- БИРЖА ЗАКАЗОВ / СДАТЬ ГРУЗ",
                "F4 / F6- ЗАПРАВКА / РЕМОНТ",
                "F5 / F9- СОХРАНИТЬ / ЗАГРУЗИТЬ (.PL1)",
                "F7     - АВТОСАЛОН",
            ];
            for (i, line) in lines.iter().enumerate() {
                draw_text(&mut rgba, line, cx, (132.0 * sy) as i32 + i as i32 * 32, [235, 240, 235, 255]);
            }
        }
        _ => {
            draw_text(&mut rgba, "ВЫЙТИ ИЗ ИГРЫ?", cx, (240.0 * sy) as i32, [255, 225, 130, 255]);
        }
    }
    let rects = button_rects(game, mode, 16, size)?;
    let selected = input.map_or(0, |b| b.selected);
    let labels: &[&str] = match mode {
        MODE_DRIVER => &["ЗАГРУЗИТЬ", "НАЗАД"],
        MODE_EXIT => &["ДА", "НЕТ"],
        _ => &["НАЗАД"],
    };
    for (i, (&(x0, y0, x1, y1), &label)) in rects.iter().zip(labels).enumerate() {
        let active = i == selected;
        for y in y0.max(0) as usize..y1.min(h as i32) as usize {
            for x in x0.max(0) as usize..x1.min(w as i32) as usize {
                let d = (y * w as usize + x) * 4;
                rgba[d] = (rgba[d] as u16 / 2).min(255) as u8;
                rgba[d + 1] = (rgba[d + 1] as u16 / 2 + if active { 75 } else { 0 }).min(255) as u8;
                rgba[d + 2] = (rgba[d + 2] as u16 / 2).min(255) as u8;
            }
        }
        draw_text(&mut rgba, label, (x0 + x1) / 2, y0 + 11, if active { [90, 255, 90, 255] } else { [240, 240, 240, 255] });
    }
    Ok(rgba)
}

fn draw_world_map(game: &Path, size: (u32, u32), world: Option<&ht2_sim::world::World>, input: Option<&Buttons>) -> Result<Vec<u8>, String> {
    let (w, h) = size;
    let mut rgba = vec![0u8; w as usize * h as usize * 4];
    for px in rgba.chunks_exact_mut(4) {
        px.copy_from_slice(&[14, 22, 32, 255]);
    }
    let put_px = |rgba: &mut [u8], x: i32, y: i32, c: [u8; 4]| {
        if x >= 0 && y >= 0 && x < w as i32 && y < h as i32 {
            let i = (y as usize * w as usize + x as usize) * 4;
            rgba[i..i + 4].copy_from_slice(&c);
        }
    };
    let draw_line = |rgba: &mut [u8], x0: i32, y0: i32, x1: i32, y1: i32, c: [u8; 4]| {
        let steps = ((x1 - x0).abs().max((y1 - y0).abs())).max(1);
        for s in 0..=steps {
            let x = x0 + (x1 - x0) * s / steps;
            let y = y0 + (y1 - y0) * s / steps;
            put_px(rgba, x, y, c);
            put_px(rgba, x + 1, y, c);
        }
    };
    let draw_dot = |rgba: &mut [u8], cx: i32, cy: i32, r: i32, c: [u8; 4]| {
        for dy in -r..=r {
            for dx in -r..=r {
                if dx * dx + dy * dy <= r * r {
                    put_px(rgba, cx + dx, cy + dy, c);
                }
            }
        }
    };
    let data = std::fs::read(game.join("MENU.FON")).map_err(|e| e.to_string())?;
    let font = ht2_formats::font::Font::parse(&data).map_err(|e| e.to_string())?;
    let draw_text = |rgba: &mut [u8], text: &str, cx: i32, y: i32, color: [u8; 4]| {
        let bytes = to_cp1251(text);
        let tw = font.text_width(&bytes, true) as i32;
        let mask = font.draw_mask((w as u16, h as u16), (cx - tw / 2, y), tw + 2, &bytes, true);
        for (px, m) in rgba.chunks_exact_mut(4).zip(mask) {
            if m != 0 {
                px.copy_from_slice(&color);
            }
        }
    };
    // Gold border around map area
    let pad_x = 40i32;
    let pad_top = 64i32;
    let pad_bot = 104i32;
    let mw = (w as i32 - pad_x * 2).max(100);
    let mh = (h as i32 - pad_top - pad_bot).max(100);
    for x in pad_x..pad_x + mw {
        put_px(&mut rgba, x, pad_top, [210, 170, 75, 255]);
        put_px(&mut rgba, x, pad_top + mh, [210, 170, 75, 255]);
    }
    for y in pad_top..=pad_top + mh {
        put_px(&mut rgba, pad_x, y, [210, 170, 75, 255]);
        put_px(&mut rgba, pad_x + mw, y, [210, 170, 75, 255]);
    }
    draw_text(&mut rgba, "КАРТА ОБЛАСТИ (TAB)", w as i32 / 2, 22, [255, 225, 130, 255]);

    if let Some(world) = world {
        let (mut min_x, mut max_x) = (f64::MAX, f64::MIN);
        let (mut min_y, mut max_y) = (f64::MAX, f64::MIN);
        for n in &world.net.nodes {
            min_x = min_x.min(n.pos[0]);
            max_x = max_x.max(n.pos[0]);
            min_y = min_y.min(n.pos[1]);
            max_y = max_y.max(n.pos[1]);
        }
        let span_x = (max_x - min_x).max(1.0);
        let span_y = (max_y - min_y).max(1.0);
        let scale = ((mw - 32) as f64 / span_x).min((mh - 32) as f64 / span_y);
        let ox = pad_x + (mw - (span_x * scale) as i32) / 2;
        let oy = pad_top + (mh - (span_y * scale) as i32) / 2;
        let to_px = |wx: f64, wy: f64| -> (i32, i32) {
            (ox + ((wx - min_x) * scale) as i32, oy + ((max_y - wy) * scale) as i32)
        };
        // Draw all 984 roads of ENV
        for r in &world.net.roads {
            let (Some(a), Some(b)) = (world.net.nodes.get(r.start), world.net.nodes.get(r.end)) else { continue };
            let (x0, y0) = to_px(a.pos[0], a.pos[1]);
            let (x1, y1) = to_px(b.pos[0], b.pos[1]);
            draw_line(&mut rgba, x0, y0, x1, y1, [140, 160, 180, 255]);
        }
        // Draw AI traffic and police
        for p in &world.players {
            if p.kind == 0 || p.kind == 1 {
                continue;
            }
            let (px, py) = to_px(p.last_pos[0], p.last_pos[1]);
            let col = if p.kind == 5 { [255, 65, 75, 255] } else { [245, 205, 60, 255] };
            draw_dot(&mut rgba, px, py, if p.kind == 5 { 4 } else { 2 }, col);
        }
        // Draw towns
        for t in &world.towns {
            if let Some((node_name, _)) = t.nodes.first() {
                if let Some(n) = world.net.nodes.iter().find(|n| n.name == *node_name) {
                    let (tx, ty) = to_px(n.pos[0], n.pos[1]);
                    draw_dot(&mut rgba, tx, ty, 5, [255, 165, 45, 255]);
                    let short = t.id.strip_prefix("TOWN_").unwrap_or(&t.id);
                    draw_text(&mut rgba, short, tx, ty - 18, [255, 235, 175, 255]);
                }
            }
        }
        // Draw player position
        if let Some(hp) = world.human_pos {
            let (px, py) = to_px(hp[0], hp[1]);
            draw_dot(&mut rgba, px, py, 7, [60, 255, 90, 255]);
            draw_dot(&mut rgba, px, py, 3, [255, 255, 255, 255]);
        }
    }
    let rects = button_rects(game, MODE_MAP, 16, size)?;
    let selected = input.map_or(0, |b| b.selected);
    let (x0, y0, x1, y1) = rects[0];
    let active = selected == 0;
    for y in y0.max(0) as usize..y1.min(h as i32) as usize {
        for x in x0.max(0) as usize..x1.min(w as i32) as usize {
            let d = (y * w as usize + x) * 4;
            rgba[d + 1] = rgba[d + 1].saturating_add(if active { 80 } else { 30 });
        }
    }
    draw_text(&mut rgba, "НАЗАД", (x0 + x1) / 2, y0 + 11, [100, 255, 100, 255]);
    Ok(rgba)
}

pub fn screen_input(game: &Path, mode: u32, family: u32, size: (u32, u32),
    world: Option<&ht2_sim::world::World>, input: Option<&Buttons>) -> Result<Vec<u8>, String> {
    if mode == MODE_LOADING {
        let raw = load_res_entry(game, "COMMON\\ind16.RES", "m16\\loadpix.txr")?;
        let bg = ht2_formats::txr::decode(&raw).map_err(|e| e.to_string())?;
        let (w, h) = size;
        let mut rgba = vec![0u8; w as usize * h as usize * 4];
        for y in 0..h as usize {
            let sy = (y * bg.height as usize) / h as usize;
            for x in 0..w as usize {
                let sx = (x * bg.width as usize) / w as usize;
                let src = (sy * bg.width as usize + sx) * 4;
                let dst = (y * w as usize + x) * 4;
                rgba[dst..dst + 4].copy_from_slice(&bg.rgba[src..src + 4]);
            }
        }
        return Ok(rgba);
    }
    if mode == MODE_MAP {
        return draw_world_map(game, size, world, input);
    }
    if mode == MODE_DRIVER || mode == MODE_CONTROLS || mode == MODE_EXIT {
        return draw_submenu(game, mode, size, input);
    }
    if mode == MODE_MAIN || mode == MODE_PAUSE || mode == MODE_ORDERS || mode == MODE_DEALER {
        return draw_overlay_menu(game, mode, size, world, input);
    }
    let t = background(game, mode, family)?;
    let (w, h) = size;
    if w == 0 || h == 0 || w > 8192 || h > 8192 { return Err("unsupported menu surface size".into()); }
    let ox = (t.width as i32 - w as i32) / 2;
    let oy = (t.height as i32 - h as i32) / 2;
    let mut rgba = vec![0; w as usize * h as usize * 4];
    for y in 0..h as i32 {
        for x in 0..w as i32 {
            let dst = (y as usize * w as usize + x as usize) * 4;
            rgba[dst + 3] = 255;
            let (sx, sy) = (x + ox, y + oy);
            if sx >= 0 && sy >= 0 && sx < t.width as i32 && sy < t.height as i32 {
                let src = (sy as usize * t.width as usize + sx as usize) * 4;
                rgba[dst..dst + 4].copy_from_slice(&t.rgba[src..src + 4]);
            }
        }
    }
    compose_buttons(game, mode, family, size, (ox,oy), &mut rgba,input)?;
    if !matches!(mode, 1 | 2 | 5) { return Ok(rgba); }
    let Some(world) = world else { return Ok(rgba) };
    let Some(human) = world.players.iter().position(|p| p.kind == 1) else { return Ok(rgba) };
    let data = std::fs::read(game.join("MENU.FON")).map_err(|e| e.to_string())?;
    let font = ht2_formats::font::Font::parse(&data).map_err(|e| e.to_string())?;
    let players: Vec<_> = world.players.iter().map(|p| (p.kind, p.flags, p.share)).collect();
    for (row, index) in rating_rows(&players, human, 3).into_iter().enumerate() {
        let p = &world.players[index];
        let name = p.name.and_then(|i| world.names.get(i)).map_or("", |n| n.name.as_str());
        // Invert the same byte decoder used when reading names.sch. Unsupported
        // Unicode cannot occur in names parsed from the installed byte strings.
        let name: Vec<u8> = name.chars().map(|c| (0u16..=255).find(|&b|
            ht2_formats::sdte::cp1251_to_string(&[b as u8]).starts_with(c)).unwrap_or(63) as u8).collect();
        let runs = rating_text((0x26e - ox, 0x1b8 - oy + row as i32 * 0x21),
            &name, p.share, p.members.len() as i32, p.fleet);
        for run in runs {
            let limit = run.limit.unwrap_or_else(|| font.text_width(&run.bytes, true).wrapping_add(1));
            let mask = font.draw_mask((w as u16, h as u16), run.origin, limit, &run.bytes, true);
            for (pixel, mask) in rgba.chunks_exact_mut(4).zip(mask) {
                // Entry 6 of the base palette (0x5ba240). Dynamic palette changes
                // and the DirectDraw font path still require differential checking.
                if mask != 0 { pixel.copy_from_slice(&[0, 255, 0, 255]); }
            }
        }
        if p.flags & 0x1000 != 0 {
            if let Some(logo) = p.logo.filter(|&i| i < 8) {
                let bytes = resource(game, family, &format!("m_{family}\\icon{}.msk", logo + 1))?;
                let mask = ht2_formats::msk::Mask::parse(&bytes).map_err(|e| e.to_string())?;
                let (x, y) = (0x26e - ox, 0x1b8 - oy + row as i32 * 0x21);
                for dy in 0..i32::from(mask.height) {
                    for dx in 0..i32::from(mask.width) {
                        let (px, py) = (x + dx, y + dy);
                        if px < 0 || py < 0 || px >= w as i32 || py >= h as i32 { continue; }
                        if let Some(v) = mask.pixels[dy as usize * usize::from(mask.width) + dx as usize] {
                            // Resource families 15/16 carry RGB555/RGB565 respectively.
                            let (r, g, b) = if family == 15 { ((v >> 10) & 31, (v >> 5) & 31, v & 31) }
                                else { ((v >> 11) & 31, (v >> 5) & 63, v & 31) };
                            let rgb = [(r * 255 / 31) as u8, (g * 255 / if family == 15 { 31 } else { 63 }) as u8, (b * 255 / 31) as u8, 255];
                            let dst = (py as usize * w as usize + px as usize) * 4;
                            rgba[dst..dst + 4].copy_from_slice(&rgb);
                        }
                    }
                }
            }
        }
    }
    Ok(rgba)
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    #[ignore = "requires GPU"]
    fn renderer_accepts_prepared_scene_viewport() {
        let instance=wgpu::Instance::default();
        let (_,device,queue)=pollster::block_on(ht2_render::request_device(&instance,None)).unwrap();
        let mut renderer=ht2_render::Renderer::new(device,queue,wgpu::TextureFormat::Rgba8Unorm);
        let target=renderer.device.create_texture(&wgpu::TextureDescriptor {
            label:Some("prepared viewport integration"),size:wgpu::Extent3d{width:64,height:48,depth_or_array_layers:1},
            mip_level_count:1,sample_count:1,dimension:wgpu::TextureDimension::D2,format:wgpu::TextureFormat::Rgba8Unorm,
            usage:wgpu::TextureUsages::RENDER_ATTACHMENT,view_formats:&[],
        });
        let view=target.create_view(&Default::default());
        renderer.device.push_error_scope(wgpu::ErrorFilter::Validation);
        renderer.draw_viewport(&view,(64,48),glam::Mat4::IDENTITY,[7,5,40,30]).unwrap();
        let mut memory=ht2_sim::mem::Mem::new();let scene=0x2a000000;let model=scene+0x10000;
        ht2_sim::matrix::put12(&mut memory,model+0x40,&ht2_sim::matrix::IDENTITY);
        memory.set_u32(model+0x38,1);
        let camera=scene+0x20000;memory.set_u32(camera+0x50,model);
        memory.set_f32(camera+0x54,2.);memory.set_f32(camera+0x58,2.);
        memory.set_i32(scene+0x7a8,19<<20);memory.set_i32(scene+0x7ac,14<<20);
        memory.set_f64(scene+0x2110,1.);memory.set_f64(scene+0x2118,1000.);
        memory.set_u32(0x720908,1);memory.set_f64(scene+0x2148,250.);
        ht2_sim::scene_state::prepare_camera_node(&mut memory,camera,scene,[7,5,64,48]);
        let projection=ht2_sim::scene_state::projection(&mut memory,scene,[7,5,64,48]);
        let original_view=ht2_sim::scene_state::device_view(&mut memory,scene+0x1070);
        renderer.draw_original_view(&view,(64,48),&original_view,&projection.matrix,projection.viewport).unwrap();
        assert!(renderer.draw_viewport(&view,(64,48),glam::Mat4::IDENTITY,[63,0,2,2]).is_err());
        assert!(renderer.draw_viewport(&view,(64,48),glam::Mat4::IDENTITY,[0,0,0,2]).is_err());
        renderer.device.poll(wgpu::Maintain::Wait);
        assert!(pollster::block_on(renderer.device.pop_error_scope()).is_none());
    }
    #[test]
    fn routed_click_requires_capture_and_inside_release() {
        let rects=[(0,0,20,20),(30,0,50,20),(60,0,80,20)];
        let mut b=Buttons::default();
        b.cursor=Some((40,10));
        b.event(2,&rects,0x202);
        assert_eq!(b.action,None);
        b.event(2,&rects,0x201);
        assert_eq!(b.bits[1]&2,2);
        b.cursor=Some((90,10));
        b.event(2,&rects,0x200);
        assert_eq!(b.bits[1]&2,0);
        b.event(2,&rects,0x202);
        assert_eq!(b.action,None);
        b.cursor=Some((40,10));
        b.event(2,&rects,0x201);
        b.event(2,&rects,0x202);
        assert_eq!(b.action,Some(0xac));
        assert_eq!(b.captured,None);
    }
    #[test]
    fn keyboard_nav_pause_and_main_menu() {
        let mut b = Buttons::default();
        b.key(MODE_PAUSE, 6, 1);
        assert_eq!(b.selected, 1);
        b.key(MODE_PAUSE, 6, 0);
        assert_eq!(b.action.take(), Some(0x110)); // Save (F5)
        b.key(MODE_PAUSE, 6, 1);
        b.key(MODE_PAUSE, 6, 0);
        assert_eq!(b.action.take(), Some(0x111)); // Load (F9)
        b.key(MODE_PAUSE, 6, 2);
        assert_eq!(b.action.take(), Some(0xac));
        let mut m = Buttons::default();
        m.key(MODE_MAIN, 8, -1);
        assert_eq!(m.selected, 7);
        m.key(MODE_MAIN, 8, 0);
        assert_eq!(m.action.take(), Some(0x132));
    }
    #[test]
    fn button_mouse_matches_original() {
        for line in include_str!("../../../tools/emu/golden_button_mouse.txt").lines() {
            let p: Vec<u32> = line.split_whitespace().map(|s| s.parse().unwrap()).collect();
            let mut bits = p[2];
            assert_eq!(button_mouse(p[0],p[1]!=0,&mut bits,p[3],p[4]!=0),p[5]);
            assert_eq!(bits,p[6]);
        }
        for line in include_str!("../../../tools/emu/golden_button_move.txt").lines() {
            let p: Vec<u32> = line.split_whitespace().map(|s| s.parse().unwrap()).collect();
            let mut bits = p[0];
            assert_eq!(button_move(&mut bits,p[1]!=0,p[2]!=0),p[3]!=0);
            assert_eq!(bits,p[4]);
        }
    }
    #[test]
    fn button_layout_matches_original() {
        for line in include_str!("../../../tools/emu/golden_end_buttons.tsv").lines() {
            let p: Vec<_> = line.split('\t').collect();
            let nums = |s: &str| s.split(',').map(|x| x.parse::<i32>().unwrap()).collect::<Vec<_>>();
            assert_eq!(button_positions(&nums(p[1]), p[0] == "1"), nums(p[2]));
        }
    }
    #[test]
    #[ignore = "requires HT2_GAME game data and GPU"]
    fn render_rating_from_world() {
        let game = std::env::var_os("HT2_GAME").unwrap();
        let game = Path::new(&game);
        let mut world = ht2_sim::world::World::new(std::rc::Rc::new(Default::default()),
            vec![], vec![], Default::default(), vec![], Default::default(), 0);
        world.create_players_regular(&[0; 12], None);
        world.names.push(ht2_sim::world::DriverName { name: "Иван".into(), role: 1, care: 1.0, wander: 1.0 });
        world.players[0].name = Some(0);
        world.players[0].share = 0.51;
        world.players[0].fleet = 5100.0;
        world.players[0].flags |= 0x1000;
        world.players[0].logo = Some(0);
        let mut ai = world.players[0].clone();
        ai.kind = 2;
        ai.share = 0.49;
        ai.fleet = 4900.0;
        world.players.push(ai);
        let rgba = screen(game, 2, 16, (800,600), Some(&world)).unwrap();
        let mut buttons=Buttons::default();
        buttons.bits[1]=2;
        let pressed=screen_input(game,2,16,(800,600),Some(&world),Some(&buttons)).unwrap();
        assert_ne!(pressed,rgba);
        let base = screen(game, 2, 16, (800,600), None).unwrap();
        assert!(rgba.chunks_exact(4).zip(base.chunks_exact(4)).filter(|(a,b)| a != b).count() > 100);
        let t = background(game, 2, 16).unwrap();
        assert_eq!(&base[..4], &t.rgba[(300*1600+400)*4..(300*1600+400)*4+4]);
        let instance = wgpu::Instance::default();
        let (_, device, queue) = pollster::block_on(ht2_render::request_device(&instance, None)).unwrap();
        let mut renderer = ht2_render::Renderer::new(device, queue, wgpu::TextureFormat::Rgba8Unorm);
        renderer.set_movie_frame((800,600), &rgba).unwrap();
        let pixels = renderer.screenshot((800,600), glam::Mat4::IDENTITY);
        assert_eq!(pixels, rgba);
        let path = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../target/end-rating.png");
        ht2_render::save_png(&path, (800,600), &pixels).unwrap();
    }
    #[test]
    fn company_order_matches_original() {
        for line in include_str!("../../../tools/emu/golden_rating_rows.tsv").lines() {
            let fields: Vec<_> = line.split('\t').collect();
            let parse = |s: &str| s.parse::<usize>().unwrap();
            let players: Vec<_> = fields[2].split(';').filter(|s| !s.is_empty()).map(|s| {
                let p: Vec<_> = s.split(',').collect();
                (p[0].parse().unwrap(), p[1].parse().unwrap(), p[2].parse().unwrap())
            }).collect();
            let expected: Vec<_> = fields[3].split(',').filter(|s| !s.is_empty()).map(parse).collect();
            assert_eq!(rating_rows(&players, parse(fields[0]), parse(fields[1])), expected);
        }
    }
    #[test]
    fn rating_columns_match_original() {
        for line in include_str!("../../../tools/emu/golden_rating_text.tsv").lines() {
            let p: Vec<_> = line.split('\t').collect();
            assert_eq!(p.len(), 9);
            let x = p[0].parse().unwrap();
            let y = p[1].parse().unwrap();
            let runs = rating_text((x,y), b"TEST", p[2].parse().unwrap(), p[3].parse().unwrap(), p[4].parse().unwrap());
            for (run, expected) in runs.iter().zip(&p[5..]) {
                let fields: Vec<_> = expected.splitn(4, ',').collect();
                assert_eq!(run.origin, (fields[0].parse().unwrap(), fields[1].parse().unwrap()));
                assert_eq!(run.limit.unwrap_or(-1), fields[2].parse::<i32>().unwrap());
                assert_eq!(run.bytes, fields[3].as_bytes());
            }
        }
    }
    #[test]
    fn selects_original_end_screen_names() {
        assert_eq!(background_name(2, 16).unwrap(), "m_16\\BackWin.txr");
        assert_eq!(background_name(5, 15).unwrap(), "m_15\\BackLoose5.txr");
        assert!(background_name(3, 16).is_err());
    }
    #[test]
    #[ignore = "requires HT2_GAME game data"]
    fn render_installed_end_background() {
        let game = std::env::var_os("HT2_GAME").unwrap();
        let t = background(Path::new(&game), 2, 16).unwrap();
        assert_eq!((t.width, t.height), (1600, 1200));
        let instance = wgpu::Instance::default();
        let (_, device, queue) = pollster::block_on(ht2_render::request_device(&instance, None)).unwrap();
        let mut renderer = ht2_render::Renderer::new(device, queue, wgpu::TextureFormat::Rgba8Unorm);
        renderer.set_movie_frame((t.width, t.height), &t.rgba).unwrap();
        let pixels = renderer.screenshot((800, 600), glam::Mat4::IDENTITY);
        let path = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../target/end-menu.png");
        ht2_render::save_png(&path, (800, 600), &pixels).unwrap();
    }
}
