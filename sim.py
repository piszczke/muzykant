"""Symulacja: czy pomiar przez partiale + dopasowanie (F0, B) daje dokladnosc ponizej centa,
takze na mikrofonie laptopa, ktory nie slyszy dolu? Jedna struna, znany klawisz (tryb prowadzony)."""
import numpy as np, sys, time
from math import log2, exp, sqrt
FS = 48000
A4 = 440.0
et = lambda m: A4 * 2 ** ((m - 69) / 12)
names = ['C', 'C#', 'D', 'D#', 'E', 'F', 'F#', 'G', 'G#', 'A', 'A#', 'B']
nm = lambda m: f"{names[m % 12]}{m // 12 - 1}"
Bmodel = lambda m: exp(9.26e-2 * m - 13.64) + exp(-8.9e-2 * m - 7.0)

def parts(m):
    """ktore partiale mierzymy w danym rejestrze"""
    if m < 36: return np.arange(3, 15)
    if m < 48: return np.arange(2, 11)
    if m < 60: return np.arange(1, 9)
    if m < 72: return np.arange(1, 7)
    if m < 84: return np.arange(1, 5)
    return np.arange(1, 2)                                              # wiolin: sam 1. partial (2. jest daleko i zalezy od B)

def synth(m, dev, bmul, dur, snr_db, rng, hp=200.0):
    F0 = et(m) * 2 ** (dev / 1200)
    B = Bmodel(m) * bmul
    n = np.arange(1, 41)
    f = n * F0 * np.sqrt(1 + B * n * n)
    ok = f < 14000
    n, f = n[ok], f[ok]
    slope = np.interp(m, [21, 60, 108], [1.5, 5.0, 14.0])          # dB na partial
    a = 10 ** (-(slope * (n - 1)) / 20) * 10 ** (rng.normal(0, 4, len(n)) / 20)
    a = a * (f / hp) ** 2 / np.sqrt(1 + (f / hp) ** 4)              # mikrofon laptopa: gornoprzepustowy 2. rzedu
    t60 = 12 * 2 ** (-(m - 21) / 18) / (1 + 0.08 * (n - 1))
    t = np.arange(int(dur * FS)) / FS
    x = np.zeros_like(t)
    for fi, ai, ti in zip(f, a, t60):
        x += ai * np.exp(-6.91 * t / ti) * np.sin(2 * np.pi * fi * t + rng.uniform(0, 6.28))
    ref = np.sqrt(np.mean(x[: int(0.3 * FS)] ** 2))
    # szum rozowawy + przydzwiek sieci
    w = np.fft.rfft(rng.normal(size=len(t)))
    fr = np.fft.rfftfreq(len(t), 1 / FS)
    w *= 1 / np.sqrt(np.maximum(fr, 20))
    nz = np.fft.irfft(w, len(t))
    nz *= ref * 10 ** (-snr_db / 20) / np.sqrt(np.mean(nz ** 2))
    hum = sum(0.3 * ref * 10 ** (-snr_db / 20) * np.sin(2 * np.pi * h * t + rng.uniform(0, 6.28)) for h in (50, 100, 150))
    return x + nz + hum, f[0]

def estimate(x, m):
    N = len(x)
    nfft = 1 << int(np.ceil(np.log2(N * 4)))
    S = np.abs(np.fft.rfft(x * np.hanning(N), nfft))
    df = FS / nfft
    P = parts(m)
    L = np.log(S + 1e-12)
    floor = np.median(L[int(60 / df): int(8000 / df)])
    # 1) zgrubnie: siatka odchylka x B
    # zgrubnie na krotkim oknie (szerokie szczyty), dokladnie na dlugim
    Nc = min(N, int(0.3 * FS)); xc = x[:Nc] * np.hanning(Nc)
    Lc = np.log(np.abs(np.fft.rfft(xc, nfft)) + 1e-12); fc = np.median(Lc[int(60 / df): int(8000 / df)])
    devs = np.arange(-200, 201, 2.0)
    bs = Bmodel(m) * np.geomspace(0.3, 3.5, 15)
    F0 = et(m) * 2 ** (devs / 1200)
    best = (-1e9, 0, 0)
    for b in bs:
        fr = P[None, :] * F0[:, None] * np.sqrt(1 + b * P[None, :] ** 2)
        idx = np.clip(np.round(fr / df).astype(int), 1, len(S) - 2)
        sc = np.maximum(Lc[idx] - fc, 0).sum(1)
        i = int(np.argmax(sc))
        if sc[i] > best[0]: best = (sc[i], devs[i], b)
    _, d, b = best
    F0h = et(m) * 2 ** (d / 1200)
    # 2) dokladnie: interpolacja paraboliczna szczytow
    fn, wn, nn = [], [], []
    half = max(2, int(1.2 * (FS / N) / df))
    for p in P:
        fp = p * F0h * sqrt(1 + b * p * p)
        if fp > 12000: continue
        # okno szukania musi pokryc krok siatki (2 centy), inaczej w wiolinie przy dlugim oknie gubi szczyt
        h = max(half, int(np.ceil(0.002 * fp / df)))
        c = int(round(fp / df)); lo, hi = max(1, c - h), min(len(S) - 2, c + h)
        k = lo + int(np.argmax(L[lo:hi + 1]))
        if k in (lo, hi): continue
        y0, y1, y2 = L[k - 1], L[k], L[k + 1]
        dl = 0.5 * (y0 - y2) / (y0 - 2 * y1 + y2)
        snr = y1 - floor
        if snr < 1.5: continue
        fn.append((k + dl) * df); nn.append(p); wn.append(snr)
    fn, nn, wn = np.array(fn), np.array(nn, float), np.array(wn)
    if len(fn) == 0: return None
    # 3) odporne dopasowanie prostej (f_n/n)^2 = a + b' n^2
    for _ in range(4):
        if len(fn) < 3: break
        y = (fn / nn) ** 2; X = np.c_[np.ones_like(nn), nn ** 2]
        W = (wn * nn / fn) ** 2                                       # wyzszy partial = drobniejsza podzialka
        A = np.linalg.solve((X * W[:, None]).T @ X, (X * W[:, None]).T @ y)
        pred = nn * np.sqrt(np.maximum(X @ A, 1e-9))
        r = 1200 * np.log2(fn / pred)
        s = max(0.3, 1.4826 * np.median(np.abs(r - np.median(r))))
        keep = np.abs(r) < 3 * s
        if keep.all() or keep.sum() < 3: break
        fn, nn, wn = fn[keep], nn[keep], wn[keep]
    if len(fn) >= 3 and A[0] > 0:
        return sqrt(A[0] + A[1])                                       # f1 z modelu, takze gdy fundamentu nie slychac
    i = int(np.argmin(nn))
    return fn[i] / nn[i] if nn[i] == 1 else None

if __name__ == '__main__':
    t0 = time.time()
    keys = [21, 24, 28, 33, 40, 45, 52, 57, 60, 64, 69, 76, 81, 88, 93, 100, 105, 108]
    trials = 24
    for snr in (40, 20):
        print(f"\nSNR {snr} dB, mikrofon tnacy dol ponizej 200 Hz;  blad |cent|: mediana / 95. percentyl  (brak odczytu)")
        print('klawisz ' + ''.join(f"{T:>5.2f} s".rjust(22) for T in (0.3, 0.6, 1.0)))
        for m in keys:
            row = []
            for T in (0.3, 0.6, 1.0):
                e, miss = [], 0
                for k in range(trials):
                    rng = np.random.default_rng(1000 * m + k)
                    dev = rng.uniform(-60, 30)
                    x, f1 = synth(m, dev, rng.uniform(0.6, 1.8), 0.1 + T, snr, rng)
                    est = estimate(x[int(0.1 * FS):], m)
                    if est is None: miss += 1
                    else: e.append(abs(1200 * log2(est / f1)))
                row.append(f"{np.median(e):6.2f}/{np.percentile(e, 95):6.2f} ({miss})" if e else f"--- ({miss})")
            print(f"{nm(m):7s}" + ''.join(r.rjust(22) for r in row))
    print('czas', round(time.time() - t0, 1), 's')
