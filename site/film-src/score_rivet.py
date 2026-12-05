"""Rivet launch film score, "Fastened". Original synthesis, no samples, stereo, beat-locked to the picture.

D minor at 120 bpm (i - VI - III - VII), resolving to D major on the end card. The sound world is metal being
fastened: tuned anvil hits pitched to the chord, rivet pings that play the arpeggio, cardboard folders landing at
the exact times the picture's physics lands them, mechanical key clacks, rubber stamps.

Run: python score_rivet.py  ->  out/score.wav (-14 LUFS integrated, true peak <= -2 dBTP).
"""
from __future__ import annotations

import json
import math
import subprocess
import wave
from pathlib import Path

import numpy as np
from scipy.signal import butter, fftconvolve, lfilter, sosfilt

HERE = Path(__file__).resolve().parent
SR = 48000
TL = json.loads((HERE / "timeline.json").read_text(encoding="utf-8"))
DUR = TL["duration"]
N = int((DUR + 1) * SR)
BT = 60 / TL["bpm"]          # 0.5 s
S16 = BT / 4
rng = np.random.default_rng(7)


# ---------------------------------------------------------------- basics
def tt(d):
    return np.arange(int(d * SR)) / SR


def hz(note):  # MIDI note -> Hz
    return 440.0 * 2 ** ((note - 69) / 12)


def noise(d):
    return rng.standard_normal(int(d * SR))


def filt(x, kind, f, order=2):
    f = np.atleast_1d(f) if kind == "band" else f
    sos = butter(order, np.array(f) / (SR / 2) if kind == "band" else f / (SR / 2), btype=kind, output="sos")
    return sosfilt(sos, x)


def lp(x, f, o=2): return filt(x, "low", min(f, SR / 2 - 100), o)
def hp(x, f, o=2): return filt(x, "high", f, o)
def bp(x, lo, hi, o=2): return filt(x, "band", [lo, min(hi, SR / 2 - 100)], o)


def rbj_lp(f, q):
    w = 2 * math.pi * min(f, SR * .45) / SR
    a = math.sin(w) / (2 * q)
    c = math.cos(w)
    b0 = (1 - c) / 2
    return np.array([b0, 1 - c, b0]) / (1 + a), np.array([1 + a, -2 * c, 1 - a]) / (1 + a)


def sweep_lp(x, f_of_t, q=1.0, block=64):
    """Resonant low-pass whose cutoff follows f_of_t(seconds-from-start)."""
    y = np.empty_like(x)
    zi = np.zeros(2)
    for i in range(0, len(x), block):
        b, a = rbj_lp(max(30.0, f_of_t(i / SR)), q)
        y[i:i + block], zi = lfilter(b, a, x[i:i + block], zi=zi)
    return y


def saw(f, d, phase=0.0):
    t = tt(d)
    return 2 * ((t * f + phase) % 1) - 1


def adsr(n, a=.005, d=.1, s=.7, r=.1):
    t = np.arange(n) / SR
    tot = n / SR
    e = np.where(t < a, t / max(a, 1e-6), np.where(t < a + d, 1 - (1 - s) * (t - a) / max(d, 1e-6), s))
    return e * np.clip((tot - t) / max(r, 1e-6), 0, 1)


def soft(x, drive=1.0):
    return np.tanh(x * drive) / np.tanh(drive)


# stereo buffers: [2, N]
def bus():
    return np.zeros((2, N))


def put(b, sig, t, pan=0.0, gain=1.0):
    """Place a mono (or [2,n] stereo) signal at time t with constant-power pan (-1..1)."""
    s = int(round(t * SR))
    if s >= N:
        return
    if sig.ndim == 1:
        th = (pan + 1) * math.pi / 4
        sig = np.stack([sig * math.cos(th), sig * math.sin(th)])
    if s < 0:
        sig, s = sig[:, -s:], 0
    e = min(N, s + sig.shape[1])
    b[:, s:e] += sig[:, :e - s] * gain


def stereo_ir(rt, d, bright=6000, pre=.012, seed=1):
    r = np.random.default_rng(seed)
    t = tt(d)
    env = np.exp(-6.9 * t / rt)
    L = lp(r.standard_normal(len(t)) * env, bright)
    R = lp(r.standard_normal(len(t)) * env, bright)
    pad = np.zeros(int(pre * SR))
    L, R = np.concatenate([pad, L]), np.concatenate([pad, R])
    n = math.sqrt((L ** 2).sum())
    return L / n, R / n


def reverb(b, rt=1.8, d=2.6, bright=6000, seed=1):
    L, R = stereo_ir(rt, d, bright, seed=seed)
    m = b.mean(axis=0)
    side = b[0] - b[1]
    out = np.stack([fftconvolve(m + .3 * side, L)[:N], fftconvolve(m - .3 * side, R)[:N]])
    return out


def pingpong(b, time=.375, fb=.38, taps=6, tone=4500):
    out = bus()
    src = lp(b.mean(axis=0), tone)
    for k in range(1, taps + 1):
        g = fb ** k
        d = int(time * k * SR)
        ch = k % 2
        out[ch, d:] += src[:N - d] * g
    return out


# ---------------------------------------------------------------- the film's own physics (mirrors composition.html)
def mulberry32(seed):
    s = [seed]

    def r():
        s[0] = (s[0] + 0x6D2B79F5) & 0xFFFFFFFF
        z = s[0]
        z = ((z ^ (z >> 15)) * (1 | z)) & 0xFFFFFFFF
        z = (z + (((z ^ (z >> 7)) * (61 | z)) & 0xFFFFFFFF) ^ z) & 0xFFFFFFFF
        return ((z ^ (z >> 14)) & 0xFFFFFFFF) / 4294967296
    return r


def folder_landings(W=1920, H=1080):
    """Where and when each folder in scene 2 lands (same seeded maths as the picture)."""
    U, g = min(W, H) / 1080, 5600 * min(W, H) / 1080
    r = mulberry32(11)
    out = []
    for i in range(28):
        size = 170 * U * (.75 + r() * .5)
        x = r() * (W - size)
        floor = H * (.45 + r() * .5) - size * .76
        drop = 4.0 + r() * 1.3
        r(); r()                                     # r0, r1 rotations
        y0 = -size * 1.5
        t_land = math.sqrt(2 * (floor - y0) / g)
        out.append((drop + t_land, (x + size / 2) / W * 2 - 1, size / 220))
    return out


# ---------------------------------------------------------------- instruments
def kick(vel=1.0, tail=.42):
    t = tt(tail)
    f = 44 + 150 * np.exp(-t * 32)
    body = np.sin(2 * np.pi * np.cumsum(f) / SR) * np.exp(-t * 7.5)
    click = hp(noise(.006), 2500) * np.exp(-tt(.006) * 700) * .5
    body[:len(click)] += click
    return soft(body * 1.6, 2.2) * .9 * vel


def sub_boom(d=1.6, f0=120, f1=32):
    t = tt(d)
    f = f1 + (f0 - f1) * np.exp(-t * 5)
    return soft(np.sin(2 * np.pi * np.cumsum(f) / SR) * np.exp(-t * 2.2) * 1.4, 1.8)


def snare(vel=1.0):
    t = tt(.32)
    tone = (np.sin(2 * np.pi * 186 * t) * .6 + np.sin(2 * np.pi * 332 * t) * .35) * np.exp(-t * 28)
    rattle = bp(noise(.32), 1800, 9000) * np.exp(-t * 16)
    metal = sum(np.sin(2 * np.pi * f * t) * a for f, a in ((1612, .08), (2740, .06), (4130, .04))) * np.exp(-t * 30)
    x = soft((tone + rattle * .9 + metal) * 1.3, 1.5)
    gate = np.clip((.26 - t) / .04, 0, 1)            # gated room for the 80s weight, cut clean
    room = fftconvolve(x, lp(noise(.18), 5000) * np.exp(-tt(.18) * 8) * .05)[:len(t)]
    return (x + room * 3 * gate) * .55 * vel


def clap(vel=1.0):
    x = np.zeros(int(.25 * SR))
    for k, d in enumerate((0, .009, .019, .031)):
        b = bp(noise(.25), 900, 3200) * np.exp(-tt(.25) * (60 if k < 3 else 14))
        s = int(d * SR)
        x[s:] += b[:len(x) - s] * (.8 if k < 3 else 1)
    return x * .35 * vel


def hat(open_=False, vel=1.0):
    d = .32 if open_ else .05
    t = tt(d)
    metal = sum(np.sign(np.sin(2 * np.pi * f * t)) for f in (3140, 4710, 5870, 7020, 8360)) * .12
    x = hp(noise(d) * .6 + metal, 7000) * np.exp(-t * (11 if open_ else 95))
    return x * (.13 if open_ else .09) * vel


def crash(d=2.6, vel=1.0):
    t = tt(d)
    partials = sum(np.sin(2 * np.pi * f * t + rng.uniform(0, 6)) for f in rng.uniform(3000, 11000, 40)) / 40
    x = hp(noise(d) * .7 + partials * 2.2, 3500) * np.exp(-t * 1.9) * np.clip(t / .003, 0, 1)
    return lp(x, 12000) * .24 * vel


def anvil(note, d=1.4, vel=1.0):
    """Tuned rivet strike: inharmonic FM ring on the note, with a short iron transient."""
    f, t = hz(note), tt(d)
    ring = sum(a * np.sin(2 * np.pi * f * r * t + idx * np.exp(-t * 18) * np.sin(2 * np.pi * f * r * 1.414 * t)) * np.exp(-t * dk)
               for r, a, idx, dk in ((1.0, .55, 2.4, 2.6), (2.0, .22, 1.2, 4.0), (2.76, .18, 1.6, 6.0), (5.4, .08, 1.0, 11.0)))
    hit = bp(noise(.03), 2000, 12000) * np.exp(-tt(.03) * 160) * .7
    ring[:len(hit)] += hit
    return ring * .5 * vel


def ping(note, d=.7, vel=1.0):
    f, t = hz(note), tt(d)
    return np.sin(2 * np.pi * f * t + 1.8 * np.exp(-t * 25) * np.sin(2 * np.pi * f * 3.5 * t)) * np.exp(-t * 7) * .32 * vel


def bell(note, d=3.5, vel=1.0):
    f, t = hz(note), tt(d)
    x = (np.sin(2 * np.pi * f * t + 2.2 * np.exp(-t * 3) * np.sin(2 * np.pi * f * 3.5 * t)) * np.exp(-t * 1.3)
         + .3 * np.sin(2 * np.pi * f * 2.01 * t) * np.exp(-t * 2.4))
    return x * .3 * vel


def bass_note(note, d, cutoff=1800, res=3.2, vel=1.0):
    f = hz(note)
    x = (saw(f, d) + saw(f * 1.006, d, .3)) * .5 + np.sin(2 * np.pi * f / 2 * tt(d)) * .7
    x = sweep_lp(x, lambda s: 140 + cutoff * math.exp(-s * 18), res)
    return soft(x * adsr(len(x), .003, .05, .8, .04) * 1.2, 1.6) * .42 * vel


def supersaw(notes, d, cutoff=2600, a=.004, r=.08, vel=1.0, width=.6):
    L = np.zeros(int(d * SR)); R = np.zeros_like(L)
    for n in notes:
        f = hz(n)
        for k, det in enumerate((-.012, -.006, 0, .005, .011)):
            v = saw(f * (1 + det), d, rng.uniform())
            pan = (k - 2) / 2 * width
            L += v * math.cos((pan + 1) * math.pi / 4); R += v * math.sin((pan + 1) * math.pi / 4)
    env = adsr(len(L), a, .12, .55, r)
    L, R = lp(L * env, cutoff), lp(R * env, cutoff)
    return np.stack([L, R]) / (len(notes) * 5) * 1.6 * vel


def pad(notes, d, cutoff=900, vel=1.0):
    return supersaw(notes, d, cutoff, a=.6, r=.9, vel=.7 * vel, width=1.0)


def pluck(note, d=.45, vel=1.0, bright=5200):
    f, t = hz(note), tt(d)
    x = (saw(f, d) * .6 + np.sin(2 * np.pi * f * 2 * t) * .25) * np.exp(-t * 9)
    return lp(x, bright) * .35 * vel


def whoosh(d=.7, lo=250, hi=5000, vel=1.0):
    x = noise(d)
    k = lambda s: lo + (hi - lo) * math.sin(math.pi * min(1, s / d)) ** 2
    y = sweep_lp(x, k, 1.4, 128) - sweep_lp(x, lambda s: k(s) * .35, .8, 128)
    e = np.sin(np.pi * np.clip(tt(d) / d, 0, 1)) ** 1.5
    return y * e * .55 * vel


def riser(d, vel=1.0, note=50):
    t = tt(d)
    p = t / d
    x = hp(noise(d), 600) * (p ** 2.4)
    x = sweep_lp(x, lambda s: 400 + 9000 * (s / d) ** 2, 2.2, 128)
    f = hz(note) * 2 ** (p)                                       # one octave up
    tone = (2 * ((np.cumsum(f) / SR) % 1) - 1) + (2 * ((np.cumsum(f * 1.5) / SR) % 1) - 1) * .6
    tone = lp(tone, 3000) * (p ** 3) * .25
    return (x * .55 + tone) * vel


def reverse_swell(d=.9, note=62):
    x = crash(d * 1.4)[: int(d * SR)] * 1.2 + bell(note, d) * .6
    return x[::-1] * np.linspace(0, 1, len(x)) ** 2


def thud(size=1.0, vel=1.0):
    t = tt(.22)
    body = np.sin(2 * np.pi * (95 / size + 30 * np.exp(-t * 40)) * t) * np.exp(-t * 26)
    card = bp(noise(.22), 300, 1800) * np.exp(-t * 34)
    return (body * .9 + card * .6) * .5 * vel


def keyclack(note=0, vel=1.0):
    t = tt(.14)
    click = bp(noise(.004), 3000, 9000) * np.exp(-tt(.004) * 900)
    thock = np.sin(2 * np.pi * (230 + note * 12) * t) * np.exp(-t * 45) + bp(noise(.14), 500, 1600) * np.exp(-t * 60) * .6
    thock[:len(click)] += click * 1.3
    bottom = np.zeros_like(thock); s = int(.018 * SR)
    bottom[s:] = (bp(noise(.14), 1500, 5000) * np.exp(-t * 120))[:len(t) - s] * .5
    return (thock + bottom) * .45 * vel


def zip_(vel=1.0, up=False):
    t = tt(.2)
    f = 180 + 2800 * (np.exp(-t * 22) if not up else 1 - np.exp(-t * 22))
    x = np.sin(2 * np.pi * np.cumsum(f) / SR) * np.exp(-t * 14) * .5 + bp(noise(.2), 2000, 8000) * np.exp(-t * 30) * .3
    return x * .5 * vel


def stamp(vel=1.0):
    t = tt(.6)
    low = np.sin(2 * np.pi * np.cumsum(38 + 70 * np.exp(-t * 26)) / SR) * np.exp(-t * 7)
    slap = bp(noise(.6), 600, 5000) * np.exp(-t * 48)
    rubber = np.sin(2 * np.pi * 140 * t) * np.exp(-t * 30) * .4
    return soft((low * 1.2 + slap * .9 + rubber) * 1.3, 1.6) * .6 * vel


def tinkle(note, vel=1.0):
    return ping(note, .5, .55 * vel)


def glide(d=.8):
    t = tt(d)
    f = hz(62) * 2 ** (t / d)
    return np.sin(2 * np.pi * np.cumsum(f) / SR) * np.sin(np.pi * t / d) * .14


# ---------------------------------------------------------------- arrangement
D = 50      # D3
CHORDS = [  # i  VI  III  VII   (root, triad notes for pads)
    (38, [62, 65, 69]), (34, [58, 62, 65]), (41, [60, 65, 69]), (36, [60, 64, 67])]
LEAD = [[69, 74, 77, 74], [77, 74, 70, 74], [72, 77, 81, 77], [79, 76, 72, 76]]   # one bar each, 8th-note syncopation


def chord_at(t):
    return CHORDS[int(t // (4 * BT)) % 4]


def main():
    drums, bass, music, sfx, fxv = bus(), bus(), bus(), bus(), bus()
    kicks = []

    def K(t, v=1.0):
        put(drums, kick(v), t); kicks.append(t)

    # ---- 0-4: cold open. Every <slam> on the beat, tuned anvils climbing D F A
    put(music, pad([38, 50, 57], 4.6, 380, .9), 0)
    put(music, np.sin(2 * np.pi * hz(26) * tt(4.4)) * adsr(int(4.4 * SR), .02, .5, .8, .6) * .35, 0)
    for k, (n_every, n_noun) in enumerate(((62, 50), (65, 53), (69, 57))):
        put(sfx, anvil(n_every + 12, 1.2, .7), k, pan=-.25)
        put(sfx, anvil(n_noun + 12, 1.6, 1.0), k + .5, pan=.25)
        put(sfx, anvil(n_noun, 1.6, .7), k + .5)
        K(k + .5, .9)
        put(sfx, sub_boom(.9, 90, 38) * .5, k + .5)
    for i in range(int(1.0 / S16), int(3.0 / S16)):
        put(drums, hat(vel=.45 + .3 * (i % 2 == 0)), i * S16, pan=.3 * ((i % 4) - 1.5) / 1.5)
    put(sfx, reverse_swell(.9, 74), 2.1)
    # 3.0: the letters fall apart: a cascade of tiny pings, falling in pitch, scattered in the stereo field
    for i in range(34):
        t = 3.0 + i * .026 + rng.uniform(0, .02)
        put(sfx, tinkle(98 - i - rng.integers(0, 4), .9 - i * .015), t, pan=rng.uniform(-.9, .9))
    put(sfx, whoosh(.8, 2000, 7000, .6), 2.95, pan=.2)

    # ---- 4-6: folders rain and land where the picture lands them; tension builds
    put(music, pad([38, 50, 53, 57], 2.2, 700, 1.2), 3.8)
    put(music, np.sin(2 * np.pi * hz(26) * tt(2.2)) * adsr(int(2.2 * SR), .3, .5, .9, .1) * .45, 3.8)
    for k in range(4):                                            # a heartbeat under the rain
        K(4.0 + k * BT, .55 + k * .1)
    for i in range(16):
        put(drums, hat(vel=.35 + i * .03), 4.0 + i * S16 / 2 * 2 * .5 + i * S16 * .5, pan=.3)
    for t, pan, size in folder_landings():
        put(sfx, thud(size, 1.7), t, pan=max(-1, min(1, pan)) * .8)
        put(sfx, thud(size * 1.3, .6), t + .11 + .05 * size, pan=max(-1, min(1, pan)) * .8)
    put(sfx, riser(2.2, 1.2, 50), 3.8)
    for i in range(16):                                           # snare roll accelerating into the rivet
        t = 5.0 + (1 - (1 - i / 16) ** 1.6) * .95
        put(drums, snare(.18 + i * .026), t, pan=.1)

    # ---- 6.0: THE RIVET. impact, then the groove locks
    put(sfx, sub_boom(2.2, 140, 30) * 1.1, 6.0)
    put(sfx, anvil(50, 2.5, 1.2), 6.0)
    put(sfx, anvil(62, 2.0, .8), 6.0, pan=.2)
    put(drums, crash(3.0, 1.0), 6.0, pan=-.2)
    for i in range(8):                                            # plates being laid: soft metal scrapes
        put(sfx, whoosh(.22, 1500, 6000, .25), 6.05 + i * .1, pan=-.7 + i * .2)
    for i in range(18):                                           # rivets pop: the arpeggio, left to right
        put(sfx, ping([62, 65, 69, 74, 77, 81][i % 6] + 12 * (i // 6 == 2), .8, .9), 7.0 + i * .036, pan=-.8 + i * .094)

    # ---- groove sections
    def groove(t0, t1, full=True, half=False, lead=False, lead_oct=0, stabs=True, openhat=False):
        t = t0
        while t < t1 - 1e-6:
            beat = int(round((t - 0) / BT)) % 4
            root, triad = chord_at(t)
            if half:
                if beat == 0: K(t, 1.0)
                if beat == 2: put(drums, snare(1.0), t); put(drums, clap(.8), t)
            else:
                K(t, 1.0)
                if beat in (1, 3): put(drums, snare(.9), t); put(drums, clap(.55), t, pan=.15)
            for s in range(4):                                     # 16th hats with a human hand
                ts = t + s * S16
                v = (.9 if s == 2 else .55 if s == 0 else .4) * rng.uniform(.85, 1.1)
                put(drums, hat(vel=v), ts + rng.uniform(-.003, .003), pan=.35)
            if openhat and not half:
                put(drums, hat(True, .8), t + 2 * S16, pan=-.3)
            if full and not half:                                  # rolling bass off the kick
                for s in (1, 2, 3):
                    n = root + (12 if (beat == 3 and s == 3) else 0)
                    put(bass, bass_note(n, S16 * .92, 1400 + 900 * (s == 2), 3.0, .95 if s == 2 else .8), t + s * S16)
            elif half and beat == 0:
                put(bass, bass_note(root, 4 * BT * .95, 500, 1.4, 1.0), t)
            if stabs and beat in (1, 3) and not half:              # offbeat chord stabs
                put(music, supersaw([n + 12 for n in triad], S16 * 1.6, 3800 if openhat else 2800, vel=.55), t + 2 * S16)
            if beat == 0:
                put(music, pad(triad, 4 * BT + .4, 1200 if full else 700, .8), t)
            if lead:
                bar = int(t // (4 * BT)) % 4
                if beat == 0:
                    for k, n in enumerate(LEAD[bar]):
                        put(music, pluck(n + lead_oct, .5, .75), t + [.0, .75, 1.25, 1.75][k], pan=(-.3, .3)[k % 2])
            t += BT

    groove(6.0, 10.0, full=True, stabs=False)
    groove(10.0, 16.0, full=True, lead=True)
    groove(16.0, 20.0, full=True, lead=True, openhat=True)
    groove(20.0, 27.5, full=True, lead=True, lead_oct=12, openhat=True)
    groove(28.0, 33.0, half=True, stabs=False)
    groove(33.0, 34.85, full=False, stabs=False)

    # ---- product moments (10-20)
    put(sfx, whoosh(.9, 300, 5200, 1.0), 9.75, pan=-.3)
    put(drums, crash(2.4, .8), 10.0, pan=.3)
    for i, n in enumerate((0, 3, 5, 7)):                           # Ctrl C, F2, Alt Up, Ctrl Shift N
        put(sfx, keyclack(n, 1.0), 12.0 + i * .5, pan=-.15 + i * .1)
        put(sfx, keyclack(n + 2, .7), 12.035 + i * .5, pan=.1)
        put(sfx, ping(74 + [0, 3, 7, 12][i], .5, .45), 12.0 + i * .5, pan=.2)
    put(sfx, glide(.85), 14.05, pan=.2)
    put(sfx, zip_(1.0), 16.4, pan=.4)
    put(drums, crash(2.0, .6), 16.0)
    put(sfx, zip_(1.0), 16.5, pan=-.4)
    put(sfx, zip_(1.1, up=True), 17.4)
    put(sfx, anvil(57, 1.2, .7), 17.5, pan=-.2)
    put(sfx, whoosh(1.1, 400, 3600, .7), 18.6, pan=-.6)
    for i in range(8):                                            # fill into the montage
        put(drums, snare(.35 + i * .06), 19.5 + i * S16 / 2 * 2, pan=.1)
    put(sfx, riser(.9, .7, 57), 19.1)

    # ---- montage (20-28): one card per second, alternating sides
    put(sfx, sub_boom(1.4, 110, 34) * .8, 20.0)
    put(drums, crash(2.8, 1.0), 20.0, pan=-.3)
    for i in range(8):
        put(sfx, whoosh(.45, 600, 6500, .8), 20 + i - .18, pan=(-.7 if i % 2 == 0 else .7))
        put(sfx, anvil([62, 65, 69, 67, 65, 69, 72, 74][i] + 12, .6, .35), 20 + i, pan=(.5 if i % 2 == 0 else -.5))
    put(drums, crash(1.6, .7), 24.0, pan=.3)
    for i in range(8):
        put(drums, snare(.3 + i * .08), 27.0 + i * S16 / 2 * 2)
    # 27.5-28: silence (handled by the gap between grooves)

    # ---- principles (28-33): four stamps, then the offline lift
    for i in range(4):
        put(sfx, stamp(1.0), 28.0 + i, pan=(-.15, .15)[i % 2])
        put(sfx, anvil(50 + [0, 3, 7, 10][i], 1.0, .45), 28.0 + i)
        put(sfx, zip_(.35), 28.25 + i, pan=.3)
    put(music, supersaw([62, 66, 69, 74], 1.6, 4200, a=.01, r=.6, vel=.9), 32.0)
    put(sfx, bell(86, 2.5, .6), 32.0, pan=.3)
    put(drums, crash(2.0, .7), 32.0)

    # ---- build (33-35): roll, riser, then a breath of silence
    for i in range(28):
        t = 33.0 + (1 - (1 - i / 28) ** 1.4) * 1.8
        put(drums, snare(.16 + i * .022), t, pan=.05)
    put(sfx, riser(1.85, 1.0, 57), 33.0)

    # ---- 35: the final rivet, rivets pop as a D major arpeggio, sonic logo
    put(sfx, sub_boom(2.6, 150, 28) * 1.15, 35.0)
    put(sfx, anvil(38, 3.0, 1.1), 35.0)
    put(sfx, anvil(62, 2.4, .8), 35.0, pan=-.2)
    K(35.0, 1.1)
    put(drums, crash(4.0, 1.1), 35.0, pan=.2)
    put(music, pad([50, 54, 57, 62, 66], 5.2, 1400, 1.1), 35.0)
    put(bass, np.sin(2 * np.pi * hz(38) * tt(5.0)) * adsr(int(5 * SR), .01, .5, .6, 2.0) * .35, 35.0)
    for i in range(18):
        put(sfx, ping([74, 78, 81, 86, 90, 93][i % 6] - 12 * (i // 6 == 0), .9, .8), 35.8 + i * .028, pan=-.8 + i * .094)
    for k, n in enumerate((74, 81, 86)):                           # the logo: D A D, ringing out
        put(sfx, bell(n, 4.0, 1.0), 36.4 + k * .19, pan=(-.35, 0, .35)[k])
        put(sfx, bell(n + 12, 3.0, .35), 36.4 + k * .19, pan=(.35, 0, -.35)[k])

    # ---- mix
    duck = np.ones(N)
    for tk in kicks:                                              # sidechain the bass and music to the kick
        s = int(tk * SR); e = min(N, s + int(.22 * SR))
        duck[s:e] = np.minimum(duck[s:e], 1 - .72 * np.exp(-np.arange(e - s) / SR / .07))
    bass *= duck; music *= .55 + .45 * duck
    bass[0] = hp(bass[0], 32); bass[1] = hp(bass[1], 32)
    music = np.stack([hp(music[0], 120), hp(music[1], 120)])
    delay = pingpong(music * .35 + sfx * .12, time=BT * .75, fb=.35)
    verb = reverb(music * .5 + sfx * .45 + drums * .12 + delay * .3, rt=2.2, d=3.0, bright=7000)
    room = reverb(drums * .5, rt=.35, d=.5, bright=9000, seed=3)
    mix = drums * .95 + bass * 1.0 + music * .8 + sfx * .95 + delay * .5 + verb * .42 + room * .25
    # deliberate silences
    for a_, b_ in ((27.5, 28.0), (34.85, 35.0)):
        a, b = int(a_ * SR), int(b_ * SR)
        f = int(.025 * SR)
        mix[:, max(0, a - f):a] *= np.linspace(1, 0, a - max(0, a - f))
        mix[:, a:b] = verb[:, a:b] * .42 * np.linspace(1, .2, b - a)        # only the room rings in the gap
    # glue: gentle bus compression and saturation
    level = np.convolve(np.abs(mix).mean(axis=0), np.ones(960) / 960, mode="same")
    gain = 1 / (1 + np.maximum(0, level - .25) * 1.6)
    mix = soft(mix * gain * 1.1, 1.3)
    mix = np.stack([lp(mix[0], 15000), lp(mix[1], 15000)])                # tame the air band
    end = int(DUR * SR)
    mix = mix[:, :end]
    fade = int(1.2 * SR)
    mix[:, -fade:] *= np.linspace(1, 0, fade) ** 1.5
    mix /= np.abs(mix).max() + 1e-9
    mix *= .7

    out = HERE / "out"; out.mkdir(exist_ok=True)
    pre = out / "score_pre.wav"
    with wave.open(str(pre), "wb") as w:
        w.setnchannels(2); w.setsampwidth(2); w.setframerate(SR)
        w.writeframes((np.clip(mix.T, -1, 1) * 32767).astype("<i2").tobytes())

    def measure(p):
        r = subprocess.run(["ffmpeg", "-hide_banner", "-nostats", "-i", str(p), "-af", "loudnorm=I=-14:TP=-1.5:print_format=json", "-f", "null", "-"],
                           capture_output=True, text=True)
        return json.loads(r.stderr[r.stderr.rfind("{"): r.stderr.rfind("}") + 1])
    g = -14 - float(measure(pre)["input_i"])
    dst, ceiling = out / "score.wav", -3.0
    for _ in range(6):
        subprocess.run(["ffmpeg", "-hide_banner", "-loglevel", "error", "-y", "-i", str(pre), "-af",
                        f"volume={g:.2f}dB,aresample=192000,alimiter=limit={10 ** (ceiling / 20):.4f}:attack=2:release=60:level=false,aresample=48000",
                        str(dst)])
        m = measure(dst)
        if abs(float(m["input_i"]) + 14) <= .5 and float(m["input_tp"]) <= -2.0:
            break
        if float(m["input_tp"]) > -2.0:
            ceiling -= float(m["input_tp"]) + 2.2
        g += -14 - float(m["input_i"])
    pre.unlink(missing_ok=True)
    print(f"wrote {dst}: {m['input_i']} LUFS, true peak {m['input_tp']} dBTP, LRA {m['input_lra']} LU")


if __name__ == "__main__":
    main()
