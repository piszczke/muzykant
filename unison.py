"""Chor strun: kiedy widmo pokazuje osobne szczyty i czy da sie poznac, ktora struna sie rusza (bez klinow)."""
import numpy as np
from scipy.signal import find_peaks
FS = 48000
c2r = lambda c: 2 ** (c / 1200)

def peaks_at_partial(f1, B, spread, k, T, rng, snr=30):
    """zoom na k-ty partial: heterodyna, decymacja, okno Hanna, widmo; zwraca pozycje szczytow w centach"""
    t = np.arange(int(T * FS)) / FS
    fk = lambda d: k * f1 / np.sqrt(1 + B) * c2r(d) * np.sqrt(1 + B * k * k)
    amps = rng.uniform(0.6, 1.0, len(spread))
    x = sum(a * np.exp(-1.2 * t) * np.cos(2 * np.pi * fk(d) * t + rng.uniform(0, 6.28)) for a, d in zip(amps, spread))
    x += rng.normal(0, 10 ** (-snr / 20), len(t))
    z = x * np.exp(-2j * np.pi * fk(0) * t)
    dec = 480
    z = z[: len(z) // dec * dec].reshape(-1, dec).mean(1)              # 100 Hz pasma zespolonego
    n = 1 << 14
    Z = np.abs(np.fft.fftshift(np.fft.fft(z * np.hanning(len(z)), n)))
    fr = np.fft.fftshift(np.fft.fftfreq(n, dec / FS))
    ct = 1200 * np.log2(1 + fr / fk(0))
    pk, _ = find_peaks(Z, height=0.25 * Z.max(), prominence=0.08 * Z.max())
    return np.sort(ct[pk])

if __name__ == '__main__':
    print('A4 (B=7e-4), trzy struny. Ile osobnych szczytow widac (srednio z 40 prob)')
    print('rozjazd strun'.ljust(22) + ''.join(f"partial {k}, {T:.0f} s".rjust(16) for T in (1, 2) for k in (1, 2, 4)))
    for spread in ((-1, 0, 1), (-2, 0, 2), (-4, 0, 3), (-8, 0, 6), (-12, 0, 9)):
        r = []
        for T in (1, 2):
            for k in (1, 2, 4):
                r.append(np.mean([len(peaks_at_partial(440, 7e-4, spread, k, T, np.random.default_rng(i))) for i in range(40)]))
        print(str(spread).ljust(22) + ''.join(f"{v:.1f}".rjust(16) for v in r))
    print('\nmin. rozjazd (centy) widoczny jako dwa szczyty przy oknie Hanna: 2/T / (k*f*ln2/1200)')
    for nm, f in (('A2', 110), ('A3', 220), ('A4', 440), ('A5', 880), ('A6', 1760)):
        print(nm, ' '.join(f"k={k},T={T}s: {2/T/(k*f*np.log(2)/1200):5.1f}" for T in (1, 2) for k in (1, 2, 4)))
