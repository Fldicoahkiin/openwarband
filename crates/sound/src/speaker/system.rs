//! The device that the system prefers, by way of [cpal](https://github.com/RustAudio/cpal).

use super::{Line, Opened};
use crate::{Error, Result};
use cpal::{
    FromSample, OutputCallbackInfo, SampleFormat, SizedSample, Stream, StreamConfig,
    traits::{DeviceTrait, HostTrait, StreamTrait},
};
use std::time::Duration;

fn error(error: cpal::Error) -> Error {
    Error::Device(error.to_string())
}

pub fn open(line: &Line) -> Result<Opened> {
    let host = cpal::default_host();
    let device = host.default_output_device();
    let device = device.ok_or_else(|| Error::Device("the system has no device for it".into()))?;
    let wanted = device.default_output_config().map_err(error)?;
    let config = wanted.config();
    let rate = config.sample_rate;
    {
        let mut desk = line.desk.lock().unwrap_or_else(|poisoned| poisoned.into_inner());
        desk.mixer.set_rate(rate);
    }
    let build = match wanted.sample_format() {
        SampleFormat::F32 => stream::<f32>,
        SampleFormat::F64 => stream::<f64>,
        SampleFormat::I16 => stream::<i16>,
        SampleFormat::I24 => stream::<cpal::I24>,
        SampleFormat::I32 => stream::<i32>,
        SampleFormat::U8 => stream::<u8>,
        SampleFormat::U16 => stream::<u16>,
        other => return Err(Error::Device(format!("the device wants samples as {other}"))),
    };
    let stream = build(&device, config, line.clone()).map_err(error)?;
    stream.play().map_err(error)?;
    let name = device.description().map(|about| about.name().to_owned());
    Ok(Opened { name: name.unwrap_or_default(), rate, stream: Box::new(stream) })
}

fn stream<T: SizedSample + FromSample<f32>>(
    device: &cpal::Device,
    config: StreamConfig,
    line: Line,
) -> Result<Stream, cpal::Error> {
    let channels = usize::from(config.channels);
    let gone = line.clone();
    let feed = move |out: &mut [T], info: &OutputCallbackInfo| {
        let time = info.timestamp();
        let delay = time.playback.checked_duration_since(time.callback);
        line.feed(out, channels, delay.unwrap_or(Duration::ZERO), T::from_sample);
    };
    let lost = move |error: cpal::Error| match error.kind() {
        // Told for information; the device goes on.
        cpal::ErrorKind::Xrun
        | cpal::ErrorKind::RealtimeDenied
        | cpal::ErrorKind::DeviceChanged => {}
        _ => gone.lose(error.to_string()),
    };
    device.build_output_stream(config, feed, lost, None)
}
