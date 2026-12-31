//! 本地语音识别：sherpa-onnx 官方 Rust API + SenseVoiceSmall int8；WAV 校验与预热。

use sherpa_onnx::{OfflineRecognizer, OfflineRecognizerConfig, OfflineSenseVoiceModelConfig};
use std::path::Path;
use std::time::Instant;

#[derive(Clone, Debug)]
pub struct AsrResult {
    pub text: String,
    pub duration_ms: f64,
    pub asr_ms: f64,
}

#[derive(Debug, Clone)]
pub struct AudioError(pub String);

impl std::fmt::Display for AudioError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        write!(f, "{}", self.0)
    }
}

impl std::error::Error for AudioError {}

pub trait AsrEngine: Send + Sync {
    fn transcribe(&self, wav: &[u8], max_seconds: u32) -> Result<AsrResult, AudioError>;
}

fn u16le(b: &[u8], off: usize) -> u16 {
    u16::from_le_bytes([b[off], b[off + 1]])
}

fn u32le(b: &[u8], off: usize) -> u32 {
    u32::from_le_bytes([b[off], b[off + 1], b[off + 2], b[off + 3]])
}

/// 解析 16kHz / 16bit / 单声道 WAV，返回归一化 f32 采样与时长（毫秒）。
pub fn parse_wav(wav: &[u8], max_seconds: u32) -> Result<(Vec<f32>, f64), AudioError> {
    if wav.is_empty() {
        return Err(AudioError("未收到音频数据".into()));
    }
    if wav.len() < 12 || &wav[0..4] != b"RIFF" || &wav[8..12] != b"WAVE" {
        return Err(AudioError("不是有效的 WAV 音频".into()));
    }
    let mut pos = 12usize;
    let mut channels = 0u16;
    let mut bits = 0u16;
    let mut rate = 0u32;
    let mut data: Option<&[u8]> = None;
    while pos + 8 <= wav.len() {
        let id = &wav[pos..pos + 4];
        let size = u32le(wav, pos + 4) as usize;
        let body_start = pos + 8;
        let body_end = body_start.saturating_add(size).min(wav.len());
        let body = &wav[body_start..body_end];
        if id == b"fmt " {
            if body.len() < 16 {
                return Err(AudioError("不是有效的 WAV 音频: fmt 块过短".into()));
            }
            channels = u16le(body, 2);
            rate = u32le(body, 4);
            bits = u16le(body, 14);
        } else if id == b"data" {
            data = Some(body);
        }
        let advance = body_start + size + (size & 1);
        if advance <= pos {
            break;
        }
        pos = advance;
    }
    let Some(data) = data else {
        return Err(AudioError("不是有效的 WAV 音频: 缺少 data 块".into()));
    };
    if channels != 1 {
        return Err(AudioError(format!("需要单声道音频（当前为 {channels} 声道）")));
    }
    if bits != 16 {
        return Err(AudioError(format!("需要 16bit PCM（当前位宽 {} 字节）", bits / 8)));
    }
    if rate != 16000 {
        return Err(AudioError(format!("需要 16kHz 采样率（当前为 {rate} Hz）")));
    }
    if data.is_empty() {
        return Err(AudioError("音频为空".into()));
    }
    let frames = data.len() / 2;
    let duration_ms = frames as f64 / 16000.0 * 1000.0;
    if duration_ms < 150.0 {
        return Err(AudioError("录音太短".into()));
    }
    if duration_ms > (max_seconds as f64 + 0.5) * 1000.0 {
        return Err(AudioError(format!("音频超过 {max_seconds} 秒")));
    }
    let mut samples = Vec::with_capacity(frames);
    for i in 0..frames {
        let v = i16::from_le_bytes([data[i * 2], data[i * 2 + 1]]);
        samples.push(v as f32 / 32768.0);
    }
    Ok((samples, duration_ms))
}

pub struct SherpaAsr {
    recognizer: OfflineRecognizer,
    pub load_ms: f64,
    pub warmup_ms: f64,
}

impl SherpaAsr {
    pub fn new(model_dir: &str, num_threads: u32) -> Result<Self, String> {
        let dir = Path::new(model_dir);
        let model = dir.join("model.int8.onnx");
        let tokens = dir.join("tokens.txt");
        if !model.is_file() {
            return Err(format!("找不到模型文件: {}", model.display()));
        }
        if !tokens.is_file() {
            return Err(format!("找不到 tokens.txt: {}", tokens.display()));
        }
        let t0 = Instant::now();
        let mut config = OfflineRecognizerConfig::default();
        config.model_config.sense_voice = OfflineSenseVoiceModelConfig {
            model: Some(model.to_string_lossy().to_string()),
            language: Some("zh".to_string()),
            use_itn: true,
        };
        config.model_config.tokens = Some(tokens.to_string_lossy().to_string());
        config.model_config.num_threads = num_threads.clamp(1, 16) as i32;
        config.model_config.provider = Some("cpu".to_string());
        config.model_config.debug = false;
        config.decoding_method = Some("greedy_search".to_string());
        let recognizer = OfflineRecognizer::create(&config)
            .ok_or_else(|| format!("创建 SenseVoice 识别器失败（模型目录：{}）", model_dir))?;
        let load_ms = t0.elapsed().as_secs_f64() * 1000.0;
        Ok(Self { recognizer, load_ms, warmup_ms: 0.0 })
    }

    /// 用一段静音跑一次完整解码，提前触发内部初始化。
    pub fn warmup(&mut self) -> f64 {
        let samples = vec![0.0f32; 8000];
        let t0 = Instant::now();
        let stream = self.recognizer.create_stream();
        stream.accept_waveform(16000, &samples);
        self.recognizer.decode(&stream);
        let _ = stream.get_result();
        self.warmup_ms = t0.elapsed().as_secs_f64() * 1000.0;
        self.warmup_ms
    }
}

impl AsrEngine for SherpaAsr {
    fn transcribe(&self, wav: &[u8], max_seconds: u32) -> Result<AsrResult, AudioError> {
        let (samples, duration_ms) = parse_wav(wav, max_seconds)?;
        let t0 = Instant::now();
        let stream = self.recognizer.create_stream();
        stream.accept_waveform(16000, &samples);
        self.recognizer.decode(&stream);
        let text = stream.get_result().map(|r| r.text.trim().to_string()).unwrap_or_default();
        let asr_ms = t0.elapsed().as_secs_f64() * 1000.0;
        Ok(AsrResult { text, duration_ms, asr_ms })
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn make_wav(samples: &[i16], rate: u32, channels: u16, bits: u16) -> Vec<u8> {
        let data_len = (samples.len() * 2) as u32;
        let mut v = Vec::new();
        v.extend_from_slice(b"RIFF");
        v.extend_from_slice(&(36 + data_len).to_le_bytes());
        v.extend_from_slice(b"WAVE");
        v.extend_from_slice(b"fmt ");
        v.extend_from_slice(&16u32.to_le_bytes());
        v.extend_from_slice(&1u16.to_le_bytes());
        v.extend_from_slice(&channels.to_le_bytes());
        v.extend_from_slice(&rate.to_le_bytes());
        v.extend_from_slice(&(rate * channels as u32 * (bits as u32 / 8)).to_le_bytes());
        v.extend_from_slice(&(channels * bits / 8).to_le_bytes());
        v.extend_from_slice(&bits.to_le_bytes());
        v.extend_from_slice(b"data");
        v.extend_from_slice(&data_len.to_le_bytes());
        for s in samples {
            v.extend_from_slice(&s.to_le_bytes());
        }
        v
    }

    #[test]
    fn parse_valid_wav() {
        let wav = make_wav(&vec![0i16; 16000], 16000, 1, 16);
        let (s, ms) = parse_wav(&wav, 60).unwrap();
        assert_eq!(s.len(), 16000);
        assert!((ms - 1000.0).abs() < 0.01);
    }

    #[test]
    fn parse_invalid_wav_cases() {
        assert!(parse_wav(b"", 60).is_err());
        assert!(parse_wav(b"not a wav", 60).is_err());
        let stereo = make_wav(&vec![0i16; 16000], 16000, 2, 16);
        assert!(parse_wav(&stereo, 60).unwrap_err().0.contains("单声道"));
        let bad_rate = make_wav(&vec![0i16; 16000], 44100, 1, 16);
        assert!(parse_wav(&bad_rate, 60).unwrap_err().0.contains("16kHz"));
        let too_short = make_wav(&vec![0i16; 100], 16000, 1, 16);
        assert!(parse_wav(&too_short, 60).unwrap_err().0.contains("太短"));
        let too_long = make_wav(&vec![0i16; 16000 * 3], 16000, 1, 16);
        assert!(parse_wav(&too_long, 2).unwrap_err().0.contains("超过 2 秒"));
    }
}
