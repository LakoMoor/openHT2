//! Parser for Hard Truck 2 `WEATHER.INI` (time-of-day sky, fog, and lighting palettes).

use std::collections::HashMap;

/// RGB color normalized to `0.0..=1.0`.
pub type Rgb = [f32; 3];

/// One time-of-day lighting/fog sample interpolated from a `WEATHER.INI` preset.
#[derive(Debug, Clone, Copy)]
pub struct SkySample {
    pub fog: Rgb,
    pub sun_sky: Rgb,
    pub sky_amb: Rgb,
    pub env_amb: Rgb,
    pub fog_near: f32,
    pub fog_far: f32,
}

/// One `[WEATHERn]` section from `WEATHER.INI`.
#[derive(Debug, Clone)]
pub struct WeatherPreset {
    pub name: String,
    pub fog_near_day: f32,
    pub fog_far_day: f32,
    pub fog_near_night: f32,
    pub fog_far_night: f32,
    pub good_night: Phase,
    pub good_srise: Phase,
    pub good_day: Phase,
    pub good_sset: Phase,
    pub bad_night: Phase,
    pub bad_srise: Phase,
    pub bad_day: Phase,
    pub bad_sset: Phase,
}

#[derive(Debug, Clone, Copy)]
pub struct Phase {
    pub fog: Rgb,
    pub sun_sky: Rgb,
    pub sky_amb: Rgb,
    pub env_amb: Rgb,
}

impl Default for Phase {
    fn default() -> Self {
        Self { fog: [0.5, 0.7, 0.9], sun_sky: [0.6, 0.8, 1.0], sky_amb: [0.5, 0.5, 0.5], env_amb: [0.5, 0.5, 0.5] }
    }
}

/// Parsed `WEATHER.INI` containing one or more `[WEATHERn]` presets.
#[derive(Debug, Clone)]
pub struct WeatherFile {
    pub presets: Vec<WeatherPreset>,
}

fn parse_rgb(s: &str) -> Option<Rgb> {
    let mut it = s.split_whitespace().filter_map(|t| t.parse::<f32>().ok());
    let (r, g, b) = (it.next()?, it.next()?, it.next()?);
    Some([(r / 255.0).clamp(0.0, 1.0), (g / 255.0).clamp(0.0, 1.0), (b / 255.0).clamp(0.0, 1.0)])
}

fn lerp(a: f32, b: f32, t: f32) -> f32 {
    a + (b - a) * t
}

fn lerp_rgb(a: Rgb, b: Rgb, t: f32) -> Rgb {
    [lerp(a[0], b[0], t), lerp(a[1], b[1], t), lerp(a[2], b[2], t)]
}

fn lerp_phase(a: Phase, b: Phase, t: f32) -> Phase {
    Phase {
        fog: lerp_rgb(a.fog, b.fog, t),
        sun_sky: lerp_rgb(a.sun_sky, b.sun_sky, t),
        sky_amb: lerp_rgb(a.sky_amb, b.sky_amb, t),
        env_amb: lerp_rgb(a.env_amb, b.env_amb, t),
    }
}

impl WeatherFile {
    pub fn parse(text: &str) -> Self {
        let mut sections: Vec<(String, HashMap<String, String>)> = Vec::new();
        for raw_line in text.lines() {
            let line = raw_line.split(';').next().unwrap_or("").trim();
            if line.is_empty() {
                continue;
            }
            if line.starts_with('[') && line.ends_with(']') {
                sections.push((line[1..line.len() - 1].trim().to_string(), HashMap::new()));
            } else if let Some((k, v)) = line.split_once('=') {
                if let Some((_, map)) = sections.last_mut() {
                    map.insert(k.trim().to_ascii_lowercase(), v.trim().to_string());
                }
            }
        }
        let presets = sections
            .into_iter()
            .filter(|(name, _)| name.to_ascii_uppercase().starts_with("WEATHER"))
            .map(|(name, map)| {
                let f = |k: &str, d: f32| map.get(k).and_then(|v| v.parse::<f32>().ok()).unwrap_or(d);
                let phase = |tag: &str| Phase {
                    fog: map.get(&format!("fog_{tag}")).and_then(|v| parse_rgb(v)).unwrap_or([0.45, 0.65, 0.9]),
                    sun_sky: map.get(&format!("sunsky_{tag}")).and_then(|v| parse_rgb(v)).unwrap_or([0.55, 0.75, 0.95]),
                    sky_amb: map.get(&format!("skyamb_{tag}")).and_then(|v| parse_rgb(v)).unwrap_or([0.5, 0.5, 0.5]),
                    env_amb: map.get(&format!("envamb_{tag}")).and_then(|v| parse_rgb(v)).unwrap_or([0.5, 0.5, 0.5]),
                };
                WeatherPreset {
                    name,
                    fog_near_day: f("fogn_goodday", 250.0),
                    fog_far_day: f("fogf_goodday", 900.0),
                    fog_near_night: f("fogn_goodnight", 100.0),
                    fog_far_night: f("fogf_goodnight", 900.0),
                    good_night: phase("goodnight"),
                    good_srise: phase("goodsrise"),
                    good_day: phase("goodday"),
                    good_sset: phase("goodsset"),
                    bad_night: phase("badnight"),
                    bad_srise: phase("badsrise"),
                    bad_day: phase("badday"),
                    bad_sset: phase("badsset"),
                }
            })
            .collect();
        WeatherFile { presets }
    }

    pub fn sample(&self, preset_idx: usize, hour: f32, bad: f32) -> SkySample {
        let Some(p) = self.presets.get(preset_idx).or_else(|| self.presets.first()) else {
            return SkySample {
                fog: [0.55, 0.72, 0.92],
                sun_sky: [0.55, 0.72, 0.92],
                sky_amb: [0.8, 0.8, 0.8],
                env_amb: [0.5, 0.5, 0.5],
                fog_near: 250.0,
                fog_far: 900.0,
            };
        };
        p.sample(hour, bad)
    }
}

impl WeatherPreset {
    /// Sample sky/fog colors for `hour` in `0.0..24.0` and `bad` weather factor in `0.0..=1.0`.
    pub fn sample(&self, hour: f32, bad: f32) -> SkySample {
        let h = hour.rem_euclid(24.0);
        let bad = bad.clamp(0.0, 1.0);
        let night = lerp_phase(self.good_night, self.bad_night, bad);
        let srise = lerp_phase(self.good_srise, self.bad_srise, bad);
        let day = lerp_phase(self.good_day, self.bad_day, bad);
        let sset = lerp_phase(self.good_sset, self.bad_sset, bad);
        let (ph, day_w) = if h < 4.5 {
            (night, 0.0)
        } else if h < 6.5 {
            let t = (h - 4.5) / 2.0;
            (lerp_phase(night, srise, t), t * 0.5)
        } else if h < 8.5 {
            let t = (h - 6.5) / 2.0;
            (lerp_phase(srise, day, t), 0.5 + t * 0.5)
        } else if h < 17.5 {
            (day, 1.0)
        } else if h < 19.5 {
            let t = (h - 17.5) / 2.0;
            (lerp_phase(day, sset, t), 1.0 - t * 0.5)
        } else if h < 21.5 {
            let t = (h - 19.5) / 2.0;
            (lerp_phase(sset, night, t), 0.5 - t * 0.5)
        } else {
            (night, 0.0)
        };
        SkySample {
            fog: ph.fog,
            sun_sky: ph.sun_sky,
            sky_amb: ph.sky_amb,
            env_amb: ph.env_amb,
            fog_near: lerp(self.fog_near_night, self.fog_near_day, day_w),
            fog_far: lerp(self.fog_far_night, self.fog_far_day, day_w),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parses_and_samples_weather_cycle() {
        let ini = "[WEATHER1]\nfog_goodnight = 40 81 102\nfog_goodsrise = 255 217 127\nfog_goodday = 255 255 230\nfog_goodsset = 200 120 80\nsunsky_goodday = 153 255 255\nsunsky_goodnight = 12 21 25\n";
        let wf = WeatherFile::parse(ini);
        assert_eq!(wf.presets.len(), 1);
        let noon = wf.sample(0, 12.0, 0.0);
        let mid = wf.sample(0, 1.0, 0.0);
        assert!(noon.sun_sky[2] > mid.sun_sky[2]);
        assert!(noon.fog[0] > mid.fog[0]);
    }

    #[test]
    #[ignore = "requires HT2_GAME installed game data"]
    fn parses_installed_weather_ini() {
        let game = std::path::PathBuf::from(std::env::var("HT2_GAME").expect("HT2_GAME"));
        let raw = std::fs::read_to_string(game.join("WEATHER.INI")).unwrap();
        let wf = WeatherFile::parse(&raw);
        assert!(!wf.presets.is_empty(), "expected at least one WEATHER section");
        let day = wf.sample(0, 12.0, 0.0);
        let night = wf.sample(0, 2.0, 0.0);
        assert!(day.sun_sky[1] > night.sun_sky[1]);
    }
}
