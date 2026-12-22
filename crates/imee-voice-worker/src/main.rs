//! Imee's disposable Rust speech worker. It owns sherpa-onnx model lifetime
//! and microphone capture; neither the Rime engine nor the stable TSF bridge
//! links this native inference library.

#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]

mod service;

use imee_core::config::{AppPaths, VoiceSettings};
use imee_core::text_commit::{CommitIntent, TargetLease, commit_text_with_lease};
use imee_core::voice_local::{
    VoiceWorkerReply, inspect_model, install_sensevoice_model, install_streaming_model,
};
use sherpa_onnx::{
    OfflineRecognizer, OfflineRecognizerConfig, OfflineSenseVoiceModelConfig, OnlineRecognizer,
    OnlineRecognizerConfig, OnlineStream, OnlineTransducerModelConfig, Wave,
};
use std::path::{Path, PathBuf};
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};

struct Cli {
    command: String,
    flags: Vec<(String, Option<String>)>,
}

impl Cli {
    fn parse() -> Self {
        let mut it = std::env::args().skip(1);
        let command = it.next().unwrap_or_else(|| "serve".into());
        let mut flags = Vec::new();
        while let Some(arg) = it.next() {
            if let Some(rest) = arg.strip_prefix("--") {
                if let Some((k, v)) = rest.split_once('=') {
                    flags.push((k.to_string(), Some(v.to_string())));
                } else if matches!(
                    rest,
                    "home" | "dir" | "wav" | "max-seconds" | "listen-timeout" | "engine"
                ) {
                    flags.push((rest.to_string(), it.next()));
                } else {
                    flags.push((rest.to_string(), None));
                }
            }
        }
        Self { command, flags }
    }
    fn value(&self, key: &str) -> Option<&str> {
        self.flags
            .iter()
            .find(|(k, _)| k == key)
            .and_then(|(_, v)| v.as_deref())
    }
    fn paths(&self) -> AppPaths {
        self.value("home")
            .map(AppPaths::new)
            .unwrap_or_else(AppPaths::discover)
    }
    fn has(&self, key: &str) -> bool {
        self.flags.iter().any(|(k, _)| k == key)
    }
}

fn millis(d: Duration) -> f64 {
    d.as_secs_f64() * 1000.0
}

fn emit(reply: &VoiceWorkerReply) {
    println!(
        "{}",
        serde_json::to_string(reply).unwrap_or_else(|_| "{\"ok\":false}".into())
    );
}

fn normalized_voice(mut voice: VoiceSettings) -> VoiceSettings {
    if !matches!(voice.engine.as_str(), "auto" | "streaming" | "sensevoice") {
        voice.engine = "auto".into();
    }
    voice.num_threads = voice.num_threads.clamp(1, 32);
    voice.max_seconds = if voice.max_seconds.is_finite() {
        voice.max_seconds.clamp(2.0, 120.0)
    } else {
        20.0
    };
    voice.silence_ms = voice.silence_ms.clamp(200, 5000);
    voice.soft_endpoint_ms = if voice.soft_endpoint_ms == 0 {
        650
    } else {
        voice.soft_endpoint_ms.clamp(200, 3500)
    };
    voice.endpoint_silence_ms = if voice.endpoint_silence_ms == 0 {
        1600
    } else {
        voice
            .endpoint_silence_ms
            .clamp(voice.soft_endpoint_ms + 200, 6000)
    };
    voice.max_utterance_seconds =
        if voice.max_utterance_seconds.is_finite() && voice.max_utterance_seconds > 0.0 {
            voice.max_utterance_seconds.clamp(10.0, 600.0)
        } else {
            120.0
        };
    voice.speech_rms = if voice.speech_rms.is_finite() {
        voice.speech_rms.clamp(0.0005, 0.5)
    } else {
        0.012
    };
    if !matches!(
        voice.language.as_str(),
        "auto" | "zh" | "en" | "ja" | "ko" | "yue"
    ) {
        voice.language = "auto".into();
    }
    voice
}

enum Backend {
    Offline(OfflineRecognizer),
    Streaming(OnlineRecognizer),
}

struct Engine {
    backend: Backend,
    engine_name: &'static str,
    voice: VoiceSettings,
}

impl Engine {
    fn load(paths: &AppPaths) -> Result<(Self, f64), String> {
        let started = Instant::now();
        let settings = paths.load_settings().unwrap_or_default();
        let voice = normalized_voice(settings.voice);
        if !voice.enabled {
            return Err("本地语音输入已在 Imee 设置中关闭。".into());
        }
        let status = inspect_model(paths, &voice);
        if !status.ready {
            return Err(status.message);
        }
        let tokens = status.tokens.ok_or("缺少 tokens.txt")?;
        if status.engine == "streaming" {
            let dir = &status.directory;
            let encoder = dir.join("encoder.int8.onnx");
            let decoder = dir.join("decoder.onnx");
            let joiner = dir.join("joiner.int8.onnx");
            let mut config = OnlineRecognizerConfig::default();
            config.model_config.transducer = OnlineTransducerModelConfig {
                encoder: Some(path_string(&encoder)),
                decoder: Some(path_string(&decoder)),
                joiner: Some(path_string(&joiner)),
            };
            config.model_config.tokens = Some(path_string(&tokens));
            config.model_config.num_threads = voice.num_threads;
            config.model_config.provider = Some("cpu".into());
            config.model_config.debug = false;
            config.decoding_method = Some("greedy_search".into());
            config.max_active_paths = 4;
            // Imee owns the soft/hard endpoint policy from microphone energy
            // and silence timing; disable a second hidden model endpoint.
            config.enable_endpoint = false;
            let recognizer = OnlineRecognizer::create(&config).ok_or_else(|| {
                format!("sherpa-onnx 无法加载 X-ASR 流式模型：{}", encoder.display())
            })?;
            return Ok((
                Self {
                    backend: Backend::Streaming(recognizer),
                    engine_name: "streaming",
                    voice,
                },
                millis(started.elapsed()),
            ));
        }
        let model = status.model.ok_or("缺少模型文件")?;
        let mut config = OfflineRecognizerConfig::default();
        config.model_config.sense_voice = OfflineSenseVoiceModelConfig {
            model: Some(path_string(&model)),
            language: Some(voice.language.clone()),
            use_itn: voice.use_itn,
        };
        config.model_config.tokens = Some(path_string(&tokens));
        config.model_config.num_threads = voice.num_threads;
        config.model_config.provider = Some("cpu".into());
        config.model_config.debug = false;
        let recognizer = OfflineRecognizer::create(&config)
            .ok_or_else(|| format!("sherpa-onnx 无法加载 SenseVoice 模型：{}", model.display()))?;
        Ok((
            Self {
                backend: Backend::Offline(recognizer),
                engine_name: "sensevoice",
                voice,
            },
            millis(started.elapsed()),
        ))
    }

    fn new_stream(&self) -> Option<OnlineStream> {
        match &self.backend {
            Backend::Streaming(recognizer) => Some(recognizer.create_stream()),
            Backend::Offline(_) => None,
        }
    }

    fn feed_stream(&self, stream: &OnlineStream, samples_16k: &[f32]) -> String {
        let Backend::Streaming(recognizer) = &self.backend else {
            return String::new();
        };
        stream.accept_waveform(16000, samples_16k);
        while recognizer.is_ready(stream) {
            recognizer.decode(stream);
        }
        recognizer
            .get_result(stream)
            .map(|r| r.text.trim().to_string())
            .unwrap_or_default()
    }

    fn finish_stream(&self, stream: &OnlineStream) -> Result<String, String> {
        let Backend::Streaming(recognizer) = &self.backend else {
            return Err("当前不是流式模型".into());
        };
        stream.input_finished();
        while recognizer.is_ready(stream) {
            recognizer.decode(stream);
        }
        let text = recognizer
            .get_result(stream)
            .map(|r| r.text.trim().to_string())
            .unwrap_or_default();
        if text.is_empty() {
            Err("没有识别到可提交的文字，请靠近麦克风重试。".into())
        } else {
            Ok(text)
        }
    }

    fn decode(&self, sample_rate: i32, samples: &[f32]) -> Result<(String, f64), String> {
        let started = Instant::now();
        let text = match &self.backend {
            Backend::Offline(recognizer) => {
                let stream = recognizer.create_stream();
                stream.accept_waveform(sample_rate, samples);
                recognizer.decode(&stream);
                let result = stream
                    .get_result()
                    .ok_or_else(|| "SenseVoice 推理没有返回结果".to_string())?;
                result.text.trim().to_string()
            }
            Backend::Streaming(_) => {
                let stream = self.new_stream().ok_or("流式模型未加载")?;
                let pcm = if sample_rate == 16000 {
                    samples.to_vec()
                } else {
                    resample_linear(samples, sample_rate as u32, 16000)
                };
                self.feed_stream(&stream, &pcm);
                self.finish_stream(&stream)?
            }
        };
        if text.is_empty() {
            return Err("没有识别到可提交的文字，请靠近麦克风重试。".into());
        }
        Ok((text, millis(started.elapsed())))
    }
}

fn path_string(path: &Path) -> String {
    path.to_string_lossy().into_owned()
}

fn backend_name(engine: &str) -> String {
    if engine == "streaming" {
        "sherpa_onnx_x_asr_streaming_zipformer_int8_cpu".into()
    } else {
        "sherpa_onnx_sense_voice_cpu".into()
    }
}

fn run_transcribe_wav(cli: &Cli) -> Result<VoiceWorkerReply, String> {
    let paths = cli.paths();
    let wav = cli.value("wav").ok_or("--wav <单声道 WAV> 必填")?;
    let total = Instant::now();
    let (engine, load_ms) = Engine::load(&paths)?;
    let wave = Wave::read(wav).ok_or_else(|| format!("无法读取单声道 WAV：{wav}"))?;
    let audio_ms = wave.num_samples() as f64 / wave.sample_rate().max(1) as f64 * 1000.0;
    let (text, inference_ms) = engine.decode(wave.sample_rate(), wave.samples())?;
    Ok(VoiceWorkerReply {
        ok: true,
        text,
        backend: Some(if engine.engine_name == "streaming" {
            "sherpa_onnx_x_asr_streaming_zipformer_int8_cpu".into()
        } else {
            "sherpa_onnx_sense_voice_cpu".into()
        }),
        model_load_ms: Some(load_ms),
        inference_ms: Some(inference_ms),
        audio_ms: Some(audio_ms),
        rtf: Some(if audio_ms > 0.0 {
            inference_ms / audio_ms
        } else {
            0.0
        }),
        total_ms: Some(millis(total.elapsed())),
        ..Default::default()
    })
}

fn resample_linear(input: &[f32], from: u32, to: u32) -> Vec<f32> {
    if from == to || input.is_empty() {
        return input.to_vec();
    }
    let out_len = (input.len() as u64 * to as u64 / from as u64).max(1) as usize;
    let mut out = Vec::with_capacity(out_len);
    let step = from as f64 / to as f64;
    for i in 0..out_len {
        let pos = i as f64 * step;
        let idx = pos.floor() as usize;
        let frac = (pos - idx as f64) as f32;
        let a = input.get(idx).copied().unwrap_or(0.0);
        let b = input.get(idx + 1).copied().unwrap_or(a);
        out.push(a + (b - a) * frac);
    }
    out
}

fn append_input<T>(data: &[T], channels: usize, mono: &Arc<Mutex<Vec<f32>>>)
where
    T: cpal::Sample + cpal::SizedSample + Send + 'static,
    f32: cpal::FromSample<T>,
{
    if let Ok(mut out) = mono.lock() {
        for frame in data.chunks(channels.max(1)) {
            let sum: f32 = frame.iter().map(|s| s.to_sample::<f32>()).sum();
            out.push(sum / channels.max(1) as f32);
        }
    }
}

fn build_capture(
    device: &cpal::Device,
    config: &cpal::StreamConfig,
    format: cpal::SampleFormat,
    mono: &Arc<Mutex<Vec<f32>>>,
    errors: &Arc<Mutex<Option<String>>>,
) -> Result<cpal::Stream, String> {
    use cpal::traits::DeviceTrait;
    let channels = config.channels as usize;
    fn record(errors: &Arc<Mutex<Option<String>>>, e: cpal::StreamError) {
        if let Ok(mut slot) = errors.lock() {
            *slot = Some(e.to_string());
        }
    }
    let stream = match format {
        cpal::SampleFormat::F32 => {
            let sink = mono.clone();
            let errs = errors.clone();
            device.build_input_stream(
                config,
                move |data: &[f32], _| append_input(data, channels, &sink),
                move |e| record(&errs, e),
                None,
            )
        }
        cpal::SampleFormat::I16 => {
            let sink = mono.clone();
            let errs = errors.clone();
            device.build_input_stream(
                config,
                move |data: &[i16], _| append_input(data, channels, &sink),
                move |e| record(&errs, e),
                None,
            )
        }
        cpal::SampleFormat::U16 => {
            let sink = mono.clone();
            let errs = errors.clone();
            device.build_input_stream(
                config,
                move |data: &[u16], _| append_input(data, channels, &sink),
                move |e| record(&errs, e),
                None,
            )
        }
        cpal::SampleFormat::I32 => {
            let sink = mono.clone();
            let errs = errors.clone();
            device.build_input_stream(
                config,
                move |data: &[i32], _| append_input(data, channels, &sink),
                move |e| record(&errs, e),
                None,
            )
        }
        other => return Err(format!("当前音频设备采样格式 {other} 暂不支持")),
    };
    stream.map_err(|e| format!("无法打开麦克风输入流：{e}"))
}

fn choose_input_device(host: &cpal::Host, requested: Option<&str>) -> Result<cpal::Device, String> {
    use cpal::traits::{DeviceTrait, HostTrait};
    if let Some(wanted) = requested.filter(|s| !s.trim().is_empty()) {
        for device in host
            .input_devices()
            .map_err(|e| format!("无法枚举输入设备：{e}"))?
        {
            if device
                .name()
                .map(|name| name.eq_ignore_ascii_case(wanted.trim()))
                .unwrap_or(false)
            {
                return Ok(device);
            }
        }
        return Err(format!("找不到已配置的麦克风：{wanted}"));
    }
    host.default_input_device()
        .ok_or_else(|| "Windows 没有可用的默认麦克风输入设备".into())
}

fn run_listen(cli: &Cli) -> Result<VoiceWorkerReply, String> {
    use cpal::traits::{DeviceTrait, StreamTrait};
    let paths = cli.paths();
    let lease = if cli.has("commit") {
        Some(TargetLease::capture().ok_or_else(|| "没有可接收语音文字的前台输入目标".to_string())?)
    } else {
        None
    };
    let total = Instant::now();
    let (engine, load_ms) = Engine::load(&paths)?;
    let host = cpal::default_host();
    let device = choose_input_device(&host, engine.voice.input_device.as_deref())?;
    let device_name = device.name().unwrap_or_else(|_| "默认输入设备".into());
    let supported = device
        .default_input_config()
        .map_err(|e| format!("无法读取麦克风默认格式：{e}"))?;
    let format = supported.sample_format();
    let config: cpal::StreamConfig = supported.into();
    let sample_rate = config.sample_rate.0;
    let mono = Arc::new(Mutex::new(Vec::<f32>::with_capacity(
        sample_rate as usize * 5,
    )));
    let errors = Arc::new(Mutex::new(None::<String>));
    let stream = build_capture(&device, &config, format, &mono, &errors)?;
    stream
        .play()
        .map_err(|e| format!("启动麦克风采集失败：{e}"))?;
    let max_seconds = cli
        .value("max-seconds")
        .and_then(|s| s.parse::<f32>().ok())
        .unwrap_or(engine.voice.max_seconds)
        .clamp(2.0, 120.0);
    let started = Instant::now();
    let mut checked = 0usize;
    let mut speech_started = false;
    let mut last_voice = Instant::now();
    let speech_rms = engine.voice.speech_rms;
    let silence = Duration::from_millis(engine.voice.silence_ms as u64);
    let stop_capture = loop {
        std::thread::sleep(Duration::from_millis(20));
        if let Some(err) = errors.lock().ok().and_then(|e| e.clone()) {
            return Err(format!("麦克风采集出错：{err}"));
        }
        let now = Instant::now();
        let (rms, len) = {
            let buf = mono.lock().map_err(|_| "音频缓冲锁失败")?;
            let start = checked.min(buf.len());
            let chunk = &buf[start..];
            let rms = if chunk.is_empty() {
                0.0
            } else {
                (chunk.iter().map(|s| (*s as f64).powi(2)).sum::<f64>() / chunk.len() as f64).sqrt()
                    as f32
            };
            (rms, buf.len())
        };
        checked = len;
        if rms >= speech_rms {
            speech_started = true;
            last_voice = now;
        }
        let elapsed = started.elapsed();
        if speech_started && now.duration_since(last_voice) >= silence {
            break ("silence", elapsed);
        }
        if elapsed >= Duration::from_secs_f32(max_seconds) {
            break ("timeout", elapsed);
        }
    };
    let _ = stream.pause();
    drop(stream);
    if !speech_started {
        return Err(format!(
            "在设备「{device_name}」上聆听 {max_seconds:.0} 秒未检测到足够人声（阈值 {speech_rms:.4}）。请检查麦克风是否静音、权限是否开启，或降低灵敏度阈值。"
        ));
    }
    let native = mono.lock().map_err(|_| "音频缓冲锁失败")?.clone();
    let capture_ms = millis(stop_capture.1);
    let samples = resample_linear(&native, sample_rate, 16000);
    if let Some(out) = cli.value("wav-out") {
        let _ = sherpa_onnx::write(out, &samples, 16000);
    }
    let audio_ms = samples.len() as f64 / 16.0;
    let (text, inference_ms) = engine.decode(16000, &samples)?;
    let mut reply = VoiceWorkerReply {
        ok: true,
        text,
        backend: Some(backend_name(engine.engine_name)),
        model_load_ms: Some(load_ms),
        capture_ms: Some(capture_ms),
        inference_ms: Some(inference_ms),
        audio_ms: Some(audio_ms),
        rtf: Some(if audio_ms > 0.0 {
            inference_ms / audio_ms
        } else {
            0.0
        }),
        total_ms: Some(millis(total.elapsed())),
        speech_detected: Some(true),
        device: Some(device_name),
        ..Default::default()
    };
    if let Some(lease) = lease {
        let outcome = commit_text_with_lease(&reply.text, CommitIntent::Insert, lease);
        reply.committed = Some(outcome.success());
        reply.commit_status = Some(outcome.label().to_string());
    }
    Ok(reply)
}

fn main() {
    let cli = Cli::parse();
    let result = match cli.command.as_str() {
        "transcribe-wav" => run_transcribe_wav(&cli),
        "listen" => run_listen(&cli),
        "serve" => match service::run(&cli.paths()) {
            Ok(()) => Ok(VoiceWorkerReply {
                ok: true,
                backend: Some("sherpa_onnx_sense_voice_resident".into()),
                ..Default::default()
            }),
            Err(e) => Err(e),
        },
        "info" => {
            let paths = cli.paths();
            let settings = paths.load_settings().unwrap_or_default();
            let status = inspect_model(&paths, &normalized_voice(settings.voice));
            if status.ready {
                Ok(VoiceWorkerReply {
                    ok: true,
                    backend: Some(backend_name(&status.engine)),
                    ..Default::default()
                })
            } else {
                Err(status.message)
            }
        }
        "download-model" => {
            let paths = cli.paths();
            let settings = paths.load_settings().unwrap_or_default();
            let voice = normalized_voice(settings.voice);
            let streaming = imee_core::voice_local::effective_engine(&paths, &voice) == "streaming"
                || cli.value("engine") == Some("streaming");
            let target = cli.value("dir").map(PathBuf::from);
            let result = if streaming {
                install_streaming_model(&paths, target.as_deref())
            } else {
                install_sensevoice_model(&paths, target.as_deref())
            };
            match result {
                Ok(report) => {
                    println!(
                        "{}",
                        serde_json::to_string(&report).unwrap_or_default()
                    );
                    std::process::exit(0);
                }
                Err(e) => Err(e.to_string()),
            }
        }
        "version" => {
            println!("imee-voice-worker {}", env!("CARGO_PKG_VERSION"));
            std::process::exit(0);
        }
        _ => Err("用法：imee-voice-worker info|listen|transcribe-wav --wav <file>|download-model [--home <dir>]".into()),
    };
    match result {
        Ok(reply) => {
            emit(&reply);
        }
        Err(error) => {
            emit(&VoiceWorkerReply {
                ok: false,
                error: Some(error),
                ..Default::default()
            });
            std::process::exit(1);
        }
    }
}
