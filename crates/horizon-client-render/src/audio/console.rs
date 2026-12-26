//! Sound on a PlayStation 5 (docs/ps5.md), in the shape of what `audio` uses of cpal, which has no
//! backend for it. There is one output, the title's main one: the system plays it on whatever the player
//! chose, the television, a controller's headphones or a headset, and moves it when that changes.
use horizon_ps5_audio::{CHANNELS, GRAIN, Output, RATE};
use std::fmt;
use std::sync::Arc;
use std::sync::atomic::{AtomicBool, Ordering};
use std::thread::JoinHandle;
use std::time::Duration;

const NAME: &str = "PlayStation 5";
/// Refusals one after another before the output is given up, and opened again by the game.
const GIVE_UP: u32 = 50;

#[derive(Debug)]
pub struct Refused(String);
pub type BuildStreamError = Refused;
impl fmt::Display for Refused {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(&self.0)
    }
}
impl std::error::Error for Refused {}

#[derive(Debug)]
pub enum StreamError {
    DeviceNotAvailable,
}
impl fmt::Display for StreamError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str("the console takes no more sound")
    }
}

/// What cpal lists; the console's is [`SampleFormat::I16`].
#[derive(Clone, Copy, Debug, PartialEq)]
#[allow(dead_code)]
pub enum SampleFormat {
    I8,
    I16,
    I32,
    U8,
    U16,
    U32,
    F32,
    F64,
    /// cpal says there can be more.
    Other,
}
impl fmt::Display for SampleFormat {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "{self:?}")
    }
}

pub trait FromSample<S> {
    fn from_sample(sample: S) -> Self;
}
pub trait SizedSample: Copy + Default + Send + 'static {
    /// As the console plays it.
    fn played(self) -> i16;
}
macro_rules! samples {
    ($($type:ty, $from:expr, $played:expr;)*) => {$(
        impl SizedSample for $type {
            fn played(self) -> i16 {
                let played: fn(Self) -> i16 = $played;
                played(self)
            }
        }
        impl FromSample<f32> for $type {
            fn from_sample(sample: f32) -> Self {
                let from: fn(f32) -> Self = $from;
                from(sample)
            }
        }
    )*};
}
// `audio` fills any format of cpal's; the console's is the only one that is ever played.
samples! {
    i8, |s| (s * 128.0) as i8, |s| i16::from(s) << 8;
    i16, |s| (s * 32_768.0) as i16, |s| s;
    i32, |s| (f64::from(s) * 2_147_483_648.0) as i32, |s| (s >> 16) as i16;
    u8, |s| (s * 128.0 + 128.0) as u8, |s| (i16::from(s) - 128) << 8;
    u16, |s| (s * 32_768.0 + 32_768.0) as u16, |s| (i32::from(s) - 32_768) as i16;
    u32, |s| (f64::from(s) * 2_147_483_648.0 + 2_147_483_648.0) as u32, |s| ((s >> 16) as i32 - 32_768) as i16;
    f32, |s| s, |s| (s * 32_768.0) as i16;
    f64, f64::from, |s| (s * 32_768.0) as i16;
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct SampleRate(pub u32);
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum BufferSize {
    Default,
    Fixed(#[allow(dead_code)] u32),
}
#[allow(dead_code)]
pub enum SupportedBufferSize {
    Range { min: u32, max: u32 },
    Unknown,
}
#[derive(Clone, Debug, PartialEq)]
pub struct StreamConfig {
    pub buffer_size: BufferSize,
}
pub struct SupportedStreamConfig;
impl SupportedStreamConfig {
    pub fn channels(&self) -> u16 {
        CHANNELS as u16
    }
    pub fn sample_rate(&self) -> SampleRate {
        SampleRate(RATE)
    }
    pub fn sample_format(&self) -> SampleFormat {
        SampleFormat::I16
    }
    pub fn buffer_size(&self) -> &SupportedBufferSize {
        &SupportedBufferSize::Range {
            min: GRAIN as u32,
            max: GRAIN as u32,
        }
    }
    pub fn config(&self) -> StreamConfig {
        StreamConfig {
            buffer_size: BufferSize::Default,
        }
    }
}

pub struct Host;
pub struct Device;
pub fn default_host() -> Host {
    Host
}

impl Host {
    pub fn id(&self) -> HostId {
        HostId
    }
}
pub struct HostId;
impl HostId {
    pub fn name(&self) -> &'static str {
        NAME
    }
}

pub mod traits {
    use super::*;

    pub trait HostTrait {
        fn default_output_device(&self) -> Option<Device>;
        fn output_devices(&self) -> Result<std::option::IntoIter<Device>, Refused>;
    }
    impl HostTrait for Host {
        fn default_output_device(&self) -> Option<Device> {
            Some(Device)
        }
        fn output_devices(&self) -> Result<std::option::IntoIter<Device>, Refused> {
            Ok(Some(Device).into_iter())
        }
    }

    pub trait DeviceTrait {
        fn name(&self) -> Result<String, Refused>;
        fn default_output_config(&self) -> Result<SupportedStreamConfig, Refused>;
        fn build_output_stream<T: SizedSample>(
            &self,
            config: &StreamConfig,
            fill: impl FnMut(&mut [T], &()) + Send + 'static,
            failed: impl FnMut(StreamError) + Send + 'static,
            timeout: Option<Duration>,
        ) -> Result<Stream, Refused>;
    }
    impl DeviceTrait for Device {
        fn name(&self) -> Result<String, Refused> {
            Ok(NAME.into())
        }
        fn default_output_config(&self) -> Result<SupportedStreamConfig, Refused> {
            Ok(SupportedStreamConfig)
        }
        fn build_output_stream<T: SizedSample>(
            &self,
            _: &StreamConfig,
            fill: impl FnMut(&mut [T], &()) + Send + 'static,
            failed: impl FnMut(StreamError) + Send + 'static,
            _: Option<Duration>,
        ) -> Result<Stream, Refused> {
            Stream::open(fill, failed)
        }
    }

    pub trait StreamTrait {
        fn play(&self) -> Result<(), Refused>;
    }
    impl StreamTrait for Stream {
        /// It has since it was opened.
        fn play(&self) -> Result<(), Refused> {
            Ok(())
        }
    }
}

/// Plays until it is dropped.
pub struct Stream {
    playing: Arc<AtomicBool>,
    thread: Option<JoinHandle<()>>,
}

impl Stream {
    fn open<T: SizedSample>(
        mut fill: impl FnMut(&mut [T], &()) + Send + 'static,
        mut failed: impl FnMut(StreamError) + Send + 'static,
    ) -> Result<Self, Refused> {
        let mut output = Output::open().map_err(Refused)?;
        let playing = Arc::new(AtomicBool::new(true));
        let wanted = playing.clone();
        let thread = std::thread::Builder::new()
            .name("Sound".into())
            .spawn(move || {
                let mut samples = vec![T::default(); GRAIN * CHANNELS];
                let mut refused = 0;
                while wanted.load(Ordering::Relaxed) {
                    fill(&mut samples, &());
                    let played = output.play(|grain| {
                        for (to, from) in grain.iter_mut().zip(&samples) {
                            *to = from.played();
                        }
                    });
                    let Err(why) = played else {
                        refused = 0;
                        continue;
                    };
                    if refused == 0 {
                        eprintln!("sceAudioOutOutput: {why:#x}");
                    }
                    refused += 1;
                    if refused == GIVE_UP {
                        failed(StreamError::DeviceNotAvailable);
                        break;
                    }
                    std::thread::sleep(Duration::from_millis(10));
                }
            })
            .map_err(|e| Refused(e.to_string()))?;
        Ok(Self {
            playing,
            thread: Some(thread),
        })
    }
}

impl Drop for Stream {
    fn drop(&mut self) {
        self.playing.store(false, Ordering::Relaxed);
        if let Some(thread) = self.thread.take() {
            let _ = thread.join();
        }
    }
}
