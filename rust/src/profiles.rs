//! Settings: one Global profile, any number of per-app profiles, and window prefs.
//! Saved as JSON in %AppData%\B9\b9-profiles.json with an atomic temp-file swap.

use std::fs;
use std::path::PathBuf;

use serde::{Deserialize, Serialize};

use crate::core::hotkey::Binding;

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct ChannelCfg {
    pub cps: i32,
    pub hold: i32,
    pub variance: i32,
    pub toggle: bool,
    pub trigger: Binding,
    pub enabled: bool,
}

impl Default for ChannelCfg {
    fn default() -> Self {
        Self { cps: 12, hold: 50, variance: 0, toggle: false, trigger: Binding::NONE, enabled: true }
    }
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct MultCfg {
    /// Off by default on purpose: a forgotten multiplier wrecks normal desktop use.
    pub enabled: bool,
    pub multiplier: f64,
    pub activation: f64,
}

impl Default for MultCfg {
    fn default() -> Self {
        Self { enabled: false, multiplier: 2.0, activation: 7.0 }
    }
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Profile {
    pub left: ChannelCfg,
    pub right: ChannelCfg,
    pub key: ChannelCfg,
    /// Virtual key the third channel presses. Default: Space.
    pub send_key: u16,
    pub left_mult: MultCfg,
    pub right_mult: MultCfg,
}

impl Default for Profile {
    fn default() -> Self {
        Self {
            left: ChannelCfg { trigger: Binding::key(0x75), ..Default::default() }, // F6
            right: ChannelCfg { trigger: Binding::key(0x76), ..Default::default() }, // F7
            key: ChannelCfg { trigger: Binding::key(0x77), enabled: false, ..Default::default() }, // F8
            send_key: 0x20,
            left_mult: MultCfg::default(),
            right_mult: MultCfg::default(),
        }
    }
}

impl Profile {
    pub fn channel(&self, i: usize) -> &ChannelCfg {
        match i {
            0 => &self.left,
            1 => &self.right,
            _ => &self.key,
        }
    }
    pub fn channel_mut(&mut self, i: usize) -> &mut ChannelCfg {
        match i {
            0 => &mut self.left,
            1 => &mut self.right,
            _ => &mut self.key,
        }
    }
    pub fn mult(&self, left: bool) -> &MultCfg {
        if left {
            &self.left_mult
        } else {
            &self.right_mult
        }
    }
    pub fn mult_mut(&mut self, left: bool) -> &mut MultCfg {
        if left {
            &mut self.left_mult
        } else {
            &mut self.right_mult
        }
    }

    /// A trigger can only drive one channel: assigning it clears any other owner.
    pub fn assign_trigger(&mut self, channel: usize, binding: Binding) {
        for i in 0..3 {
            if i != channel && self.channel(i).trigger == binding {
                self.channel_mut(i).trigger = Binding::NONE;
            }
        }
        self.channel_mut(channel).trigger = binding;
    }
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct AppProfile {
    pub id: u64,
    /// Lower-case file name, e.g. "robloxplayerbeta.exe". This is the match key.
    pub exe: String,
    /// Full path when known (for the icon); may be empty.
    pub path: String,
    /// Friendly name shown in the list.
    pub name: String,
    pub profile: Profile,
}

impl Default for AppProfile {
    fn default() -> Self {
        Self { id: 0, exe: String::new(), path: String::new(), name: String::new(), profile: Profile::default() }
    }
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Prefs {
    pub always_on_top: bool,
    pub start_in_mini: bool,
    /// When true, B9 does nothing in apps without their own profile.
    pub only_my_apps: bool,
    /// Physical-pixel window positions; None = let B9 choose.
    pub window_pos: Option<(i32, i32)>,
    pub mini_pos: Option<(i32, i32)>,
    pub reduce_motion: bool,
}

impl Default for Prefs {
    fn default() -> Self {
        Self {
            always_on_top: false,
            start_in_mini: false,
            only_my_apps: false,
            window_pos: None,
            mini_pos: None,
            reduce_motion: false,
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum ProfileKey {
    Global,
    App(u64),
    /// "Only my apps" is on and the focused app has no profile: B9 is off.
    Off,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Store {
    pub version: u32,
    pub global: Profile,
    pub apps: Vec<AppProfile>,
    pub prefs: Prefs,
    pub next_id: u64,
}

impl Default for Store {
    fn default() -> Self {
        Self { version: 1, global: Profile::default(), apps: Vec::new(), prefs: Prefs::default(), next_id: 1 }
    }
}

impl Store {
    pub fn path() -> PathBuf {
        crate::log::data_dir().join("b9-profiles.json")
    }

    pub fn load() -> Store {
        let path = Self::path();
        match fs::read_to_string(&path) {
            Ok(text) => match serde_json::from_str::<Store>(&text) {
                Ok(s) => s.sanitized(),
                Err(e) => {
                    crate::log::error("Store.load", &format!("{e}; starting from defaults"));
                    // keep the unreadable file for inspection instead of overwriting it silently
                    let _ = fs::copy(&path, path.with_extension("json.bad"));
                    Store::default()
                }
            },
            Err(e) if e.kind() == std::io::ErrorKind::NotFound => Store::default(),
            Err(e) => {
                // unreadable but present (bad encoding, locked): keep a copy before defaults overwrite it
                crate::log::error("Store.load", &format!("{e}; starting from defaults"));
                let _ = fs::copy(&path, path.with_extension("json.bad"));
                Store::default()
            }
        }
    }

    /// Writes to a temp file and swaps it in, so a crash never leaves half a file.
    pub fn save(&self) {
        let path = Self::path();
        let result = (|| -> std::io::Result<()> {
            if let Some(dir) = path.parent() {
                fs::create_dir_all(dir)?;
            }
            let tmp = path.with_extension("json.tmp");
            {
                use std::io::Write;
                let mut f = fs::File::create(&tmp)?;
                f.write_all(&serde_json::to_vec_pretty(self).map_err(std::io::Error::other)?)?;
                f.sync_all()?; // data on disk before the rename makes it the real file
            }
            fs::rename(&tmp, &path)
        })();
        if let Err(e) = result {
            crate::log::error("Store.save", &e.to_string());
        }
    }

    fn sanitized(mut self) -> Store {
        let fix = |p: &mut Profile| {
            for i in 0..3 {
                let c = p.channel_mut(i);
                c.cps = c.cps.clamp(1, crate::core::engine::MAX_CPS);
                c.hold = c.hold.clamp(1, 99);
                c.variance = c.variance.clamp(0, 50);
            }
            if p.send_key == 0 || p.send_key > 254 {
                p.send_key = 0x20;
            }
            for left in [true, false] {
                let m = p.mult_mut(left);
                m.multiplier = m.multiplier.clamp(1.0, 5.0);
                m.activation = m.activation.clamp(1.0, 10.0);
            }
        };
        fix(&mut self.global);
        let mut max_id = 0;
        for a in &mut self.apps {
            fix(&mut a.profile);
            a.exe = a.exe.to_lowercase();
            max_id = max_id.max(a.id);
        }
        self.apps.retain(|a| !a.exe.is_empty());
        self.next_id = self.next_id.max(max_id + 1);
        self
    }

    /// Which profile applies to a focused app with this exe name.
    pub fn resolve(&self, exe: Option<&str>) -> ProfileKey {
        if let Some(exe) = exe {
            let exe = exe.to_lowercase();
            if let Some(a) = self.apps.iter().find(|a| a.exe == exe) {
                return ProfileKey::App(a.id);
            }
        }
        if self.prefs.only_my_apps {
            ProfileKey::Off
        } else {
            ProfileKey::Global
        }
    }

    pub fn profile(&self, key: ProfileKey) -> Option<&Profile> {
        match key {
            ProfileKey::Global => Some(&self.global),
            ProfileKey::App(id) => self.apps.iter().find(|a| a.id == id).map(|a| &a.profile),
            ProfileKey::Off => None,
        }
    }

    pub fn profile_mut(&mut self, key: ProfileKey) -> Option<&mut Profile> {
        match key {
            ProfileKey::Global => Some(&mut self.global),
            ProfileKey::App(id) => self.apps.iter_mut().find(|a| a.id == id).map(|a| &mut a.profile),
            ProfileKey::Off => None,
        }
    }

    pub fn app(&self, id: u64) -> Option<&AppProfile> {
        self.apps.iter().find(|a| a.id == id)
    }

    /// Adds an app as a copy of Global (copy, then independent). Returns its id;
    /// if the exe already has a profile, returns that one instead.
    pub fn add_app(&mut self, exe: &str, path: &str, name: &str) -> u64 {
        let exe_l = exe.to_lowercase();
        if let Some(a) = self.apps.iter().find(|a| a.exe == exe_l) {
            return a.id;
        }
        let id = self.next_id;
        self.next_id += 1;
        let name = if name.trim().is_empty() { pretty_exe(&exe_l) } else { name.trim().to_string() };
        self.apps.push(AppProfile { id, exe: exe_l, path: path.to_string(), name, profile: self.global.clone() });
        id
    }

    pub fn remove_app(&mut self, id: u64) {
        self.apps.retain(|a| a.id != id);
    }

    pub fn reset_to_global(&mut self, id: u64) {
        let g = self.global.clone();
        if let Some(a) = self.apps.iter_mut().find(|a| a.id == id) {
            a.profile = g;
        }
    }
}

/// "robloxplayerbeta.exe" -> "Robloxplayerbeta"
pub fn pretty_exe(exe: &str) -> String {
    let stem = exe.strip_suffix(".exe").unwrap_or(exe);
    let mut c = stem.chars();
    match c.next() {
        Some(f) => f.to_uppercase().collect::<String>() + c.as_str(),
        None => exe.to_string(),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn new_app_is_a_copy_of_global_then_independent() {
        let mut s = Store::default();
        s.global.left.cps = 33;
        let id = s.add_app("Game.EXE", "C:\\g\\Game.exe", "");
        assert_eq!(s.app(id).unwrap().exe, "game.exe");
        assert_eq!(s.app(id).unwrap().profile.left.cps, 33);
        s.global.left.cps = 5;
        assert_eq!(s.app(id).unwrap().profile.left.cps, 33, "changing Global must not touch the app");
        s.reset_to_global(id);
        assert_eq!(s.app(id).unwrap().profile.left.cps, 5);
        // adding the same exe again returns the same profile
        assert_eq!(s.add_app("game.exe", "", ""), id);
    }

    #[test]
    fn resolve_follows_only_my_apps() {
        let mut s = Store::default();
        let id = s.add_app("a.exe", "", "A");
        assert_eq!(s.resolve(Some("A.exe")), ProfileKey::App(id));
        assert_eq!(s.resolve(Some("other.exe")), ProfileKey::Global);
        assert_eq!(s.resolve(None), ProfileKey::Global);
        s.prefs.only_my_apps = true;
        assert_eq!(s.resolve(Some("other.exe")), ProfileKey::Off);
        assert_eq!(s.resolve(Some("a.exe")), ProfileKey::App(id));
    }

    #[test]
    fn trigger_moves_between_channels() {
        let mut p = Profile::default();
        let f6 = p.left.trigger;
        p.assign_trigger(1, f6);
        assert_eq!(p.right.trigger, f6);
        assert_eq!(p.left.trigger, Binding::NONE);
    }

    #[test]
    fn json_round_trip_and_sanitize() {
        let mut s = Store::default();
        s.add_app("x.exe", "", "X");
        let j = serde_json::to_string(&s).unwrap();
        let back: Store = serde_json::from_str(&j).unwrap();
        assert_eq!(back, s);
        let bad: Store = serde_json::from_str(r#"{"global":{"left":{"cps":999}}}"#).unwrap();
        assert_eq!(bad.sanitized().global.left.cps, 100);
    }
}
