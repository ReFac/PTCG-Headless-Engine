//! Client-side replays contain only observed frames. The server's private
//! training journal has a different format and never goes to the other seat.
use super::*;
use cardlab::client::{Frame, History, PeerFrame};
use serde::{Deserialize, Serialize};
use std::{
    fs::{self, File, OpenOptions},
    io::{BufRead, BufReader, Read, Write},
    path::Path,
};

const LIMIT: u64 = 64 * 1024 * 1024;
const INVALID: &str = "记录损坏或卡库版本不匹配";
pub fn folder(root: &Path) -> PathBuf {
    cardlab::library::user_root(root).join("recordings")
}
fn error(e: impl std::fmt::Display) -> String {
    format!("{} · {e}", tr("无法读写对战记录"))
}

#[derive(Serialize, Deserialize, Clone, Debug)]
pub struct Header {
    version: u8,
    pub mode: Mode,
    pub region: String,
    pub names: [String; 2],
    pub decks: [String; 2],
    pub date: String,
    digest: String,
}
impl Header {
    pub fn new(lib: &Library, mode: Mode, names: [String; 2]) -> Result<Self, String> {
        let mut decks = lib.selected.map(|i| lib.entries[i].name.clone());
        if mode == Mode::Pair {
            decks[1] = String::new();
        }
        Ok(Self {
            version: 1,
            mode,
            region: if lib.c.environment().preview
                == Some(cardlab::environment::Preview::Subway20)
            {
                "zh-CN-20.0".to_owned()
            } else {
                lib.region.to_owned()
            },
            names,
            decks,
            date: jiff::Zoned::now().strftime("%Y-%m-%d %H:%M").to_string(),
            digest: ptcg_pair::records::catalog_digest(lib.c)?,
        })
    }
    pub fn pool(&self) -> Result<&'static str, String> {
        match self.region.as_str() {
            "en" => Ok("en"),
            "zh-CN" => Ok("zh-CN"),
            "zh-CN-20.0" => Ok("zh-CN-20.0"),
            _ => Err(INVALID.into()),
        }
    }
}

#[derive(Serialize, Deserialize)]
pub struct Angle {
    pub other: Frame,
    pub lines: [Option<String>; 2],
}
#[derive(Serialize, Deserialize)]
struct Step {
    packet: PeerFrame,
    #[serde(skip_serializing_if = "Option::is_none", default)]
    angle: Option<Angle>,
}
pub struct Writer {
    pub path: PathBuf,
    file: File,
    pub next: usize,
}
fn line(out: &mut File, value: &impl Serialize) -> Result<(), String> {
    let mut bytes = serde_json::to_vec(value).map_err(error)?;
    bytes.push(b'\n');
    out.write_all(&bytes).map_err(error)
}
impl Writer {
    pub fn create(dir: &Path, h: &Header) -> Result<Self, String> {
        fs::create_dir_all(dir).map_err(error)?;
        let path = dir.join(format!(
            "match-{}-{:016x}.ptcgr",
            jiff::Timestamp::now().as_second(),
            rand::random::<u64>()
        ));
        let mut opts = OpenOptions::new();
        opts.write(true).create_new(true);
        #[cfg(unix)]
        {
            use std::os::unix::fs::OpenOptionsExt;
            opts.mode(0o600);
        }
        let mut file = opts.open(&path).map_err(error)?;
        line(&mut file, h)?;
        Ok(Self {
            file,
            path,
            next: 0,
        })
    }
    pub fn append(&mut self, packet: PeerFrame, angle: Option<Angle>) -> Result<(), String> {
        if packet.revision != self.next {
            return Err(INVALID.into());
        }
        let terminal = !packet.frame.view["outcome"].is_null();
        line(&mut self.file, &Step { packet, angle })?;
        self.next += 1;
        if terminal {
            self.file.sync_data().map_err(error)?;
        }
        Ok(())
    }
}

pub struct Replay {
    pub header: Header,
    pub history: History,
    pub log: Vec<String>,
    pub other: Vec<Frame>,
    pub logs: [Vec<String>; 2],
}
fn read_header(input: &mut impl BufRead) -> Result<Header, String> {
    let mut data = Vec::new();
    input
        .take(8192)
        .read_until(b'\n', &mut data)
        .map_err(error)?;
    let header: Header = serde_json::from_slice(&data).map_err(|_| INVALID)?;
    if header.version != 1 {
        return Err(INVALID.into());
    }
    header.pool()?;
    Ok(header)
}

pub struct Item {
    pub journal: bool,
    pub path: PathBuf,
    pub header: Option<Header>,
    pub size: u64,
    modified: Option<std::time::SystemTime>,
}
impl Item {
    pub fn check(&self) -> Result<(), String> {
        let metadata = fs::symlink_metadata(&self.path).map_err(error)?;
        if !metadata.is_file()
            || self.modified != metadata.modified().ok()
            || self.size != metadata.len()
        {
            return Err("记录已更改，请刷新".into());
        }
        Ok(())
    }
    pub fn play(&self) -> Result<Replay, String> {
        self.check()?;
        if self.size > LIMIT {
            return Err(INVALID.into());
        }
        if self.journal {
            let (region, frames) = ptcg_pair::records::replay(&self.path)
                .map_err(|_| tr("房主日志不完整或校验失败"))?;
            let mut frames = frames.into_iter();
            let mut history = History::open(frames.next().ok_or(INVALID)?);
            let mut log = Vec::new();
            for mut packet in frames {
                log.push(packet.line.take().ok_or(INVALID)?);
                history.push(packet)?;
            }
            history.seek(0);
            let header = Header {
                version: 1,
                mode: Mode::Pair,
                region,
                names: ["我方".into(), "好友".into()],
                decks: Default::default(),
                date: String::new(),
                digest: String::new(),
            };
            return Ok(Replay {
                header,
                history,
                log,
                other: Vec::new(),
                logs: Default::default(),
            });
        }
        let mut file = BufReader::new(File::open(&self.path).map_err(error)?.take(LIMIT + 1));
        let header = read_header(&mut file)?;
        let catalog = catalog(header.pool()?)?;
        if ptcg_pair::records::catalog_digest(catalog)? != header.digest {
            return Err(INVALID.into());
        }
        let mut history: Option<History> = None;
        let mut log = Vec::new();
        let mut other = Vec::new();
        let mut logs: [Vec<String>; 2] = Default::default();
        for (index, row) in file.lines().enumerate() {
            let Step { packet, angle } =
                serde_json::from_str(&row.map_err(error)?).map_err(|_| INVALID)?;
            let n = catalog.cards.len();
            ptcg_pair::recorded_frame(&packet, index, n)?;
            let viewer = num(&packet.frame.view["viewer"]);
            if header.mode == Mode::Watch {
                let a = angle.ok_or(INVALID)?;
                let extra = PeerFrame {
                    revision: index,
                    frame: a.other,
                    routes: vec![],
                    line: None,
                    selected: None,
                };
                ptcg_pair::recorded_frame(&extra, index, n)?;
                if num(&extra.frame.view["viewer"]) == viewer {
                    return Err(INVALID.into());
                }
                other.push(extra.frame);
                if index > 0 {
                    for (target, line) in logs.iter_mut().zip(a.lines) {
                        target.push(line.ok_or(INVALID)?);
                    }
                }
            } else if viewer != 0 || angle.is_some() {
                return Err(INVALID.into());
            }
            if let Some(history) = history.as_mut() {
                if !history.frame().view["outcome"].is_null() {
                    return Err(INVALID.into());
                }
                log.push(packet.line.clone().ok_or(INVALID)?);
                history.push(packet)?;
            } else {
                history = Some(History::open(packet));
            }
        }
        let mut history = history.ok_or(INVALID)?;
        history.seek(0);
        Ok(Replay {
            header,
            history,
            log,
            other,
            logs,
        })
    }
}

pub fn list_records(dir: &Path, journal: bool) -> Result<Vec<Item>, String> {
    if !dir.exists() {
        return Ok(Vec::new());
    }
    let mut items = vec![];
    for entry in fs::read_dir(dir).map_err(error)?.flatten() {
        let path = entry.path();
        let name = entry.file_name();
        let name = name.to_string_lossy();
        let matches = if journal {
            name.strip_prefix("pair-")
                .and_then(|s| s.strip_suffix(".jsonl"))
                .is_some_and(|id| {
                    id.len() == 22
                        && id
                            .bytes()
                            .all(|b| b.is_ascii_alphanumeric() || b == b'_' || b == b'-')
                })
        } else {
            name.starts_with("match-") && name.ends_with(".ptcgr")
        };
        if !matches {
            continue;
        }
        let Ok(m) = fs::symlink_metadata(&path) else {
            continue;
        };
        if !m.is_file() {
            continue;
        }
        let header = if journal {
            None
        } else {
            File::open(&path)
                .ok()
                .and_then(|f| read_header(&mut BufReader::new(f)).ok())
        };
        items.push(Item {
            journal,
            path,
            header,
            size: m.len(),
            modified: m.modified().ok(),
        });
    }
    items.sort_unstable_by_key(|i| std::cmp::Reverse(i.modified));
    Ok(items)
}
