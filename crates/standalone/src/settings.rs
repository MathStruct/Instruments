use instruments_piano_core::presets::factory_key;
use serde::Deserialize;
use std::{
    env, fs,
    path::{Path, PathBuf},
    time::Duration,
};

#[derive(Default, Debug, Deserialize)]
#[serde(default, deny_unknown_fields)]
pub struct Settings {
    pub preset: Option<String>,
    pub model: Option<PathBuf>,
    pub quality: Option<Quality>,
    pub audio: Audio,
    pub midi: Midi,
}
#[derive(Clone, Copy, Debug, Deserialize, PartialEq)]
#[serde(rename_all = "lowercase")]
pub enum Quality {
    Ultra,
    High,
    Medium,
    Low,
}

#[derive(Debug, Deserialize)]
#[serde(default, deny_unknown_fields)]
pub struct Audio {
    pub device: Option<String>,
    pub rate: Option<u32>,
    pub buffer: u32,
    pub threads: usize,
    pub rt_priority: i32,
}
impl Default for Audio {
    fn default() -> Self {
        Self {
            device: None,
            rate: None,
            buffer: 128,
            threads: 1,
            rt_priority: 70,
        }
    }
}
#[derive(Default, Debug, Deserialize)]
#[serde(default, deny_unknown_fields)]
pub struct Midi {
    pub input: Option<String>,
}

impl Settings {
    fn validate(&self) -> Result<(), String> {
        let a = &self.audio;
        for (ok, key, range) in [
            (
                a.rate.is_none_or(|v| (8000..=192000).contains(&v)),
                "audio.rate",
                "8000..=192000",
            ),
            ((16..=8192).contains(&a.buffer), "audio.buffer", "16..=8192"),
            (
                (1..=instruments_dsp::piano::MAX_THREADS).contains(&a.threads),
                "audio.threads",
                "1..=8",
            ),
            (
                (0..=99).contains(&a.rt_priority),
                "audio.rt_priority",
                "0..=99",
            ),
        ] {
            if !ok {
                return Err(format!("{key} must be in {range}"));
            }
        }
        Ok(())
    }
}
pub fn default_path() -> Option<PathBuf> {
    env::var_os("XDG_CONFIG_HOME")
        .map(PathBuf::from)
        .filter(|p| p.is_absolute())
        .or_else(|| env::var_os("HOME").map(|p| PathBuf::from(p).join(".config")))
        .map(|p| p.join("instruments/standalone.toml"))
}

fn resolve(base: &Path, path: &Path) -> Result<PathBuf, String> {
    if path.as_os_str().is_empty() {
        return Err("empty path".into());
    }
    if let Ok(rest) = path.strip_prefix("~") {
        return env::var_os("HOME")
            .map(|h| PathBuf::from(h).join(rest))
            .ok_or_else(|| "HOME is unset".into());
    }
    Ok(base.join(path))
}
fn preset(base: &Path, p: String) -> Result<String, String> {
    if factory_key(&p).is_some() {
        return Ok(p);
    }
    resolve(base, p.as_ref())?
        .into_os_string()
        .into_string()
        .map_err(|_| "preset path is not UTF-8".into())
}
#[derive(Default, Debug, PartialEq)]
pub enum Action {
    #[default]
    Play,
    List,
    Help,
    Version,
}
#[derive(Default, Debug)]
pub struct Cli {
    pub action: Action,
    pub config: Option<PathBuf>,
    pub stats: Option<Duration>,
    overrides: Vec<(String, String)>,
}
impl Cli {
    pub fn parse(args: impl IntoIterator<Item = String>) -> Result<Self, String> {
        let mut cli = Self::default();
        let mut args = args.into_iter();
        while let Some(arg) = args.next() {
            let (opt, inline) = arg
                .split_once('=')
                .map_or((arg.as_str(), None), |(k, v)| (k, Some(v)));
            match opt {
                "--help" | "--version" | "--list" if inline.is_none() => {
                    cli.action = match opt {
                        "--help" => Action::Help,
                        "--list" => Action::List,
                        _ => Action::Version,
                    };
                }
                "--config" | "--stats" | "--device" | "--rate" | "--buffer" | "--threads"
                | "--rt-priority" | "--model" | "--preset" | "--quality" | "--midi" => {
                    let value = inline
                        .map(str::to_owned)
                        .or_else(|| args.next().filter(|v| !v.starts_with("--")))
                        .filter(|v| !v.is_empty())
                        .ok_or_else(|| format!("{opt} needs a value"))?;
                    match opt {
                        "--config" => cli.config = Some(value.into()),
                        "--stats" => {
                            cli.stats = Some(
                                value
                                    .parse::<f64>()
                                    .ok()
                                    .and_then(|v| Duration::try_from_secs_f64(v).ok())
                                    .filter(|v| !v.is_zero())
                                    .ok_or("--stats needs a positive interval")?,
                            )
                        }
                        _ => cli.overrides.push((opt.to_owned(), value)),
                    }
                }
                _ => return Err(format!("unknown option {arg}")),
            }
        }
        // Check arguments even for an action that doesn't read settings.
        cli.apply(&mut Settings::default(), Path::new("."))?;
        Ok(cli)
    }

    fn apply(&self, s: &mut Settings, cwd: &Path) -> Result<(), String> {
        for (opt, v) in &self.overrides {
            let number = || format!("invalid {opt}: {v}");
            match opt.as_str() {
                "--device" => s.audio.device = Some(v.clone()),
                "--midi" => s.midi.input = Some(v.clone()),
                "--preset" => s.preset = Some(preset(cwd, v.clone())?),
                "--model" => s.model = Some(resolve(cwd, v.as_ref())?),
                "--quality" => {
                    s.quality = Some(match v.as_str() {
                        "ultra" => Quality::Ultra,
                        "high" => Quality::High,
                        "medium" => Quality::Medium,
                        "low" => Quality::Low,
                        _ => return Err(format!("invalid quality: {v}")),
                    })
                }
                "--rate" => s.audio.rate = Some(v.parse().map_err(|_| number())?),
                "--buffer" => s.audio.buffer = v.parse().map_err(|_| number())?,
                "--threads" => s.audio.threads = v.parse().map_err(|_| number())?,
                "--rt-priority" => s.audio.rt_priority = v.parse().map_err(|_| number())?,
                _ => unreachable!(),
            }
        }
        s.validate()
    }

    pub fn load(&self, default: Option<&Path>, cwd: &Path) -> Result<Settings, String> {
        let mut s = Settings::default();
        if let Some(path) = self.config.as_deref().or(default) {
            let path = cwd.join(path);
            match fs::read_to_string(&path) {
                Ok(text) => {
                    s = toml::from_str(&text).map_err(|e| format!("{}: {e}", path.display()))?;
                    let base = path.parent().unwrap_or(cwd);
                    s.preset = s.preset.take().map(|p| preset(base, p)).transpose()?;
                    s.model = s.model.take().map(|p| resolve(base, &p)).transpose()?;
                }
                Err(e) if self.config.is_none() && e.kind() == std::io::ErrorKind::NotFound => {}
                Err(e) => return Err(format!("{}: {e}", path.display())),
            }
        }
        self.apply(&mut s, cwd)?;
        Ok(s)
    }
}
