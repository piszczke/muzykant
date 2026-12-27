"""Liczby do bazy wiedzy: rozdzielczosc, krzywa docelowa, kolek, dudnienia."""
import numpy as np
from math import erf, exp, sqrt, log2, pi, degrees

A4 = 440.0
et = lambda m: A4 * 2 ** ((m - 69) / 12)
cents = lambda f, g: 1200 * log2(f / g)
names = ['C', 'C#', 'D', 'D#', 'E', 'F', 'F#', 'G', 'G#', 'A', 'A#', 'B']
nm = lambda m: f"{names[m % 12]}{m // 12 - 1}"

print("== 1 cent w Hz")
for m in (21, 33, 45, 57, 69, 81, 93, 105, 108):
    f = et(m)
    print(f"{nm(m):4s} f={f:9.3f} Hz  1 cent={f*(2**(1/1200)-1):.4f} Hz")

print("\n== blad zegara: ppm -> centy")
for p in (20, 50, 100):
    print(p, 'ppm =', round(1200 * log2(1 + p * 1e-6), 3), 'c')

print("\n== rozdzielczosc FFT i czas do rozdzielenia strun o 1 cent (T ~ 1/df)")
for m in (33, 45, 57, 69, 81, 93):
    row = []
    for k in (1, 2, 4, 8):
        df = k * et(m) * (2 ** (1 / 1200) - 1)
        row.append(f"k={k}: {1/df:6.2f}s")
    print(nm(m), ' '.join(row))

# Inharmonicznosc: mostek wiolinowy z Rigaud/David/Daudet 2013, basowy = wartosc startowa z tego samego papieru
sT, yT = 9.26e-2, -13.64
def B(m, sB=-8.9e-2, yB=-7.0):
    return exp(sT * m + yT) + exp(sB * m + yB)
print("\n== B(m)")
for m in (21, 33, 45, 57, 69, 81, 93, 108):
    b = B(m)
    dev = lambda n: 1200 * log2(sqrt((1 + b * n * n) / (1 + b)))
    print(f"{nm(m):4s} B={b:.2e}  partial 2: +{dev(2):.1f}c  4: +{dev(4):.1f}c  8: +{dev(8):.1f}c")

# typ oktawy rho(m)
def rho(m, k=3.5, m0=60, a=25):
    return k / 2 * (1 - erf((m - m0) / a)) + 1

def curve(yB=-7.0, sB=-8.9e-2):
    """F0 idealnej struny, rozciag liczony oktawa po oktawie i rozlozony geometrycznie na 12 poltonow."""
    b = {m: B(m, sB, yB) for m in range(9, 121)}
    # dewiacja d(m) w centach dla f1; warunek oktawowy dla pary (m, m+12) z typem rho(m)
    def octave_stretch(m):
        r = rho(m)
        # 2r-ty partial dolnej = r-ty partial gornej ; zwraca nadmiar oktawy f1 w centach
        F_ratio = 2 * sqrt((1 + b[m] * 4 * r * r) / (1 + b[m + 12] * r * r))
        f1_ratio = F_ratio * sqrt((1 + b[m + 12]) / (1 + b[m]))
        return 1200 * log2(f1_ratio / 2)
    d = {69: 0.0}
    for m in range(70, 109):
        d[m] = d[m - 1] + octave_stretch(m - 12) / 12
    for m in range(68, 20, -1):
        d[m] = d[m + 1] - octave_stretch(m) / 12
    return d
print("\n== krzywa docelowa (centy wzgledem ET, f1)")
for label, y, s in (('dobry fortepian', -7.0, -8.9e-2), ('male pianino', -5.6, -8.9e-2)):
    d = curve(y, s)
    print(label, {nm(m): round(d[m], 1) for m in (21, 24, 33, 45, 57, 69, 81, 93, 96, 105, 108)}, 'B(A0)=%.1e' % B(21, s, y))

print("\n== kolek: ile stopni na 1 cent (model idealnej struny, bez tarcia i skrecania kolka)")
E, rho_s = 200e9, 7850
pin_d, wire = 7.1e-3, 1.0e-3
for key, m, L, Ltot, w in (('C4', 60, 0.63, 0.90, 1.05e-3), ('A4', 69, 0.40, 0.60, 1.0e-3), ('A5', 81, 0.20, 0.36, 0.9e-3), ('C8', 108, 0.052, 0.20, 0.8e-3)):
    f = et(m)
    sigma = 4 * L * L * f * f * rho_s
    dff = 2 ** (1 / 1200) - 1
    dL = Ltot * 2 * dff * sigma / E
    circ = pi * (pin_d + w)
    deg = dL / circ * 360
    print(f"{key}: naprezenie {sigma/1e6:5.0f} MPa, dL={dL*1e6:.2f} um, {deg:.3f} st/cent, 30 cm klucz: {deg*pi/180*300:.2f} mm na cent")
print("polton = +%.1f%% naciagu" % ((2 ** (2 / 12) - 1) * 100), " 10c = +%.2f%%" % ((2 ** (20 / 1200) - 1) * 100))

print("\n== dudnienia ET (A4=440)")
F3, A3, C4, E4, F4, D4 = (et(x) for x in (53, 57, 60, 64, 65, 62))
print('F3-A3 tercja w. 5:4 ', round(4 * A3 - 5 * F3, 2), 'Hz')
print('A3-E4 kwinta 3:2    ', round(2 * E4 - 3 * A3, 2), 'Hz')
print('A3-D4 kwarta 4:3    ', round(3 * D4 - 4 * A3, 2), 'Hz')
print('F3-D4 seksta w. 5:3 ', round(3 * D4 - 5 * F3, 2), 'Hz')

print("\n== wodospad: hop dla fps @48k")
for fps in (30, 60):
    print(fps, 'fps -> hop', 48000 / fps, 'probek; FFT 16384 = %.0f ms, overlap %.0f%%' % (16384 / 48, 100 * (1 - 48000 / fps / 16384)))
for N in (4096, 8192, 16384, 32768):
    print(N, f"bin {48000/N:.2f} Hz, okno {N/48:.0f} ms; bin w centach przy A4: {1200*log2(1+48000/N/440):.1f}")
print("\nliczba strun wg podzialu pianito (A0-A#1 x1, B1-G#3 x2, A3-C8 x3):", 14 * 1 + (56 - 35 + 1) * 2 + (108 - 57 + 1) * 3)
