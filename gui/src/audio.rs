//! Self-contained foley. Synthesize the sound bank once at device sample rate.
//! The audio callback only mixes precomputed waves, never blocks on the UI,
//! and never touches the match RNG or the disk.
use super::*;
use cpal::{
    FromSample, SampleFormat, SizedSample, Stream, StreamConfig,
    traits::{DeviceTrait, HostTrait, StreamTrait},
};
use std::sync::{
    Arc,
    atomic::{AtomicBool, Ordering},
};
use std::{
    f32::consts::TAU,
    sync::mpsc::{Receiver, SyncSender, sync_channel},
};

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
#[repr(usize)]
pub enum Sound {
    Tap,
    Coin,
    Dice,
    Draw,
    Play,
    Energy,
    Equip,
    Trainer,
    Stadium,
    Evolution,
    Power,
    Heal,
    Status,
    Strike,
    Hit,
    Knockout,
    Prize,
    Victory,
    Defeat,
    Switch,
}
use Sound::*;
const BANK: [Sound; 20] = [
    Tap, Coin, Dice, Draw, Play, Energy, Equip, Trainer, Stadium, Evolution, Power, Heal, Status,
    Strike, Hit, Knockout, Prize, Victory, Defeat, Switch,
];

impl Sound {
    fn channel(self) -> usize {
        match self {
            Tap | Dice | Coin => 3,
            Draw | Play | Energy | Equip | Trainer | Stadium | Evolution | Prize | Switch => 1,
            _ => 2,
        }
    }
    pub fn toss(die: bool) -> Self {
        if die { Dice } else { Coin }
    }
}

fn synth(sound: Sound, rate: usize) -> Vec<f32> {
    let mut out = vec![0.; rate * 2];
    let mut end = 0;
    let mut seed = 0x78ef4523u32;
    // Exponential pitch bend, percussive attack, and a band-limited noise
    // layer. Short delayed grains make the paper and hard-surface sounds.
    let mut grain = |start: f32, len: f32, f0: f32, f1: f32, noise: f32, level: f32| {
        let start = (start * rate as f32) as usize;
        let n = (rate as f32 * len) as usize;
        let mut phase = 0.;
        let (mut lo, mut hi) = (0., 0.);
        for (i, v) in out.iter_mut().skip(start).take(n).enumerate() {
            let t = i as f32 / n as f32;
            let hz = f1 + (f0 - f1) * (-t * 6.).exp();
            phase += hz * TAU / rate as f32;
            seed ^= seed << 13;
            seed ^= seed >> 17;
            seed ^= seed << 5;
            let white = seed as i32 as f32 / i32::MAX as f32;
            hi += (white - hi) * (hz * 8. / rate as f32).min(1.);
            lo += (hi - lo) * (hz * 1.6 / rate as f32).min(1.);
            let wave = phase.sin() + 0.15 * (2.01 * phase).sin();
            let env = (i as f32 / (rate as f32 * 0.002)).min(1.) * (1. - t).powi(3);
            *v += level * env * ((1. - noise) * wave + noise * (hi - lo) * 2.5);
        }
        end = end.max(start + n);
    };
    match sound {
        Tap => grain(0., 0.064, 1080., 590., 0.16, 0.24),
        Coin => {
            for (t, g) in [(0., 0.16), (0.38, 0.13), (0.47, 0.08), (0.53, 0.05)] {
                grain(t, 0.28, 2860., 2790., 0.05, g);
                grain(t, 0.21, 4520., 4400., 0.04, g * 0.48);
                grain(t, 0.09, 1650., 1570., 0.48, g * 0.7);
            }
        }
        Dice => {
            for (t, f, g) in [
                (0., 546., 0.36),
                (0.12, 447., 0.42),
                (0.235, 610., 0.4),
                (0.32, 428., 0.36),
                (0.39, 395., 0.27),
                (0.45, 516., 0.17),
                (0.49, 397., 0.11),
            ] {
                grain(t, 0.082, f * 2.1, f, 0.48, g);
                grain(t, 0.11, 237., 110., 0.18, g * 0.65);
            }
        }
        Draw | Switch => {
            for i in 0..6 {
                let k = i as f32;
                grain(
                    k * 0.013,
                    0.078,
                    1500. + 560. * k,
                    670.,
                    1.,
                    0.055 + k * 0.018,
                );
            }
            grain(0.107, 0.047, 960., 235., 0.72, 0.18);
            if sound == Switch {
                grain(0.16, 0.21, 3200., 300., 1., 0.35);
            }
        }
        Play | Equip | Trainer | Stadium => {
            grain(0., 0.14, 410., 72., 0.27, 0.51);
            grain(0., 0.11, 4350., 945., 1., 0.17);
            match sound {
                Equip => {
                    grain(0.047, 0.14, 2310., 1970., 0.13, 0.22);
                    grain(0.093, 0.21, 1290., 980., 0.1, 0.2);
                }
                Stadium => {
                    grain(0.08, 0.57, 184., 147., 0.04, 0.22);
                    grain(0.18, 0.48, 440., 440., 0., 0.18);
                }
                Trainer => grain(0.05, 0.25, 4700., 1120., 0.88, 0.17),
                _ => {}
            }
        }
        Strike => {
            grain(0., 0.31, 380., 4200., 1., 0.55);
            grain(0.043, 0.19, 123., 670., 0.22, 0.25);
        }
        Hit | Knockout => {
            grain(0., 0.32, 235., 44., 0.1, 0.79);
            grain(0., 0.2, 3840., 165., 1., 0.44);
            if sound == Knockout {
                grain(0.085, 0.61, 128., 41., 0.13, 0.51);
                for i in 0..9 {
                    let x = i as f32;
                    grain(
                        0.065 + 0.024 * x,
                        0.16,
                        3800. - x * 250.,
                        1930. - x * 120.,
                        0.5,
                        0.14,
                    );
                }
            }
        }
        Status => {
            for i in 0..3 {
                grain(i as f32 * 0.08, 0.16, 820., 253., 0.19, 0.22);
            }
        }
        _ => {
            let (notes, interval): (&[f32], _) = match sound {
                Prize => (&[784., 988., 1318., 1568.], 0.069),
                Energy => (&[494., 740., 988.], 0.048),
                Evolution => (&[330., 494., 659., 988., 1318.], 0.07),
                Power => (&[622., 932., 1244.], 0.082),
                Heal => (&[659., 784., 988., 1318.], 0.098),
                Victory => (&[392., 523., 659., 784., 1046., 784., 1046., 1318.], 0.142),
                Defeat => (&[349., 311., 262., 196.], 0.187),
                _ => unreachable!(),
            };
            for (i, &note) in notes.iter().enumerate() {
                let start = i as f32 * interval;
                grain(start, 0.49, note * 0.995, note, 0., 0.2);
                grain(start, 0.34, note * 2.01, note * 2.01, 0., 0.05);
                if matches!(sound, Victory | Defeat) {
                    grain(start, 0.68, note / 2., note / 2., 0., 0.16);
                }
            }
        }
    }
    out.truncate(end);
    out
}

enum Msg {
    Play(Sound, usize),
    Levels([u8; 4]),
    Stop,
    Track(Option<music::Track>),
    MusicLevel(u8),
}
struct Voice {
    sound: Sound,
    index: isize,
}
struct Mixer {
    rate: usize,
    waves: Vec<Vec<f32>>,
    voices: Vec<Voice>,
    levels: [f32; 4],
    track: Option<music::Track>,
    position: f64,
    music_level: f32,
}

impl Mixer {
    fn new(rate: usize) -> Self {
        Self {
            rate,
            waves: BANK.map(|s| synth(s, rate)).into(),
            voices: Vec::with_capacity(24),
            levels: [0.; 4],
            track: None,
            position: 0.,
            music_level: 0.,
        }
    }
    fn command(&mut self, msg: Msg) {
        match msg {
            Msg::Levels(v) => {
                self.levels = v.map(|u| u.min(100) as f32 / 100.);
                if v[0] == 0 {
                    self.voices.clear();
                }
            }
            Msg::Track(t) => {
                self.track = t;
                self.position = 0.;
            }
            Msg::MusicLevel(n) => self.music_level = n.min(100) as f32 / 100.,
            Msg::Stop => self.voices.clear(),
            Msg::Play(sound, delay) => {
                if self.voices.len() >= 24 {
                    self.voices.remove(0);
                }
                self.voices.push(Voice {
                    sound,
                    index: -((delay * self.rate / 1000) as isize),
                });
            }
        }
    }
    fn render(&mut self) -> Option<f32> {
        (!self.voices.is_empty() || self.track.is_some()).then(|| self.next())
    }
    fn next(&mut self) -> f32 {
        let mut mix = 0.;
        if let Some(track) = &self.track {
            let n = track.samples.len();
            let i = (self.position as usize) % n;
            let t = self.position.fract() as f32;
            mix +=
                self.music_level * (track.samples[i] * (1. - t) + track.samples[(i + 1) % n] * t);
            self.position = (self.position + track.rate as f64 / self.rate as f64) % (n as f64);
        }
        self.voices.retain_mut(|v| {
            let wave = &self.waves[v.sound as usize];
            if v.index >= 0 {
                mix += wave[v.index as usize] * self.levels[v.sound.channel()];
            }
            v.index += 1;
            v.index < wave.len() as isize
        });
        (mix * self.levels[0]).tanh()
    }
}

fn output<T: SizedSample + FromSample<f32>>(
    device: &cpal::Device,
    config: &StreamConfig,
    rx: Receiver<Msg>,
    failed: Arc<AtomicBool>,
) -> Option<Stream> {
    let channels = usize::from(config.channels);
    let mut mixer = Mixer::new(config.sample_rate.0 as usize);
    let stream = device
        .build_output_stream(
            config,
            move |data: &mut [T], _| {
                while let Ok(msg) = rx.try_recv() {
                    mixer.command(msg);
                }
                for frame in data.chunks_mut(channels) {
                    frame.fill_with(|| T::from_sample(0.));
                    if let Some(sample) = mixer.render() {
                        for v in frame.iter_mut().take(2) {
                            *v = T::from_sample(sample);
                        }
                    }
                }
            },
            move |e| {
                if !failed.swap(true, Ordering::Relaxed) {
                    eprintln!("Audio output: {e}");
                }
            },
            None,
        )
        .ok()?;
    stream.play().ok()?;
    Some(stream)
}

#[derive(Default)]
pub struct Audio(
    Option<(SyncSender<Msg>, Stream)>,
    Arc<AtomicBool>,
    Arc<AtomicBool>,
    Arc<std::sync::atomic::AtomicUsize>,
);
impl Audio {
    pub fn open(p: &Prefs) -> Self {
        let mut device = Self::default();
        if !p.mute {
            device.connect();
        }
        device.levels(p);
        device.select_music(p);
        device
    }
    fn connect(&mut self) {
        let Some(device) = cpal::default_host().default_output_device() else {
            return;
        };
        let Ok(config) = device.default_output_config() else {
            return;
        };
        let (tx, rx) = sync_channel(96);
        let stream = match config.sample_format() {
            SampleFormat::F32 => output::<f32>(&device, &config.config(), rx, self.1.clone()),
            SampleFormat::I16 => output::<i16>(&device, &config.config(), rx, self.1.clone()),
            SampleFormat::I32 => output::<i32>(&device, &config.config(), rx, self.1.clone()),
            SampleFormat::U16 => output::<u16>(&device, &config.config(), rx, self.1.clone()),
            _ => None,
        };
        self.0 = stream.map(|s| (tx, s));
    }
    pub fn available(&self) -> bool {
        self.0.is_some() && !self.1.load(Ordering::Relaxed)
    }
    pub fn release_failed_device(&mut self) {
        if self.1.load(Ordering::Relaxed) {
            self.0 = None;
        }
    }
    fn send(&self, msg: Msg) {
        if let Some((tx, _)) = &self.0 {
            let _ = tx.try_send(msg);
        }
    }
    pub fn levels(&mut self, p: &Prefs) {
        if p.mute {
            self.0 = None;
            return;
        }
        self.send(Msg::Levels(p.volume));
        self.send(Msg::MusicLevel(p.music_level));
    }
    pub fn music_failed(&self) -> bool {
        self.2.load(Ordering::Acquire)
    }
    pub fn select_music(&self, p: &Prefs) {
        let Some((tx, _)) = &self.0 else { return };
        let generation = self.3.clone();
        let token = generation.fetch_add(1, Ordering::AcqRel) + 1;
        self.2.store(false, Ordering::Release);
        self.send(Msg::Track(None));
        if p.music.is_empty() {
            return;
        }
        let name = p.music.clone();
        let tx = tx.clone();
        let failed = self.2.clone();
        std::thread::spawn(move || {
            let songs = music::tracks(&cardlab::library::project_root());
            let music = songs.get(&name).and_then(|path| music::decode(path));
            if generation.load(Ordering::Acquire) == token {
                failed.store(music.is_none(), Ordering::Release);
                let _ = tx.try_send(Msg::Track(music));
            }
        });
    }
    pub fn play(&self, s: Sound) {
        self.after(s, 0);
    }
    pub fn after(&self, s: Sound, delay: usize) {
        self.send(Msg::Play(s, delay));
    }
    pub fn stop(&self) {
        self.send(Msg::Stop);
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn all_clips_have_finite_nonzero_output_and_mute_clears_delays() {
        let mut m = Mixer::new(48000);
        for (i, clip) in m.waves.iter().enumerate() {
            assert_eq!(BANK[i] as usize, i);
            assert!(clip.iter().all(|x| x.is_finite()));
            assert!(clip.iter().any(|x| x.abs() > 0.02));
        }
        m.command(Msg::Levels([100, 100, 0, 100]));
        m.command(Msg::Play(Hit, 0));
        assert!((0..1024).all(|_| m.next() == 0.));
        m.command(Msg::Play(Draw, 1));
        assert!((0..48).all(|_| m.next() == 0.));
        assert!((0..1024).any(|_| m.next() != 0.));
        m.command(Msg::Levels([0; 4]));
        assert!(m.voices.is_empty());
    }

    #[test]
    fn background_music_keeps_playing_without_sfx_and_survives_sfx_stop() {
        let mut m = Mixer::new(48000);
        m.command(Msg::Levels([100, 100, 100, 100]));
        m.command(Msg::MusicLevel(50));
        m.command(Msg::Track(Some(music::Track {
            rate: 48000,
            samples: vec![0.2, 0.4, 0.6, 0.8],
        })));
        assert!(m.voices.is_empty());
        let first: Vec<_> = (0..6).filter_map(|_| m.render()).collect();
        assert_eq!(first.len(), 6);
        assert!(first.iter().all(|&s| s > 0.));
        let pos_before_sfx = m.position;
        m.command(Msg::Play(Tap, 0));
        let _ = m.render();
        m.command(Msg::Stop);
        assert!(m.voices.is_empty());
        assert!(m.track.is_some());
        assert!(m.position > pos_before_sfx);
        assert!(m.render().is_some_and(|s| s > 0.));
    }
}
