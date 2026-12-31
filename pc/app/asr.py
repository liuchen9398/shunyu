"""瞬语 M0 — 本地语音识别（sherpa-onnx + SenseVoiceSmall int8）。"""
from __future__ import annotations

import io
import os
import time
import wave
from dataclasses import dataclass

import numpy as np


class AudioError(ValueError):
    """音频格式/时长不符合要求。"""


@dataclass
class ASRResult:
    text: str
    duration_ms: float
    asr_ms: float


class SenseVoiceASR:
    """SenseVoiceSmall 离线识别封装。仅接受 16kHz / 16bit / 单声道 WAV。"""

    SAMPLE_RATE = 16000

    def __init__(self, model_dir: str, num_threads: int = 4, language: str = "zh"):
        model = os.path.join(model_dir, "model.int8.onnx")
        tokens = os.path.join(model_dir, "tokens.txt")
        if not os.path.isfile(model):
            raise FileNotFoundError(f"找不到模型文件: {model}")
        if not os.path.isfile(tokens):
            raise FileNotFoundError(f"找不到 tokens.txt: {tokens}")

        import sherpa_onnx  # 延迟导入，避免无模型环境下 import 失败

        t0 = time.perf_counter()
        self._rec = sherpa_onnx.OfflineRecognizer.from_sense_voice(
            model=model,
            tokens=tokens,
            num_threads=max(1, int(num_threads)),
            language=language,
            use_itn=True,
            debug=False,
        )
        self.load_ms = (time.perf_counter() - t0) * 1000.0
        self.model_dir = model_dir
        self.warmup_ms = 0.0

    def warmup(self, seconds: float = 0.5) -> float:
        """用一段静音跑一次完整解码，提前触发内部初始化（首次真正说话更快）。"""
        samples = np.zeros(int(self.SAMPLE_RATE * max(0.2, float(seconds))), dtype=np.float32)
        t0 = time.perf_counter()
        stream = self._rec.create_stream()
        stream.accept_waveform(self.SAMPLE_RATE, samples)
        self._rec.decode_stream(stream)
        self.warmup_ms = (time.perf_counter() - t0) * 1000.0
        return self.warmup_ms

    @staticmethod
    def parse_wav(wav_bytes: bytes, max_seconds: int = 60) -> tuple[np.ndarray, float]:
        if not wav_bytes:
            raise AudioError("未收到音频数据")
        try:
            with wave.open(io.BytesIO(wav_bytes), "rb") as w:
                channels = w.getnchannels()
                sampwidth = w.getsampwidth()
                framerate = w.getframerate()
                nframes = w.getnframes()
                frames = w.readframes(nframes)
        except Exception as exc:  # wave.Error / EOFError
            raise AudioError(f"不是有效的 WAV 音频: {exc}") from exc

        if channels != 1:
            raise AudioError("需要单声道音频（当前为 %d 声道）" % channels)
        if sampwidth != 2:
            raise AudioError("需要 16bit PCM（当前位宽 %d 字节）" % sampwidth)
        if framerate != SenseVoiceASR.SAMPLE_RATE:
            raise AudioError("需要 16kHz 采样率（当前为 %d Hz）" % framerate)
        duration = nframes / float(framerate) if framerate else 0.0
        if duration < 0.15:
            raise AudioError("录音太短")
        if duration > max_seconds + 0.5:
            raise AudioError("音频超过 %d 秒" % max_seconds)

        samples = np.frombuffer(frames, dtype="<i2").astype(np.float32) / 32768.0
        if samples.size == 0:
            raise AudioError("音频为空")
        return samples, duration

    def transcribe(self, wav_bytes: bytes, max_seconds: int = 60) -> ASRResult:
        samples, duration = self.parse_wav(wav_bytes, max_seconds)
        t0 = time.perf_counter()
        stream = self._rec.create_stream()
        stream.accept_waveform(self.SAMPLE_RATE, samples)
        self._rec.decode_stream(stream)
        text = (stream.result.text or "").strip()
        asr_ms = (time.perf_counter() - t0) * 1000.0
        return ASRResult(text=text, duration_ms=duration * 1000.0, asr_ms=asr_ms)
