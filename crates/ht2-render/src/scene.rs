//! Loads a `.b3d` together with the `.RES` that supplies its textures and materials.

use ht2_formats::{b3d, res, txr};
use std::{collections::HashMap, fs, path::Path};

/// How a material looks: a texture, or a flat tint.
#[derive(Clone)]
pub enum Look {
    Texture(usize),
    Flat([f32; 3]),
}

pub struct Scene {
    pub textures: Vec<txr::Texture>,
    /// One entry per `.b3d` material index.
    pub looks: Vec<Look>,
    pub batches: Vec<b3d::Batch>,
    /// `.b3d` material names, indexed like `looks` and `Batch::material`.
    pub material_names: Vec<String>,
    pub center: [f32; 3],
    pub radius: f32,
}

/// `name kind N attrs...` -> (kind, N)
fn parse_material(token: &str) -> Option<(&str, usize)> {
    let mut w = token.split_whitespace();
    w.next()?;
    let kind = w.next()?;
    Some((kind, w.next()?.parse().ok()?))
}

/// Load a model and the textures and materials of its `.res`, with the geometry of the whole
/// file (see [`load`] to pick a part). Several parts can share one `Scene`'s textures.
pub fn load(b3d_path: &Path, only: Option<&str>) -> Result<Scene, String> {
    let (model, mut scene) = load_assets(b3d_path)?;
    let batches = model.triangles_in(only);
    if batches.is_empty() {
        return Err(match only {
            Some(n) => format!("no triangles under a block named {n:?}"),
            None => "model has no triangles".into(),
        });
    }
    scene.set_batches(batches);
    Ok(scene)
}

impl Scene {
    /// Replace the geometry and recompute the bounds.
    pub fn set_batches(&mut self, batches: Vec<b3d::Batch>) {
        let (mut lo, mut hi) = ([f32::MAX; 3], [f32::MIN; 3]);
        for v in batches.iter().flat_map(|b| &b.verts) {
            for i in 0..3 {
                lo[i] = lo[i].min(v.pos[i]);
                hi[i] = hi[i].max(v.pos[i]);
            }
        }
        if !batches.is_empty() {
            self.center = std::array::from_fn(|i| (lo[i] + hi[i]) / 2.0);
            self.radius = (0..3).map(|i| (hi[i] - lo[i]) / 2.0).fold(0.0f32, f32::max).max(0.001);
        }
        self.batches = batches;
    }
}

/// The parsed model plus a `Scene` holding its textures and materials but no geometry yet.
pub fn load_assets(b3d_path: &Path) -> Result<(b3d::B3d, Scene), String> {
    let model = b3d::parse(&fs::read(b3d_path).map_err(|e| format!("{}: {e}", b3d_path.display()))?)
        .map_err(|e| e.to_string())?;

    let res_path = find_sibling(b3d_path, "res").ok_or("no matching .res next to the model")?;
    let res_data = fs::read(&res_path).map_err(|e| e.to_string())?;
    let res = res::Res::parse(&res_data).map_err(|e| e.to_string())?;

    let mut textures = Vec::new();
    // 1-based texture number in the RES -> index into `textures`.
    let mut tex_slot: HashMap<usize, usize> = HashMap::new();
    let (mut colors, mut materials) = (&[][..], &[][..]);
    for s in &res.sections {
        match s {
            res::Section::Files { kind: "TEXTUREFILES", entries } => {
                for (i, e) in entries.iter().enumerate() {
                    if let Ok(t) = txr::decode(e.data) {
                        tex_slot.insert(i + 1, textures.len());
                        textures.push((t, e.raw_name.contains("ttx")));
                    }
                }
            }
            res::Section::Tokens { kind: "COLORS", tokens } => colors = tokens,
            res::Section::Tokens { kind: "MATERIALS", tokens } => materials = tokens,
            _ => {}
        }
    }

    let by_name: HashMap<&str, (&str, usize)> = materials
        .iter()
        .filter_map(|t| Some((t.split_whitespace().next()?, parse_material(t)?)))
        .collect();

    let mut keyed = vec![false; textures.len()];
    let looks = model
        .materials
        .iter()
        .map(|name| match by_name.get(name.as_str()) {
            Some(&("tex", n)) => tex_slot.get(&n).map_or(Look::Flat([1.0, 0.0, 1.0]), |&i| Look::Texture(i)),
            Some(&("ttx", n)) => tex_slot.get(&n).map_or(Look::Flat([1.0, 0.0, 1.0]), |&i| {
                keyed[i] = true;
                Look::Texture(i)
            }),
            Some(&("col", n)) => {
                let g = colors.get(n.wrapping_sub(1)).and_then(|c| c.parse::<f32>().ok()).unwrap_or(0.5);
                Look::Flat([g; 3])
            }
            _ => Look::Flat([1.0, 0.0, 1.0]),
        })
        .collect();

    // Colour-keyed textures: make the corner pixel's colour transparent.
    let textures = textures
        .into_iter()
        .zip(keyed)
        .map(|((mut t, _), key)| {
            if key && t.rgba.len() >= 4 {
                let k: [u8; 3] = t.rgba[..3].try_into().unwrap();
                for px in t.rgba.chunks_exact_mut(4) {
                    if px[..3] == k {
                        px[3] = 0;
                    }
                }
            }
            t
        })
        .collect();

    let material_names = model.materials.clone();
    let scene = Scene { textures, looks, batches: Vec::new(), material_names, center: [0.0; 3], radius: 1.0 };
    Ok((model, scene))
}

/// Case-insensitive sibling with the same stem (`aa.b3d` -> `aa.res` / `AA.RES`).
fn find_sibling(path: &Path, ext: &str) -> Option<std::path::PathBuf> {
    let stem = path.file_stem()?.to_str()?.to_lowercase();
    fs::read_dir(path.parent()?).ok()?.flatten().map(|e| e.path()).find(|p| {
        p.extension().and_then(|e| e.to_str()).is_some_and(|e| e.eq_ignore_ascii_case(ext))
            && p.file_stem().and_then(|s| s.to_str()).is_some_and(|s| s.to_lowercase() == stem)
    })
}

/// Materials of a `.res` by name, each as a unit quad (`x`, `y` in `-0.5..0.5`, `z = 0`) so the
/// caller can place billboards with a model matrix. `looks[i]` and `batches[i].material`
/// belong to `names[i]`; a name the `.res` lacks (or lacking a texture) is an error.
pub fn load_material_quads(res_path: &Path, names: &[String]) -> Result<Scene, String> {
    let res_data = fs::read(res_path).map_err(|e| format!("{}: {e}", res_path.display()))?;
    let res = res::Res::parse(&res_data).map_err(|e| e.to_string())?;
    let mut textures: Vec<(txr::Texture, bool)> = Vec::new();
    let mut tex_slot: HashMap<usize, usize> = HashMap::new();
    let mut materials = &[][..];
    for s in &res.sections {
        match s {
            res::Section::Files { kind: "TEXTUREFILES", entries } => {
                for (i, e) in entries.iter().enumerate() {
                    if let Ok(t) = txr::decode(e.data) {
                        tex_slot.insert(i + 1, textures.len());
                        textures.push((t, e.raw_name.contains("ttx")));
                    }
                }
            }
            res::Section::Tokens { kind: "MATERIALS", tokens } => materials = tokens,
            _ => {}
        }
    }
    let by_name: HashMap<&str, (&str, usize)> =
        materials.iter().filter_map(|t| Some((t.split_whitespace().next()?, parse_material(t)?))).collect();
    let mut keyed = vec![false; textures.len()];
    let mut looks = Vec::new();
    for name in names {
        let &(kind, n) = by_name.get(name.as_str()).ok_or(format!("material {name} not in {}", res_path.display()))?;
        let slot = *tex_slot.get(&n).ok_or(format!("material {name}: texture {n} missing"))?;
        if kind == "ttx" {
            keyed[slot] = true;
        } else if kind != "tex" {
            return Err(format!("material {name}: unsupported kind {kind}"));
        }
        looks.push(Look::Texture(slot));
    }
    let textures = textures
        .into_iter()
        .zip(keyed)
        .map(|((mut t, _), key)| {
            if t.rgba.len() >= 4 && t.width > 0 && t.height > 0 {
                let k: [u8; 3] = t.rgba[..3].try_into().unwrap();
                let (w, h) = (t.width as usize, t.height as usize);
                let hw = (w as f32) * 0.5;
                let hh = (h as f32) * 0.5;
                for y in 0..h {
                    for x in 0..w {
                        let idx = (y * w + x) * 4;
                        let px = &mut t.rgba[idx..idx + 4];
                        if key && px[..3] == k {
                            px[3] = 0;
                            continue;
                        }
                        let nx = (x as f32 + 0.5 - hw) / hw.max(1.0);
                        let ny = (y as f32 + 0.5 - hh) / hh.max(1.0);
                        let r = (nx * nx + ny * ny).sqrt();
                        let radial = ((0.95 - r) / 0.55).clamp(0.0, 1.0);
                        let radial = radial * radial * (3.0 - 2.0 * radial);
                        let lum = (px[0] as f32 * 0.30 + px[1] as f32 * 0.59 + px[2] as f32 * 0.11) / 255.0;
                        let luma_a = ((lum - 0.06) / 0.38).clamp(0.0, 1.0);
                        let orig_a = px[3] as f32 / 255.0;
                        // Soft translucent smoke/dust alpha (max ~45%) so particles always route to pipeline_blend.
                        let soft_a = (orig_a * radial * luma_a * 0.45).clamp(0.0, 0.48);
                        px[3] = (soft_a * 255.0) as u8;
                    }
                }
            }
            t
        })
        .collect();
    let v = |x: f32, y: f32, u: f32, w: f32| b3d::Vertex { pos: [x, y, 0.0], uv: [u, w], normal: [0.0, 0.0, 1.0] };
    let batches = (0..names.len() as u32)
        .map(|material| b3d::Batch {
            material,
            verts: vec![v(-0.5, -0.5, 0.0, 1.0), v(0.5, -0.5, 1.0, 1.0), v(0.5, 0.5, 1.0, 0.0), v(-0.5, -0.5, 0.0, 1.0), v(0.5, 0.5, 1.0, 0.0), v(-0.5, 0.5, 0.0, 0.0)],
        })
        .collect();
    Ok(Scene { textures, looks, batches, material_names: names.to_vec(), center: [0.0; 3], radius: 1.0 })
}
