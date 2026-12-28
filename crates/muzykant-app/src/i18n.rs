//! All Polish text and the only place where keys get names.

use muzykant_core::{
    KeyIndex, Rejection,
    diagnosis::{Advice, Suspicion},
};

pub const APP: &str = "muzykant";
pub const INPUT: &str = "Wejście";
pub const INPUT_SYNTH: &str = "Pianino próbne";
pub const INPUT_DEFAULT_MIC: &str = "Domyślny mikrofon";
pub const PREVIOUS_KEY: &str = "Klawisz w dół";
pub const NEXT_KEY: &str = "Klawisz w górę";
pub const SOUNDING: &str = "Brzmi strun:";
pub const STRIKE_KEY: &str = "Uderz klawisz";
pub const LISTENING: &str = "Słucham…";
pub const TOO_LOW: &str = "Za nisko";
pub const TOO_HIGH: &str = "Za wysoko";
pub const IN_TUNE: &str = "Stroi";
pub const NO_READING: &str = "Brak odczytu";
pub const LAST_READING: &str = "Ostatni odczyt, dźwięk już wybrzmiał";
pub const TYPICAL_CURVE: &str = "Cel: krzywa typowego pianina. Diagnoza policzy ją dla Twojego.";
pub const OWN_CURVE: &str = "Cel: krzywa tego instrumentu";
pub const CHORUS: &str = "Struny z bliska, ±50 centów";
pub const CHORUS_MERGED: &str = "Strun nie da się rozdzielić";
pub const ONE_STRING: &str = "Brzmi jedna struna";
pub const NO_MICROPHONE: &str =
    "Nie widzę mikrofonu. Podłącz go i wybierz w polu „Wejście” albo użyj pianina próbnego.";

pub fn microphone_failed(reason: &str) -> String {
    format!("Mikrofon nie działa: {reason}. Sprawdź w Windows zgodę na dostęp do mikrofonu.")
}

pub fn file_failed(path: &str, reason: &str) -> String {
    format!("Nie mogę otworzyć {path}: {reason}")
}

pub fn dropouts(n: u64) -> String {
    format!("Zgubione fragmenty dźwięku: {n}")
}

pub fn frame_time(ms: f32) -> String {
    format!("klatka p95: {} ms", number(f64::from(ms), 0))
}

pub fn rejection(r: Rejection) -> &'static str {
    match r {
        Rejection::TooShort => "Dźwięk był za krótki. Przytrzymaj klawisz.",
        Rejection::Clipped => "Za głośno. Odsuń mikrofon albo uderz lżej.",
        Rejection::NoTone => "Nie słyszę tego klawisza. Uderz mocniej.",
        Rejection::KeyBelow => "To brzmi jak klawisz oktawę lub duodecymę niżej.",
        Rejection::OctaveAbove => "To brzmi jak klawisz oktawę wyżej.",
        Rejection::OtherNote => "Słyszę inny dźwięk. Sprawdź, czy to ten klawisz.",
        Rejection::Uncertain => "Odczyt niepewny. Uderz jeszcze raz.",
    }
}

/// Polish name: H is English B, B is A sharp. A4 is a¹, C5 is c², B1 is H₁.
pub fn key_name(key: KeyIndex) -> String {
    const NAMES: [&str; 12] = ["c", "cis", "d", "dis", "e", "f", "fis", "g", "gis", "a", "b", "h"];
    let midi = usize::from(key.midi());
    let name = NAMES[midi % 12];
    let upper = || {
        let (first, rest) = name.split_at(1);
        first.to_uppercase() + rest
    };
    match midi / 12 {
        1 => upper() + "₂",
        2 => upper() + "₁",
        3 => upper(),
        4 => name.to_owned(),
        o => format!("{name}{}", ["¹", "²", "³", "⁴", "⁵"][(o - 5).min(4)]),
    }
}

/// Decimal comma.
pub fn number(x: f64, decimals: usize) -> String {
    format!("{x:.decimals$}").replace('.', ",")
}

/// Decimal comma and a real minus sign; zero has no sign.
pub fn signed(x: f64, decimals: usize) -> String {
    let s = number(x.abs(), decimals);
    let zero = s.chars().all(|c| c == '0' || c == ',');
    match (zero, x < 0.0) {
        (true, _) => s,
        (false, true) => format!("−{s}"),
        (false, false) => format!("+{s}"),
    }
}

pub fn by_cents(cents: f64) -> String {
    format!("o {} centa", number(cents.abs(), 1))
}

pub fn hz_and_cents(hz: f64, cents: f64) -> String {
    format!("{} Hz   {} c", number(hz, 2), signed(cents, 1))
}

pub fn spread(cents: f64) -> String {
    format!("Rozjazd {} centa", number(cents, 1))
}

pub fn strings_visible(seen: usize, of: u8) -> String {
    format!("Widać {seen} z {of} strun")
}

pub const DIAGNOSIS: &str = "Diagnoza";
pub const PROFILE_TITLE: &str = "Które pianino?";
pub const PROFILE_HELP: &str = "Apka przejdzie z Tobą przez 88 klawiszy, od najniższego. Uderzaj raz, średnio mocno, i przytrzymaj klawisz. Każdy odczyt zapisuje się od razu, więc możesz przerwać i wrócić.";
pub const NEW_PIANO: &str = "Nowe pianino";
pub const PIANO_NAME: &str = "Nazwa";
pub const PIANO_MODEL: &str = "Marka i model";
pub const PIANO_NOTES: &str = "Uwagi";
pub const PIANO_A4: &str = "Wysokość a¹ (Hz)";
pub const MAP_HELP: &str = "Zajrzyj do środka i policz struny. Od którego klawisza zaczynają się:";
pub const MAP_TWO: &str = "dwie struny";
pub const MAP_THREE: &str = "trzy struny";
pub const MAP_PLAIN: &str = "struny bez owijki";
pub const BEGIN: &str = "Zacznij lub wznów";
pub const BACK: &str = "Wróć do miernika";
pub const TAKE_BACK: &str = "Cofnij";
pub const SKIP: &str = "Pomiń";
pub const FINISH: &str = "Podsumuj";
pub const ALL_DONE: &str = "Wszystkie klawisze gotowe";
pub const NOTHING_MEASURED: &str = "Nie ma jeszcze żadnego odczytu, więc nie ma czego podsumować.";
pub const SUSPECTS: &str = "Do sprawdzenia";
pub const NO_SUSPECTS: &str = "Żaden klawisz nie odstaje.";
pub const IN_TOLERANCE: &str = "klawiszy w tolerancji";
pub const UNCLEAR_HELP: &str =
    "Niejasne: wysokość się zgadza, ale strun nie da się rozróżnić. Unison sprawdź z klinami.";

pub fn progress(done: usize, skipped: usize) -> String {
    if skipped == 0 {
        format!("{done} z 88")
    } else {
        format!("{done} z 88, pominięte: {skipped}")
    }
}

pub fn saved(key: KeyIndex, cents: f64) -> String {
    format!("Zapisane: {} {} c", key_name(key), signed(cents, 1))
}

pub fn not_saved(key: KeyIndex, reason: &str) -> String {
    format!("Nie udało się zapisać klawisza {}: {reason}. Uderz go jeszcze raz.", key_name(key))
}

pub fn store_failed(reason: &str) -> String {
    format!("Baza pomiarów nie działa: {reason}")
}

pub fn advice(a: Advice) -> &'static str {
    match a {
        Advice::FineTuning => "Można stroić dokładnie",
        Advice::PitchRaiseFirst => "Najpierw przejście zgrubne",
        Advice::CallTechnician => "Najpierw stroiciel",
    }
}

pub fn advice_reason(a: Advice, median_cents: f64) -> String {
    let median = signed(median_cents, 1);
    match a {
        Advice::FineTuning => format!("Całość leży {median} centa od krzywej tego pianina."),
        Advice::PitchRaiseFirst => format!(
            "Całość leży {median} centa od celu. Po takiej zmianie naciągu wcześniejsze struny znów się rozstroją."
        ),
        Advice::CallTechnician => format!(
            "Całość leży {median} centa od celu, czyli ok. pół tonu. Podciąganie grozi zerwaniem strun."
        ),
    }
}

pub fn suspicion(s: Suspicion) -> String {
    match s {
        Suspicion::WideSpread(c) => format!("struny rozjechane o {} centa", number(c, 1)),
        Suspicion::StandsOut(c) => format!("odstaje od sąsiadów o {} centa", signed(c, 1)),
        Suspicion::OddInharmonicity(r) => {
            format!("nietypowa inharmoniczność, {} raza względem sąsiadów", number(r, 1))
        }
        Suspicion::NoReading => "brak odczytu".into(),
    }
}

pub fn shares(out: f64, unclear: f64) -> String {
    format!("Poza tolerancją: {}%   Niejasne: {}%", number(out, 0), number(unclear, 0))
}

pub fn measured_keys(n: usize) -> String {
    format!("Zmierzone klawisze: {n} z 88")
}

pub fn from_key(what: &str, key: u8) -> String {
    KeyIndex::new(key).map_or_else(|| what.into(), |k| format!("{what} ({})", key_name(k)))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn polish_names() {
        let name = |k| key_name(KeyIndex::new(k).unwrap());
        for (key, expected) in [
            (1, "A₂"),
            (2, "B₂"),
            (3, "H₂"),
            (4, "C₁"),
            (14, "B₁"),
            (15, "H₁"),
            (16, "C"),
            (28, "c"),
            (39, "h"),
            (40, "c¹"),
            (49, "a¹"),
            (50, "b¹"),
            (51, "h¹"),
            (52, "c²"),
            (88, "c⁵"),
        ] {
            assert_eq!(name(key), expected, "key {key}");
        }
        let all: std::collections::HashSet<_> = KeyIndex::all().map(key_name).collect();
        assert_eq!(all.len(), 88);
    }

    #[test]
    fn numbers_are_polish() {
        assert_eq!(signed(-6.04, 1), "−6,0");
        assert_eq!(signed(0.01, 1), "0,0");
        assert_eq!(signed(12.34, 1), "+12,3");
    }
}
