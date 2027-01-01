//! 本地语音识别：sherpa-onnx 官方 Rust API + SenseVoiceSmall int8；WAV 校验与预热。

use sherpa_onnx::{OfflineRecognizer, OfflineRecognizerConfig, OfflineSenseVoiceModelConfig};
use std::path::Path;
use std::time::Instant;

/// 长语音整体上限（秒）：超过 60 秒自动分段识别，按序合并成一条成稿。
pub const LONG_AUDIO_MAX_SECONDS: u32 = 300;
/// 超过该时长才分段识别（≤60 秒保持单段行为不变）。
pub const SEGMENT_TRIGGER_MS: f64 = 60_000.0;

const RATE: usize = 16_000;
const FRAME_SAMPLES: usize = 320; // 20 ms
const SEGMENT_MIN_SAMPLES: usize = 8 * RATE;
const SEGMENT_TARGET_SAMPLES: usize = 23 * RATE;
const SEGMENT_MAX_SAMPLES: usize = 28 * RATE;
const SILENCE_RMS: f32 = 0.012;

#[derive(Clone, Debug)]
pub struct AsrResult {
    pub text: String,
    pub duration_ms: f64,
    pub asr_ms: f64,
}

/// 长音频切段结果（样本索引范围 + 与前一段之间切点静音时长）。
#[derive(Clone, Debug, PartialEq)]
pub struct AudioSegment {
    pub start: usize,
    pub end: usize,
    pub gap_ms: f64,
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

fn frame_rms(samples: &[f32]) -> f32 {
    if samples.is_empty() {
        return 0.0;
    }
    let sum: f32 = samples.iter().map(|x| x * x).sum();
    (sum / samples.len() as f32).sqrt()
}

/// 在 [lo, hi] 内寻找离 target 最近的静音区间中点作为切点；找不到静音就硬切在 hi。
fn find_cut(samples: &[f32], lo: usize, hi: usize, target: usize) -> (usize, f64) {
    let mut best: Option<(usize, usize)> = None;
    let mut best_dist = usize::MAX;
    let mut i = lo;
    while i + FRAME_SAMPLES <= hi {
        if frame_rms(&samples[i..i + FRAME_SAMPLES]) < SILENCE_RMS {
            let start = i;
            let mut j = i + FRAME_SAMPLES;
            while j + FRAME_SAMPLES <= hi && frame_rms(&samples[j..j + FRAME_SAMPLES]) < SILENCE_RMS {
                j += FRAME_SAMPLES;
            }
            let mid = start + (j - start) / 2;
            let dist = mid.abs_diff(target);
            if dist < best_dist {
                best_dist = dist;
                best = Some((start, j));
            }
            i = j;
        } else {
            i += FRAME_SAMPLES;
        }
    }
    match best {
        Some((s, e)) => {
            let cut = (s + (e - s) / 2).clamp(lo, hi);
            let gap_ms = (e - s) as f64 / RATE as f64 * 1000.0;
            (cut, gap_ms)
        }
        None => (hi, 0.0),
    }
}

/// 把长音频切成 ≤28 秒的段：优先在 8–28 秒窗口里靠近 23 秒的静音处下刀，无静音则硬切。
/// ≤60 秒的音频返回单段（保持原有单段识别行为）。
pub fn split_segments(samples: &[f32]) -> Vec<AudioSegment> {
    let total = samples.len();
    let trigger = (SEGMENT_TRIGGER_MS / 1000.0 * RATE as f64) as usize;
    if total <= trigger {
        return vec![AudioSegment { start: 0, end: total, gap_ms: 0.0 }];
    }
    let mut segs: Vec<AudioSegment> = Vec::new();
    let mut pos = 0usize;
    let mut pending_gap_ms = 0.0f64;
    while pos < total {
        if total - pos <= SEGMENT_MAX_SAMPLES {
            segs.push(AudioSegment { start: pos, end: total, gap_ms: pending_gap_ms });
            break;
        }
        let lo = pos + SEGMENT_MIN_SAMPLES;
        let hi = (pos + SEGMENT_MAX_SAMPLES).min(total);
        let target = (pos + SEGMENT_TARGET_SAMPLES).min(hi);
        let (cut, gap_ms) = find_cut(samples, lo, hi, target);
        let cut = cut.clamp(pos + 1, total);
        segs.push(AudioSegment { start: pos, end: cut, gap_ms: pending_gap_ms });
        pending_gap_ms = gap_ms;
        pos = cut;
        if segs.len() >= 64 {
            if pos < total {
                segs.push(AudioSegment { start: pos, end: total, gap_ms: pending_gap_ms });
            }
            break;
        }
    }
    segs
}

/// 把归一化采样编码为 16kHz / 16bit / 单声道 WAV（给逐段识别复用）。
pub fn encode_wav(samples: &[f32], rate: u32) -> Vec<u8> {
    let data_len = samples.len() * 2;
    let mut out = Vec::with_capacity(44 + data_len);
    out.extend_from_slice(b"RIFF");
    out.extend_from_slice(&((36 + data_len) as u32).to_le_bytes());
    out.extend_from_slice(b"WAVE");
    out.extend_from_slice(b"fmt ");
    out.extend_from_slice(&16u32.to_le_bytes());
    out.extend_from_slice(&1u16.to_le_bytes());
    out.extend_from_slice(&1u16.to_le_bytes());
    out.extend_from_slice(&rate.to_le_bytes());
    out.extend_from_slice(&(rate * 2).to_le_bytes());
    out.extend_from_slice(&2u16.to_le_bytes());
    out.extend_from_slice(&16u16.to_le_bytes());
    out.extend_from_slice(b"data");
    out.extend_from_slice(&(data_len as u32).to_le_bytes());
    for s in samples {
        let v = (s.clamp(-1.0, 1.0) * 32767.0).round() as i16;
        out.extend_from_slice(&v.to_le_bytes());
    }
    out
}

/// 合并多段识别文本：已有标点直接连接；无标点按段间静音长短补「。」或「，」；英文单词间补空格。
pub fn merge_segment_texts(parts: &[(String, f64)]) -> String {
    let mut out = String::new();
    for (raw, gap_ms) in parts {
        let part = raw.trim();
        if part.is_empty() {
            continue;
        }
        if out.is_empty() {
            out.push_str(part);
            continue;
        }
        let prev_last = out.chars().last().unwrap_or(' ');
        let next_first = part.chars().next().unwrap_or(' ');
        let is_term = |c: char| "。！？.!?…".contains(c);
        let is_soft = |c: char| "，,、；;：:\n".contains(c);
        let is_any_punct = |c: char| is_term(c) || is_soft(c);
        if is_any_punct(prev_last) {
            out.push_str(part);
        } else if is_any_punct(next_first) {
            out.push_str(part);
        } else if *gap_ms >= 700.0 {
            out.push('。');
            out.push_str(part);
        } else if prev_last.is_ascii_alphanumeric() && next_first.is_ascii_alphanumeric() {
            out.push(' ');
            out.push_str(part);
        } else {
            out.push('，');
            out.push_str(part);
        }
    }
    out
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

    fn speech_then_silence(total_sec: usize) -> Vec<f32> {
        // 4.5 秒语音（0.2 振幅正弦）+ 0.5 秒静音循环
        let mut v = Vec::with_capacity(total_sec * 16000);
        for i in 0..total_sec * 16000 {
            let phase = i % 16000;
            if phase < 8000 {
                v.push((i as f32 * 0.1).sin() * 0.2);
            } else {
                v.push(0.0);
            }
        }
        v
    }

    #[test]
    fn split_segments_short_stays_single() {
        let samples = speech_then_silence(30);
        let segs = split_segments(&samples);
        assert_eq!(segs.len(), 1);
        assert_eq!(segs[0].start, 0);
        assert_eq!(segs[0].end, samples.len());
        assert_eq!(segs[0].gap_ms, 0.0);
    }

    #[test]
    fn split_segments_long_prefers_silence() {
        let samples = speech_then_silence(90);
        let segs = split_segments(&samples);
        assert!(segs.len() >= 4, "90 秒应至少切成 4 段，实际 {}", segs.len());
        assert_eq!(segs[0].start, 0);
        assert_eq!(segs.last().unwrap().end, samples.len());
        for (i, seg) in segs.iter().enumerate() {
            let len = seg.end - seg.start;
            assert!(len > 0);
            assert!(len <= SEGMENT_MAX_SAMPLES, "段 {i} 超过 28 秒：{len}");
            assert!(seg.gap_ms > 0.0 || i == 0, "段 {i} 应落在静音处");
            if i > 0 {
                assert_eq!(seg.start, segs[i - 1].end);
            }
        }
    }

    #[test]
    fn split_segments_hard_cut_without_silence() {
        let samples = vec![0.2f32; 70 * 16000];
        let segs = split_segments(&samples);
        assert_eq!(segs.len(), 3); // 28 + 28 + 14
        assert_eq!(segs[0].end, SEGMENT_MAX_SAMPLES);
        assert_eq!(segs[1].end, 2 * SEGMENT_MAX_SAMPLES);
        assert_eq!(segs[2].end, 70 * 16000);
        assert!(segs.iter().all(|s| s.gap_ms == 0.0));
    }

    #[test]
    fn merge_segment_texts_adds_punctuation_and_spaces() {
        let p = |s: &str, gap: f64| (s.to_string(), gap);
        assert_eq!(merge_segment_texts(&[p("今天开会", 0.0), p("明天继续", 800.0)]), "今天开会。明天继续");
        assert_eq!(merge_segment_texts(&[p("今天开会", 0.0), p("明天继续", 200.0)]), "今天开会，明天继续");
        assert_eq!(merge_segment_texts(&[p("今天开会。", 0.0), p("明天继续。", 0.0)]), "今天开会。明天继续。");
        assert_eq!(merge_segment_texts(&[p("hello", 0.0), p("world", 0.0)]), "hello world");
        assert_eq!(merge_segment_texts(&[p("", 0.0), p("只有一段", 0.0)]), "只有一段");
    }

    #[test]
    fn encode_wav_roundtrip() {
        let samples: Vec<f32> = (0..16000).map(|i| ((i as f32) * 0.05).sin() * 0.5).collect();
        let wav = encode_wav(&samples, 16000);
        let (parsed, ms) = parse_wav(&wav, 5).unwrap();
        assert_eq!(parsed.len(), samples.len());
        assert!((ms - 1000.0).abs() < 0.1);
        for (a, b) in parsed.iter().zip(samples.iter()).take(100) {
            assert!((a - b).abs() < 0.001);
        }
    }
}
