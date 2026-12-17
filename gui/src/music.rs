//! Decode on a worker. Only complete loops reach the real-time mixer.
use super::*;
use std::{collections::BTreeMap, fs, io::ErrorKind, path::Path};
use symphonia::core::{
    audio::SampleBuffer, codecs::DecoderOptions, errors::Error, formats::FormatOptions,
    io::MediaSourceStream, meta::MetadataOptions, probe::Hint,
};

pub struct Track {
    pub rate: u32,
    pub samples: Vec<f32>,
}
pub fn directory(root: &Path) -> PathBuf {
    cardlab::library::user_root(root).join("mods/bgm")
}
pub fn tracks(root: &Path) -> BTreeMap<String, PathBuf> {
    let mut out = BTreeMap::new();
    for dir in [root.join("mods/bgm"), directory(root)] {
        for entry in fs::read_dir(dir).into_iter().flatten().flatten() {
            let path = entry.path();
            let Some(ext) = path.extension().and_then(|p| p.to_str()) else {
                continue;
            };
            if !matches!(
                ext.to_ascii_lowercase().as_str(),
                "wav" | "flac" | "mp3" | "ogg" | "oga"
            ) {
                continue;
            }
            if entry.file_type().is_ok_and(|t| t.is_file())
                && let Ok(name) = entry.file_name().into_string()
            {
                out.insert(name, path);
            }
        }
    }
    out
}
pub fn decode(path: &Path) -> Option<Track> {
    let input = fs::File::open(path).ok()?;
    let mut hint = Hint::new();
    hint.with_extension(path.extension()?.to_str()?);
    let stream = MediaSourceStream::new(Box::new(input), Default::default());
    let mut reader = symphonia::default::get_probe()
        .format(
            &hint,
            stream,
            &FormatOptions {
                enable_gapless: true,
                ..Default::default()
            },
            &MetadataOptions::default(),
        )
        .ok()?
        .format;
    let stream = reader.default_track()?;
    let id = stream.id;
    let mut decoder = symphonia::default::get_codecs()
        .make(&stream.codec_params, &DecoderOptions::default())
        .ok()?;
    let mut samples = Vec::new();
    let mut rate = 0;
    loop {
        let packet = match reader.next_packet() {
            Ok(p) if p.track_id() != id => continue,
            Ok(p) => p,
            Err(Error::IoError(e)) if e.kind() == ErrorKind::UnexpectedEof => break,
            Err(_) => return None,
        };
        let block = decoder.decode(&packet).ok()?;
        let spec = *block.spec();
        if spec.rate == 0 || (rate != 0 && rate != spec.rate) || spec.channels.count() == 0 {
            return None;
        }
        rate = spec.rate;
        if samples.len() + block.frames() > 48_000_000 {
            return None;
        }
        let mut buf = SampleBuffer::<f32>::new(block.capacity() as u64, spec);
        buf.copy_interleaved_ref(block);
        for frame in buf.samples().chunks_exact(spec.channels.count()) {
            let value = frame.iter().sum::<f32>() / frame.len() as f32;
            if !value.is_finite() {
                return None;
            }
            samples.push(value.clamp(-1., 1.));
        }
    }
    (!samples.is_empty()).then_some(Track { rate, samples })
}
impl Desktop {
    pub(super) fn music_panel(&self, cx: &mut Cx) -> gpui::Div {
        let mut list = scroll("bgm-list").gap_2();
        for (i, name) in self.songs.iter().enumerate() {
            let on = name == &self.prefs.music;
            list = list.child(
                hit(cx, Cmd::Set(Setting::Song(Some(i))))
                    .flex()
                    .items_center()
                    .h(px(46.))
                    .flex_shrink_0()
                    .rounded(px(8.))
                    .px_3()
                    .gap_3()
                    .bg(rgb(if on { skin().mint } else { skin().raised }))
                    .hover(|d| d.opacity(0.82))
                    .child(bold(
                        if on {
                            "▶".into()
                        } else {
                            format!("{:02}", i + 1)
                        },
                        13.,
                        skin().teal,
                    ))
                    .child(bold(name, 14., skin().ink).truncate())
                    .child(spacer())
                    .when(on, |d| d.child(label("已选择", 12., skin().teal))),
            );
        }
        let mut level = row().gap_2().child(bold("音乐音量", 14., skin().ink));
        for n in [0, 10, 20, 30, 40, 50, 60, 70, 80, 90, 100] {
            level = level.child(
                option(
                    cx,
                    format!("{n}"),
                    Cmd::Set(Setting::MusicLevel(n)),
                    self.prefs.music_level == n,
                )
                .px(px(8.)),
            )
        }
        col()
            .flex_1()
            .px_5()
            .pb_4()
            .gap_3()
            .child(
                row()
                    .gap_2()
                    .child(bold("背景音乐", 18., skin().ink))
                    .child(spacer())
                    .child(option(
                        cx,
                        "关闭音乐",
                        Cmd::Set(Setting::Song(None)),
                        self.prefs.music.is_empty(),
                    ))
                    .child(button(
                        cx,
                        "打开目录",
                        Cmd::Set(Setting::MusicDir),
                        Tone::Dark,
                    ))
                    .child(button(
                        cx,
                        "刷新",
                        Cmd::Set(Setting::Tab(Section::Music)),
                        Tone::Dark,
                    )),
            )
            .child(level)
            .child(label(
                "将 MP3、WAV、FLAC 或 OGG Vorbis 放进目录，刷新后选择。",
                13.,
                skin().muted,
            ))
            .when(self.prefs.mute || self.prefs.volume[0] == 0, |d| {
                d.child(label("总音量已静音", 13., skin().gold))
            })
            .when(!self.prefs.mute && !self.audio.available(), |d| {
                d.child(label("未找到音频输出设备", 13., skin().gold))
            })
            .when(self.audio.music_failed(), |d| {
                d.child(label(
                    "音乐读取失败，请检查文件格式或长度。",
                    13.,
                    skin().danger,
                ))
            })
            .child(list)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn load_a_local_track_without_a_bundled_music_pack() {
        let root = std::env::temp_dir().join(format!("ptcg-music-{:016x}", rand::random::<u64>()));
        assert!(tracks(&root).is_empty());
        let dir = directory(&root);
        fs::create_dir_all(&dir).unwrap();
        // Eight milliseconds of mono 16-bit PCM at 8 kHz.
        let mut wav = b"RIFF\xa4\0\0\0WAVEfmt \x10\0\0\0\x01\0\x01\0\x40\x1f\0\0\x80\x3e\0\0\x02\0\x10\0data\x80\0\0\0".to_vec();
        for i in 0..64i16 {
            wav.extend((i * 256).to_le_bytes());
        }
        fs::write(dir.join("test.wav"), wav).unwrap();
        fs::write(dir.join("ignore.txt"), b"text").unwrap();
        let songs = tracks(&root);
        assert_eq!(songs.len(), 1);
        let track = decode(&songs["test.wav"]).unwrap();
        assert_eq!(track.rate, 8000);
        assert_eq!(track.samples.len(), 64);
        assert!(track.samples.iter().any(|x| x.abs() > 0.1));
        fs::remove_dir_all(root).unwrap();
    }
}
