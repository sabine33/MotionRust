#!/usr/bin/env python3
"""Synthesise the four original scores for the MotionRust showcase films.

Everything here is deterministic, dependency-light (NumPy + the stdlib `wave`
module) and written to 48 kHz / 16-bit stereo WAV files:

    lumen/assets/lumen.wav          warm 120 BPM ambient / breakbeat-less glow
    orbital/assets/orbital.wav      cinematic 90 BPM space drone with arps
    afterglow/assets/afterglow.wav  four-on-the-floor 120 BPM synthwave
    wander/assets/wander.wav        lilting 90 BPM 3/4 acoustic waltz

MotionRust mixes these through each project's `film` timeline and muxes them
with the rendered picture via FFmpeg when `final_with_audio.mp4` is produced.
Run: python3 examples/showcase/make_soundtracks.py
"""
from __future__ import annotations

import math
import wave
from pathlib import Path

import numpy as np

SR = 48000
HERE = Path(__file__).resolve().parent


# ----------------------------------------------------------------- utilities
def midi(m: float) -> float:
    return 440.0 * 2.0 ** ((m - 69) / 12.0)


def t_axis(duration: float) -> np.ndarray:
    return np.arange(int(round(duration * SR))) / SR


def add(buf: np.ndarray, sig: np.ndarray, start: float, gain: float = 1.0, pan: float = 0.0):
    """Mix a mono (n,) or stereo (2, n) signal into buf (2, N) at `start` seconds."""
    i0 = int(round(start * SR))
    if i0 >= buf.shape[1]:
        return
    if i0 < 0:
        sig = sig[..., -i0:]
        i0 = 0
    n = min(sig.shape[-1], buf.shape[1] - i0)
    if n <= 0:
        return
    if sig.ndim == 1:
        # equal-power pan, -1..1
        theta = (pan + 1.0) * math.pi / 4.0
        left = math.cos(theta) * gain * 1.0
        right = math.sin(theta) * gain * 1.0
        buf[0, i0:i0 + n] += sig[:n] * left
        buf[1, i0:i0 + n] += sig[:n] * right
    else:
        buf[0, i0:i0 + n] += sig[0, :n] * gain
        buf[1, i0:i0 + n] += sig[1, :n] * gain


def env_exp(n: int, attack: float, decay: float, power: float = 1.0) -> np.ndarray:
    t = np.arange(n) / SR
    e = np.minimum(t / max(attack, 1e-5), 1.0) * np.exp(-np.maximum(t - attack, 0.0) / max(decay, 1e-5))
    return e ** power


def fade_edges(x: np.ndarray, in_s: float = 0.01, out_s: float = 0.04) -> np.ndarray:
    n = x.shape[-1]
    a = min(int(in_s * SR), n // 2)
    b = min(int(out_s * SR), n // 2)
    if a > 0:
        x[..., :a] *= np.linspace(0, 1, a) ** 1.5
    if b > 0:
        x[..., -b:] *= np.linspace(1, 0, b) ** 1.5
    return x


def fft_filter(x: np.ndarray, kind: str, freq, order: int = 2) -> np.ndarray:
    """Zero-phase Butterworth-like filter applied in the frequency domain."""
    n = x.shape[-1]
    f = np.fft.rfftfreq(n, 1.0 / SR)
    if kind == "low":
        H = 1.0 / np.sqrt(1.0 + (f / freq) ** (2 * order))
    elif kind == "high":
        H = 1.0 / np.sqrt(1.0 + (freq / np.maximum(f, 1e-6)) ** (2 * order))
    elif kind == "band":
        lo, hi = freq
        H = 1.0 / np.sqrt(1.0 + (lo / np.maximum(f, 1e-6)) ** (2 * order))
        H *= 1.0 / np.sqrt(1.0 + (f / hi) ** (2 * order))
    else:
        raise ValueError(kind)
    if x.ndim == 1:
        return np.fft.irfft(np.fft.rfft(x) * H, n)
    return np.stack([np.fft.irfft(np.fft.rfft(ch) * H, n) for ch in x])


def bandlimited_saw(freq: float, t: np.ndarray, max_harm: int = 24, detune_cents: float = 0.0) -> np.ndarray:
    f = freq * 2.0 ** (detune_cents / 1200.0)
    nh = int(min(max_harm, (SR * 0.45) // f))
    out = np.zeros_like(t)
    for k in range(1, max(1, nh) + 1):
        out += np.sin(2 * math.pi * f * k * t + (k * 0.37)) / k
    return out * (2.0 / math.pi)


def soft_pulse(freq: float, t: np.ndarray, odd: bool = False, max_harm: int = 16) -> np.ndarray:
    nh = int(min(max_harm, (SR * 0.45) // freq))
    out = np.zeros_like(t)
    for k in range(1, max(1, nh) + 1, 2 if odd else 1):
        out += np.sin(2 * math.pi * freq * k * t) / k
    return out * (2.0 / math.pi)


def noise(n: int, seed: int) -> np.ndarray:
    return np.random.default_rng(seed).standard_normal(n)


def reverb(x: np.ndarray, decay: float = 2.0, wet: float = 0.22, lowpass_hz: float = 5200.0, seed: int = 1) -> np.ndarray:
    """Cheap convolution reverb using a decaying filtered-noise impulse response."""
    n_ir = int(decay * 2.6 * SR)
    tt = np.arange(n_ir) / SR
    out = np.zeros_like(x)
    n = x.shape[1]
    L = 1 << int(math.ceil(math.log2(n + n_ir)))
    for ch in range(2):
        rng = np.random.default_rng(seed + ch * 17)
        ir = rng.standard_normal(n_ir) * np.exp(-tt / (decay * 0.55))
        ir = fft_filter(ir, "low", lowpass_hz, 2)
        ir = fft_filter(ir, "high", 160.0, 1)
        # sparse early reflections for a little room
        for k in range(6):
            pos = int((0.013 + 0.011 * k + 0.003 * ch) * SR)
            if pos < n_ir:
                ir[pos] += (0.5 - 0.06 * k) * (1 if k % 2 == 0 else -1)
        ir /= np.sqrt(np.sum(ir ** 2))
        y = np.fft.irfft(np.fft.rfft(x[ch], L) * np.fft.rfft(ir, L), L)[:n]
        out[ch] = y
    return x + wet * out


def ping_pong(x: np.ndarray, delay_s: float, feedback: float = 0.35, taps: int = 4, wet: float = 0.35) -> np.ndarray:
    """Add a stereo ping-pong echo to a mono signal, returning stereo."""
    n = x.shape[0]
    total = n + int(delay_s * SR * (taps + 1))
    out = np.zeros((2, total))
    out[0, :n] += x
    out[1, :n] += x
    d = int(delay_s * SR)
    g = wet
    for k in range(1, taps + 1):
        src = x * g
        ch = k % 2
        out[ch, k * d:k * d + n] += src
        g *= feedback
    return out


def master(buf: np.ndarray, target_rms: float = 0.15, peak: float = 0.94, fade_out: float = 0.25) -> np.ndarray:
    buf = buf.copy()
    # remove DC
    buf -= buf.mean(axis=1, keepdims=True)
    # short fades to avoid clicks
    n_out = int(fade_out * SR)
    if n_out > 0:
        buf[..., -n_out:] *= np.linspace(1, 0, n_out) ** 1.4
    n_in = int(0.02 * SR)
    buf[..., :n_in] *= np.linspace(0, 1, n_in)
    # Peak-normalise, then gently soft-clip so loud transients never exceed
    # the ceiling while quiet passages stay intact.
    pk0 = np.max(np.abs(buf))
    y = buf * (peak / max(pk0, 1e-9))
    y = np.tanh(y * 1.25) / np.tanh(1.25)
    # Trim to the loudness target rather than re-boosting peaks: dense mixes
    # stay dynamic and comfortable for web playback (roughly -16 LUFS).
    rms = np.sqrt(np.mean(y ** 2))
    if rms > target_rms:
        y *= target_rms / max(rms, 1e-9)
    pk = np.max(np.abs(y))
    if pk > peak:
        y *= peak / pk
    return y


def write_wav(path: Path, buf: np.ndarray):
    path.parent.mkdir(parents=True, exist_ok=True)
    data = np.clip(buf.T, -1.0, 1.0)
    pcm = (data * 32767.0).astype(np.int16)
    with wave.open(str(path), "wb") as w:
        w.setnchannels(2)
        w.setsampwidth(2)
        w.setframerate(SR)
        w.writeframes(pcm.tobytes())
    rms = np.sqrt(np.mean(buf ** 2))
    print(f"{path.relative_to(HERE)}: {buf.shape[1]/SR:.3f}s  peak={np.max(np.abs(buf)):.3f}  rms={rms:.3f}")


def bell(freq: float, dur: float, gain: float = 1.0, decay: float = 1.4, partials=((1.0, 1.0), (2.76, 0.35), (5.4, 0.14)), seed: int = 0):
    t = t_axis(dur)
    out = np.zeros_like(t)
    for ratio, amp in partials:
        f = freq * ratio
        if f > SR * 0.45:
            continue
        out += amp * np.sin(2 * math.pi * f * t + ratio) * np.exp(-t / (decay / (0.55 + ratio * 0.55)))
    out *= np.minimum(t / 0.004, 1.0)
    return out * gain


def pluck(freq: float, dur: float, gain: float = 1.0, bright: float = 1.0, decay: float = 0.7, seed: int = 0):
    """Additive plucked string / harp voice."""
    t = t_axis(dur)
    out = np.zeros_like(t)
    for k in range(1, 10):
        f = freq * k * (1.0 + 0.0004 * k * k)
        if f > SR * 0.45:
            break
        amp = (1.0 / (k ** (1.35 / bright))) * math.exp(-0.06 * k)
        d = decay * (0.72 / (0.55 + k * 0.42))
        out += amp * np.sin(2 * math.pi * f * t + k * 0.9) * np.exp(-t / max(d, 0.05))
    # finger noise
    click = noise(len(t), seed + 91) * np.exp(-t / 0.008) * 0.12
    click = fft_filter(click, "band", (1200, 5500), 1)
    out += click
    out *= np.minimum(t / 0.003, 1.0)
    return out * gain


def kick_soft(dur: float = 0.45, f0: float = 128.0, f1: float = 44.0, decay: float = 0.17, click: float = 0.12) -> np.ndarray:
    t = t_axis(dur)
    f = f1 + (f0 - f1) * np.exp(-t / 0.035)
    phase = 2 * math.pi * np.cumsum(f) / SR
    body = np.sin(phase) * np.exp(-t / decay)
    ck = fft_filter(noise(len(t), 5), "high", 1800, 1) * np.exp(-t / 0.004) * click
    y = body + ck
    y *= np.minimum(t / 0.002, 1.0)
    return y


# ------------------------------------------------------------------- LUMEN
def make_lumen() -> np.ndarray:
    dur = 8.0
    buf = np.zeros((2, int(dur * SR)))
    beat = 0.5

    # --- pad chords (one per 2s bar), warm and wide
    bars = [
        (0.0, [47, 50, 54, 57, 61], 35),      # Bm9   : B2 D3 F#3 A3 C#4 / B1
        (2.0, [43, 50, 54, 57, 59], 31),      # Gmaj9 : G2 D3 F#3 A3 B3  / G1
        (4.0, [38, 45, 52, 54, 57, 61], 38),  # Dmaj9 : D2 A2 E3 F#3 A3 C#4 / D2
        (6.0, [45, 52, 55, 59, 61], 33),      # A6/9  : A2 E3 G3 B3 C#4 / A1
    ]
    for bi, (start, notes, _root) in enumerate(bars):
        dur_c = 2.55
        t = t_axis(dur_c)
        for ni, m in enumerate(notes):
            f = midi(m)
            for ch, det in ((0, -5.5 - ni * 0.8), (1, 5.0 + ni * 0.7)):
                sig = bandlimited_saw(f, t, max_harm=7, detune_cents=det)
                sig += 0.7 * np.sin(2 * math.pi * f * t + 0.3 * ni)
                lfo = 0.86 + 0.14 * np.sin(2 * math.pi * (0.19 + 0.03 * ni) * t + bi + ni)
                e = np.minimum(t / 0.75, 1.0) * np.minimum((dur_c - t) / 0.95, 1.0)
                s = sig * lfo * np.clip(e, 0, 1) * 0.030
                i0 = int(start * SR)
                n = min(len(s), buf.shape[1] - i0)
                buf[ch, i0:i0 + n] += s[:n]
        # airy shimmer layer
        sh = np.zeros_like(t)
        for m in notes[-3:]:
            f = midi(m + 12)
            sh += np.sin(2 * math.pi * f * t + 0.2) * (0.6 + 0.4 * np.sin(2 * math.pi * 0.37 * t + m))
        e = np.minimum(t / 1.0, 1.0) * np.minimum((dur_c - t) / 1.0, 1.0)
        add(buf, sh * np.clip(e, 0, 1) * 0.008, start, pan=(-0.3 if bi % 2 == 0 else 0.3))

    # --- sub pulses every beat + heartbeat thump every two beats
    roots = [(0.0, 35), (2.0, 31), (4.0, 38), (6.0, 33)]
    for start, root in roots:
        for b in range(4):
            tb = start + b * beat
            tt = t_axis(0.46)
            f = midi(root)
            sig = np.sin(2 * math.pi * f * tt) + 0.22 * np.sin(2 * math.pi * f * 2 * tt)
            e = np.minimum(tt / 0.06, 1.0) * np.exp(-tt / 0.30)
            add(buf, sig * e * (0.115 if b % 2 == 0 else 0.075), tb)
    for k in range(8):
        add(buf, kick_soft(0.5, 96, 42, 0.21, 0.05) * 0.26, k * 1.0, pan=0.0)

    # --- bell / glass motif with echoes
    motif = [
        (0.75, 74, 0.095), (1.25, 78, 0.09), (1.75, 81, 0.10), (2.25, 83, 0.10),
        (2.75, 81, 0.085), (3.25, 78, 0.085), (3.75, 76, 0.08),
        (4.25, 78, 0.095), (4.75, 81, 0.10), (5.25, 85, 0.105), (5.75, 83, 0.095),
        (6.25, 81, 0.09), (6.75, 78, 0.085), (7.20, 74, 0.085),
    ]
    bell_dry = np.zeros(int(dur * SR))
    for i, (tt, m, g) in enumerate(motif):
        b = bell(midi(m), 2.4, g, decay=2.0 + 0.4 * (i % 2))
        add(buf, b, tt, gain=1.0, pan=(-0.28 + 0.56 * (i % 3) / 2))
        bi0 = int(tt * SR)
        bn = min(len(b), len(bell_dry) - bi0)
        bell_dry[bi0:bi0 + bn] += b[:bn]
    echo = ping_pong(bell_dry, 0.375, feedback=0.38, taps=4, wet=0.30)
    add(buf, echo, 0.0, gain=0.42)

    # --- high shimmer drone
    tt = t_axis(dur)
    shimmer = np.zeros_like(tt)
    for f, a in [(1174.66, 1.0), (1760.0, 0.6), (2217.46, 0.42), (2637.0, 0.3)]:
        shimmer += a * np.sin(2 * math.pi * f * tt + 0.3) * (0.55 + 0.45 * np.sin(2 * math.pi * (0.11 + f * 1e-5) * tt + f))
    add(buf, shimmer * 0.011, 0.0, pan=0.15)

    # --- soft air / whooshes around the title moments
    for center, width, gain, seed, pan in [(0.95, 0.45, 0.13, 11, -0.2), (6.45, 0.55, 0.11, 23, 0.25)]:
        tt = t_axis(width * 3.2)
        n = fft_filter(noise(len(tt), seed), "band", (500, 4200), 1)
        n = fft_filter(n, "low", 4500, 1)
        e = np.exp(-((tt - width * 1.4) / (width * 0.62)) ** 2)
        add(buf, n * e * gain, center - width * 1.4, pan=pan)

    # --- gentle room on the whole mix
    buf = reverb(buf, decay=2.0, wet=0.18, lowpass_hz=6000, seed=7)
    buf = fft_filter(buf, "high", 28, 2)
    return master(buf, target_rms=0.110, peak=0.93, fade_out=0.35)


# ----------------------------------------------------------------- ORBITAL
def make_orbital() -> np.ndarray:
    dur = 8.0
    buf = np.zeros((2, int(dur * SR)))
    beat = 8.0 / 12.0  # 90 BPM
    eighth = beat / 2.0

    # --- huge D-minor drone (whole 8s, with two voices slightly detuned)
    tt = t_axis(dur)
    for m, gain, pan in [(38, 0.10, 0.0), (45, 0.055, -0.35), (50, 0.035, 0.35), (57, 0.032, -0.15), (64, 0.018, 0.2)]:
        f = midi(m)
        for det, ch in ((-4.5, 0), (4.5, 1)):
            sig = bandlimited_saw(f, tt, max_harm=10, detune_cents=det)
            sig = fft_filter(sig, "low", 420 + m * 7, 2)
            swell = 0.55 + 0.45 * np.minimum(tt / 1.1, 1.0)
            swell *= 0.86 + 0.14 * np.sin(2 * math.pi * 0.07 * tt + m * 0.4)
            buf[ch] += sig * swell * gain
    # sub sine with slow pulse
    sub = np.sin(2 * math.pi * midi(26) * tt) + 0.15 * np.sin(2 * math.pi * midi(38) * tt)
    sub *= 0.75 + 0.25 * np.sin(2 * math.pi * (1.0 / (beat * 2)) * tt - 1.2)
    buf += sub * 0.11

    # --- deep title impact at 0.85s and a softer one at 4.0s
    def impact(gain=1.0, seed=1):
        t = t_axis(2.6)
        f = 34.0 + 70.0 * np.exp(-t / 0.06)
        boom = np.sin(2 * math.pi * np.cumsum(f) / SR) * np.exp(-t / 0.55)
        braam = bandlimited_saw(midi(26), t, max_harm=24, detune_cents=-6) + bandlimited_saw(midi(26), t, max_harm=24, detune_cents=7)
        braam += 0.6 * bandlimited_saw(midi(38), t, max_harm=16, detune_cents=5)
        braam = np.tanh(braam * 1.6) * np.exp(-t / 0.85) * np.minimum(t / 0.025, 1.0)
        braam = fft_filter(braam, "low", 680, 2)
        crash = fft_filter(noise(len(t), seed + 40), "band", (300, 5200), 1) * np.exp(-t / 0.45) * np.minimum(t / 0.01, 1.0)
        return (boom * 0.85 + braam * 0.24 + crash * 0.09) * gain

    add(buf, impact(1.0, 3), 0.85, gain=0.9, pan=0.0)
    add(buf, impact(0.62, 5), 4.0, gain=0.9, pan=0.0)
    # riser into the title
    t = t_axis(0.85)
    riser = fft_filter(noise(len(t), 31), "band", (700, 5200), 1)
    riser *= (t / 0.85) ** 2.2 * 0.16
    add(buf, riser, 0.0, pan=0.0)

    # --- gated arp: D minor pattern, 8th notes, with ping-pong echoes
    pattern = [62, 69, 65, 72, 69, 74, 72, 69,
               62, 69, 65, 72, 69, 77, 74, 72,
               64, 69, 67, 72, 69, 76, 72, 69,
               62, 69, 74, 69, 77, 74, 69, 65]
    arp_mono = np.zeros(int(dur * SR))
    single = []
    for i, m in enumerate(pattern):
        tt0 = 0.9 + i * eighth
        if tt0 > 7.55:
            break
        td = 0.32
        t = t_axis(td)
        f = midi(m)
        sig = 0.55 * soft_pulse(f, t, odd=True, max_harm=14) + 0.45 * np.sin(2 * math.pi * f * t)
        sig = np.tanh(sig * 1.6) * np.minimum(t / 0.004, 1.0) * np.exp(-t / 0.11)
        sig = fft_filter(sig, "low", 2200 + 160 * (i % 4), 1)
        accent = 0.075 if i % 4 == 0 else 0.06
        add(buf, sig * accent, tt0, pan=(-0.25 if i % 2 == 0 else 0.25))
        arp_mono[int(tt0 * SR):int(tt0 * SR) + len(sig)] += sig * accent
        single.append((tt0, f, accent))
    echo = ping_pong(arp_mono, eighth, feedback=0.42, taps=5, wet=0.42)
    add(buf, echo, 0.0, gain=0.55)

    # --- comet flyby whoosh (moves across the stereo field around 2.6-4.8s)
    tw = t_axis(2.2)
    wn = noise(len(tw), 77)
    wn = fft_filter(wn, "band", (280, 3600), 1)
    e = np.exp(-((tw - 1.15) / 0.42) ** 2)
    pan_move = (tw / 2.2) * 2 - 1  # -1 -> +1
    theta = (pan_move + 1) * math.pi / 4
    buf[0, int(2.5 * SR):int(2.5 * SR) + len(tw)] += wn * e * np.cos(theta) * 0.10
    buf[1, int(2.5 * SR):int(2.5 * SR) + len(tw)] += wn * e * np.sin(theta) * 0.10

    # --- distant star bells
    for i, (tt0, m, g) in enumerate([(1.25, 81, 0.06), (2.0, 86, 0.055), (3.3, 89, 0.045), (4.55, 93, 0.045),
                                     (5.5, 86, 0.05), (6.25, 88, 0.05), (7.0, 93, 0.055)]):
        b = bell(midi(m), 1.8, g, decay=1.5)
        add(buf, b, tt0, pan=(-0.35 if i % 2 else 0.35))

    # --- final lift: quiet high tremolo strings
    t = t_axis(2.0)
    lift = (bandlimited_saw(midi(74), t, 8, -5) + bandlimited_saw(midi(74), t, 8, 5) + 0.6 * bandlimited_saw(midi(77), t, 8)) / 2.6
    lift = fft_filter(lift, "low", 2400, 2) * np.minimum(t / 1.2, 1.0) * np.minimum((2.0 - t) / 0.4, 1.0)
    add(buf, lift, 6.0, pan=0.0)

    buf = reverb(buf, decay=2.6, wet=0.24, lowpass_hz=5600, seed=13)
    buf = fft_filter(buf, "high", 24, 2)
    return master(buf, target_rms=0.120, peak=0.94, fade_out=0.4)


# ---------------------------------------------------------------- AFTERGLOW
def make_afterglow() -> np.ndarray:
    dur = 8.0
    buf = np.zeros((2, int(dur * SR)))
    beat = 0.5
    eighth = 0.25
    sixteenth = 0.125

    # Sidechain envelope from the four-on-the-floor kicks
    tt_full = t_axis(dur)
    since_beat = np.mod(tt_full, beat)
    pump = 1.0 - 0.52 * np.exp(-since_beat / 0.085)

    # --- kicks, snares, hats
    for b in range(16):
        add(buf, kick_soft(0.55, 155, 46, 0.19, 0.22) * 0.50, b * beat)
    for b in range(8):
        ts = 0.5 + b * 1.0
        t = t_axis(0.34)
        sn = fft_filter(noise(len(t), 100 + b), "band", (1300, 6500), 1) * np.exp(-t / 0.11)
        sn = np.tanh(sn * 2.3) * 0.6
        th = np.sin(2 * math.pi * 185 * t) * np.exp(-t / 0.055) * 0.6
        add(buf, (sn + th) * 0.21, ts, pan=0.0)
    for i in range(32):
        th = i * eighth + 0.25
        if th >= 7.9:
            continue
        t = t_axis(0.09)
        hh = fft_filter(noise(len(t), 300 + i), "high", 7200, 2) * np.exp(-t / 0.022)
        acc = 0.055 if i % 2 == 0 else 0.036
        add(buf, hh * acc, th, pan=(-0.25 if i % 2 == 0 else 0.25))

    # --- chords and bass: Fm | Db | Ab | Eb (one bar = 2s)
    #            pad notes                 bass root
    bars = [
        ([53, 56, 60, 65], 41),   # Fm  : F3 Ab3 C4 F4  / F2
        ([49, 53, 56, 61], 37),   # Db  : Db3 F3 Ab3 Db4 / Db2
        ([56, 60, 63, 68], 44),   # Ab  : Ab3 C4 Eb4 Ab4 / Ab2
        ([51, 55, 58, 63], 39),   # Eb  : Eb3 G3 Bb3 Eb4 / Eb2
    ]
    for bi, (notes, bass_root) in enumerate(bars):
        start = bi * 2.0
        # --- pad: detuned saws, lowpassed, sidechained
        t = t_axis(2.3)
        seg = np.zeros((2, len(t)))
        for ni, m in enumerate(notes):
            f = midi(m)
            for ch, det in ((0, -9 - ni), (1, 9 + ni)):
                sig = bandlimited_saw(f, t, max_harm=14, detune_cents=det)
                sig += 0.4 * soft_pulse(f * 0.5, t, odd=True, max_harm=8)
                lfo = 0.9 + 0.1 * np.sin(2 * math.pi * 0.5 * t + ni)
                seg[ch] += sig * lfo * 0.045
        seg = fft_filter(seg, "low", 1650, 2)
        env = np.minimum(t / 0.08, 1.0) * np.minimum((2.3 - t) / 0.35, 1.0)
        seg *= env
        i0 = int(start * SR)
        n = min(seg.shape[1], buf.shape[1] - i0)
        buf[:, i0:i0 + n] += seg[:, :n] * pump[i0:i0 + n]

        # --- driving octave bass, 8th notes
        pat = [bass_root, bass_root, bass_root + 12, bass_root, bass_root, bass_root + 12, bass_root, bass_root + 7]
        for k, m in enumerate(pat):
            tb = start + k * eighth
            td = 0.24
            t = t_axis(td)
            f = midi(m)
            sig = 0.7 * bandlimited_saw(f, t, max_harm=18) + 0.45 * soft_pulse(f, t, odd=True, max_harm=10)
            sig = np.tanh(sig * 1.5)
            sig = fft_filter(sig, "low", 620 + 130 * (k % 2), 2)
            e = np.minimum(t / 0.006, 1.0) * np.exp(-t / 0.16)
            tb_i = int(tb * SR)
            pump_local = 1.0 - 0.45 * np.exp(-((tb - start) % beat + t) / 0.085)
            add(buf, sig * e * pump_local * (0.19 if k % 2 == 0 else 0.15), tb, pan=0.0)

    # --- lead melody (saw + pulse, delayed)
    melody = [
        (2.0, 77, 0.42), (2.5, 75, 0.42), (3.0, 73, 0.42), (3.5, 72, 0.42),
        (4.0, 72, 0.42), (4.5, 75, 0.42), (5.0, 80, 0.90), (6.0, 82, 0.42),
        (6.5, 79, 0.42), (7.0, 77, 0.42), (7.5, 75, 0.42),
    ]
    lead_mono = np.zeros(int(dur * SR))
    for ti, (t0, m, d) in enumerate(melody):
        t = t_axis(d + 0.25)
        f = midi(m)
        vib = 1.0 + 0.0055 * np.sin(2 * math.pi * 5.6 * t) * np.minimum(t / 0.18, 1.0)
        phase = 2 * math.pi * np.cumsum(f * vib) / SR
        sig = np.zeros_like(t)
        for k in range(1, 15):
            sig += np.sin(k * phase + 0.4 * k) / k
        sig += 0.4 * np.sin(phase)
        sig = np.tanh(sig * 1.3)
        sig = fft_filter(sig, "low", 3100, 2)
        e = np.minimum(t / 0.012, 1.0) * np.minimum((d + 0.22 - t) / 0.16, 1.0)
        e *= 0.76 + 0.24 * np.exp(-t / 0.22)
        s = sig * e * 0.085
        paranoid = np.zeros(buf.shape[1])
        i0 = int(t0 * SR)
        n = min(len(s), buf.shape[1] - i0)
        add(buf, s[:n], t0, pan=0.05)
        lead_mono[i0:i0 + n] += s[:n]
    add(buf, ping_pong(lead_mono, 0.375, feedback=0.35, taps=4, wet=0.33), 0.0, gain=0.45)

    # --- riser + crash into the title reveal
    t = t_axis(0.95)
    ris = fft_filter(noise(len(t), 501), "high", 1600, 1) * (t / 0.95) ** 2.4 * 0.16
    add(buf, ris, 0.0, pan=0.0)
    t = t_axis(1.8)
    crash = fft_filter(noise(len(t), 502), "high", 5200, 2) * np.exp(-t / 0.42) * 0.10
    add(buf, crash, 0.90, pan=0.1)
    crash2 = fft_filter(noise(len(t), 503), "high", 5200, 2) * np.exp(-t / 0.48) * 0.08
    add(buf, crash2, 4.0, pan=-0.1)

    buf = reverb(buf, decay=1.5, wet=0.11, lowpass_hz=6500, seed=21)
    buf = fft_filter(buf, "high", 26, 2)
    return master(buf, target_rms=0.115, peak=0.94, fade_out=0.3)


# ------------------------------------------------------------------- WANDER
def make_wander() -> np.ndarray:
    dur = 8.0
    buf = np.zeros((2, int(dur * SR)))
    beat = 2.0 / 3.0  # 90 BPM
    eighth = beat / 2.0
    bars = 4  # 3/4 waltz, 2s per bar

    # bar: (bass midi, pad/arp notes)
    chords = [
        (43, [55, 59, 62, 67, 71, 74]),  # G
        (40, [52, 55, 59, 64, 67, 71]),  # Em
        (36, [48, 52, 55, 60, 64, 67]),  # C
        (38, [50, 54, 57, 62, 66, 69]),  # D
    ]

    # --- soft pad bed
    for bi, (_b, notes) in enumerate(chords):
        start = bi * 2.0
        t = t_axis(2.45)
        seg = np.zeros((2, len(t)))
        for ni, m in enumerate(notes[:4]):
            f = midi(m)
            for ch, det in ((0, -6 - ni), (1, 6 + ni)):
                sig = bandlimited_saw(f, t, max_harm=8, detune_cents=det) + 0.5 * np.sin(2 * math.pi * f * t)
                seg[ch] += sig * (0.8 + 0.2 * np.sin(2 * math.pi * 0.35 * t + ni)) * 0.036
        seg = fft_filter(seg, "low", 1500, 2)
        env = np.minimum(t / 0.5, 1.0) * np.minimum((2.45 - t) / 0.8, 1.0)
        add(buf, seg * env, start, gain=1.0)

    # --- plucked arpeggio (harp / nylon guitar hybrid), 8th notes
    arp_pattern = [0, 2, 3, 5, 4, 2]
    arp_mono = np.zeros(int(dur * SR))
    for bi, (_b, notes) in enumerate(chords):
        for k, idx in enumerate(arp_pattern):
            t0 = bi * 2.0 + k * eighth
            acc = 0.115 if k == 0 else 0.088
            p = pluck(midi(notes[idx]), 1.8, acc, bright=1.05, decay=0.85, seed=bi * 10 + k)
            p = fft_filter(p, "low", 5200, 1)
            add(buf, p, t0, pan=(-0.28 + 0.56 * k / 5.0))
            i0 = int(t0 * SR)
            pn = min(len(p), len(arp_mono) - i0)
            arp_mono[i0:i0 + pn] += p[:pn]
    add(buf, ping_pong(arp_mono, eighth * 2, feedback=0.30, taps=3, wet=0.22), 0.0, gain=0.38)

    # --- upright-ish bass, two plucks per bar (beats 1 and 3)
    for bi, (root, _notes) in enumerate(chords):
        for j, (off, length, g) in enumerate([(0.0, 1.1, 0.20), (beat * 2, 0.7, 0.12)]):
            t = t_axis(length)
            f = midi(root)
            sig = np.sin(2 * math.pi * f * t) + 0.32 * np.sin(2 * math.pi * f * 2 * t) + 0.12 * np.sin(2 * math.pi * f * 3 * t)
            e = np.minimum(t / 0.012, 1.0) * np.exp(-t / (0.38 if j == 0 else 0.24))
            add(buf, sig * e * g, bi * 2.0 + off, pan=0.0)

    # --- glockenspiel melody
    melody = [
        (0.0, 86, 1.0), (0.0 + beat, 83, 0.75), (0.0 + 2 * beat, 86, 0.75),
        (2.0, 88, 0.95), (2.0 + beat, 83, 0.75), (2.0 + 2 * beat, 79, 0.75),
        (4.0, 88, 0.95), (4.0 + beat, 84, 0.75), (4.0 + 2 * beat, 88, 0.75),
        (6.0, 86, 0.95), (6.0 + beat, 81, 0.75), (6.0 + 2 * beat, 78, 0.70),
    ]
    for i, (t0, m, g) in enumerate(melody):
        b = bell(midi(m), 2.2, 0.115 * g, decay=1.45, partials=((1.0, 1.0), (2.76, 0.28), (5.4, 0.11), (2.0, 0.12)))
        add(buf, b, t0, pan=(0.25 if i % 2 == 0 else -0.2))

    # --- brushed waltz pulse + shaker
    for bi in range(bars):
        for k in range(3):
            tb = bi * 2.0 + k * beat
            t = t_axis(0.22)
            low = np.sin(2 * math.pi * (88 if k == 0 else 72) * t) * np.exp(-t / 0.07)
            brush = fft_filter(noise(len(t), 600 + bi * 3 + k), "band", (900, 4200), 1) * np.exp(-t / 0.055)
            add(buf, (low * 0.7 + brush * 0.45) * (0.125 if k == 0 else 0.07), tb, pan=(-0.1 if k == 1 else 0.1))
    for i in range(int(dur / eighth)):
        ts = i * eighth + (0.025 if i % 2 else 0.0)
        if ts > 7.85:
            break
        t = t_axis(0.09)
        sh = fft_filter(noise(len(t), 700 + i), "high", 6200, 2) * np.exp(-t / 0.028)
        add(buf, sh * (0.040 if i % 2 == 0 else 0.026), ts, pan=(0.22 if i % 2 else -0.22))

    # --- warm little air whoosh as the plane takes off
    for center, g, seed, pan in [(0.85, 0.06, 811, -0.2), (4.7, 0.05, 812, 0.25)]:
        t = t_axis(1.2)
        wn = fft_filter(noise(len(t), seed), "band", (700, 3800), 1)
        e = np.exp(-((t - 0.6) / 0.28) ** 2)
        add(buf, wn * e * g, center - 0.4, pan=pan)

    buf = reverb(buf, decay=1.8, wet=0.16, lowpass_hz=6200, seed=31)
    buf = fft_filter(buf, "high", 30, 2)
    return master(buf, target_rms=0.105, peak=0.92, fade_out=0.35)


def main():
    write_wav(HERE / "lumen" / "assets" / "lumen.wav", make_lumen())
    write_wav(HERE / "orbital" / "assets" / "orbital.wav", make_orbital())
    write_wav(HERE / "afterglow" / "assets" / "afterglow.wav", make_afterglow())
    write_wav(HERE / "wander" / "assets" / "wander.wav", make_wander())


if __name__ == "__main__":
    main()
