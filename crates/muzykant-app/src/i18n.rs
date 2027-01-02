//! All Polish text and the only place where keys get names.

use crate::{signal::Cue, work::Check};
use muzykant_core::{
    KeyIndex, KeyRange, Rejection, StringIndex,
    diagnosis::{Advice, Spread, Suspicion},
    drift::Fallen,
    mic::{Fault, Fitness},
    tuning::StopReason,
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
pub const STRINGS_APART: &str = "Rozjazd strun";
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
pub const PROFILE_HELP: &str = "Apka przejdzie z Tobą przez całą klawiaturę, od najniższego klawisza. Uderzaj raz, średnio mocno, i przytrzymaj klawisz. Każdy odczyt zapisuje się od razu, więc możesz przerwać i wrócić.";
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

pub fn progress(done: usize, skipped: usize, all: usize) -> String {
    if skipped == 0 {
        format!("{done} z {all}")
    } else {
        format!("{done} z {all}, pominięte: {skipped}")
    }
}

/// An estimate, so it does not pretend to know the minute.
pub fn time_left(s: f64, in_full: bool) -> String {
    let min = ((s / 60.0).ceil() as u64).max(1);
    let min = if min > 10 { min.div_ceil(5) * 5 } else { min };
    let time = match (min / 60, min % 60) {
        (0, min) => format!("{min} min"),
        (h, 0) => format!("{h} h"),
        (h, min) => format!("{h} h {min} min"),
    };
    if in_full { format!("zostało ok. {time}") } else { format!("ok. {time}") }
}

pub const NOW: &str = "teraz";
pub const EARLIER: &str = "przedtem";
pub const NOTHING_FELL: &str = "Żaden klawisz nie spadł wyraźnie bardziej niż sąsiedzi.";
pub const FALLEN_HELP: &str = "Kołek może nie trzymać. Przy całym klawiszu nie wiadomo, która to struna: pokaże to strojenie z klinami.";

pub fn since(days: i64) -> String {
    match days {
        0 => "Od pomiaru z ostatniej doby".into(),
        1 => "Od pomiaru sprzed 1 dnia".into(),
        d => format!("Od pomiaru sprzed {d} dni"),
    }
}

pub fn drifted(cents: f64) -> String {
    format!("Całość zmieniła się o {} centa.", signed(cents, 1))
}

pub fn fallen(f: &Fallen) -> String {
    let (own, around) = (number(-f.cents, 1), signed(f.around_cents, 1));
    let key = key_name(f.key);
    match f.string {
        Some(s) => format!(
            "{key}, struna {} od lewej: między strojeniami spadła o {own} centa, inne: {around}",
            s.get()
        ),
        None => format!("{key}: spadł o {own} centa, sąsiedzi: {around}"),
    }
}

pub const OUTCOME_TITLE: &str = "Po strojeniu";
pub const BEFORE: &str = "przed";
pub const AFTER: &str = "po";
pub const MEASURE_AGAIN: &str = "Zmierz od nowa";
pub const OUTCOME_HELP: &str = "Zmierz całość jeszcze raz po godzinie i następnego dnia. Dopiero wtedy widać, czy kołki trzymają.";

pub fn outcome(keys: usize, before: f32, after: f32) -> String {
    let (before, after) = (percent(before), percent(after));
    format!("Nastrojone klawisze: {keys}. W tolerancji przed strojeniem: {before}, po: {after}.")
}

pub fn cents_mark(cents: f64) -> String {
    format!("{} c", signed(cents, 0))
}

pub fn offset_under_pointer(key: KeyIndex, now: Option<f64>, before: Option<f64>) -> String {
    let value = |c: Option<f64>| c.map_or("brak odczytu".into(), |c| format!("{} c", signed(c, 1)));
    match before {
        Some(_) => format!("{}: {}, przedtem {}", key_name(key), value(now), value(before)),
        None => format!("{}: {}", key_name(key), value(now)),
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

pub fn measured_keys(n: usize, all: usize) -> String {
    format!("Zmierzone klawisze: {n} z {all}")
}

pub fn from_key(what: &str, key: u8) -> String {
    KeyIndex::new(key).map_or_else(|| what.into(), |k| format!("{what} ({})", key_name(k)))
}

pub const TUNING: &str = "Strojenie";
pub const TUNING_NEEDS_DIAGNOSIS: &str = "Najpierw zrób diagnozę tego pianina i kliknij „Podsumuj”. Bez niej nie ma krzywej, do której można stroić.";
pub const BAD_CURVE: &str = "Z tej diagnozy wyszła krzywa, do której nie wolno stroić: któryś klawisz odbiega o ponad pół tonu. Zrób diagnozę jeszcze raz.";
pub const CHECKLIST_TITLE: &str = "Zanim ruszysz kołek";
pub const CHECKLIST_HELP: &str = "Zaznacz wszystko, co się zgadza. Progi bezpieczeństwa sprawdzono dotąd tylko na pianinie próbnym, więc kręć po trochu i słuchaj.";
pub const CHECKLIST: [&str; 5] = [
    "Mam na sobie okulary ochronne. Pękająca struna potrafi uderzyć.",
    "Klucz pasuje do kołków i wchodzi do końca.",
    "Mam kliny do wyciszania strun.",
    "Struny nie mają rdzy ani pęknięć. Jeśli mają, dzwonię do stroiciela.",
    "Wiem, że w prawo znaczy wyżej, a ruch klucza jest ledwo widoczny.",
];
pub const JOB_TITLE: &str = "Co stroimy?";
pub const JOB_WHOLE: &str = "Całe pianino";
pub const JOB_TEMPERAMENT: &str = "Oktawa f–f¹";
pub const JOB_WORST: &str = "Najgorsze klawisze";
pub const JOB_BETWEEN: &str = "Własny zakres";
pub const JOB_WORST_COUNT: &str = "najwyżej tyle, od najgorszego";
pub const JOB_FROM: &str = "od klawisza";
pub const JOB_TO: &str = "do klawisza";
pub const JOB_EMPTY: &str = "Ostatnia diagnoza nie pokazała tu nic do strojenia.";
pub const STRIP: &str = "Mam taśmę filcową: najpierw wszystkie struny środkowe, potem boczne";
pub const STRIP_HELP: &str = "Wciśnij taśmę między chóry po trzy struny, zanim zaczniesz. Klawisze z jedną lub dwiema strunami stroisz jak zwykle, z klinami.";
pub const ON_STRIP: &str = "Boczne struny wycisza taśma.";
pub const STRIP_OUT: &str = "Środkowe gotowe, wyjmij taśmę.";
pub const NOT_IN_JOB: &str =
    "Tego klawisza nie ma w wybranym zakresie. Żeby go stroić, zakończ i wybierz inny zakres.";

pub fn job(keys: usize, strings: usize) -> String {
    format!("Klawisze: {keys}   Struny: {strings}")
}

/// Under the icon and in full.
pub const SOUNDS: (&str, &str) = ("Dźwięk", "Sygnały dźwiękowe");
pub const FAR: (&str, &str) = ("Z daleka", "Widok z daleka");
pub const SIGNALS_TITLE: &str = "Sygnały, pedał i pad";
pub const SIGNALS_ON: &str = "Dźwięki przy strojeniu (klawisz D)";
pub const SIGNALS_HELP: &str = "Po każdym uderzeniu usłyszysz, co dalej, bez patrzenia na ekran. Uderzaj dopiero po sygnale: przez pół sekundy od niego apka nie słucha. Słuchawki lub głośnik na kablu, bo Bluetooth się spóźnia. Kliknij, żeby posłuchać:";
pub const PEDAL_HELP: &str = "Pedał do przewracania stron: prawy potwierdza kliny, lewy powtarza ostatni sygnał. Po STOP pedał nie działa: sprawdź kołek i naciśnij spację.";
pub const PAD_HELP: &str = "Pad Xbox: A potwierdza kliny, X powtarza sygnał, Y pomija strunę, Menu włącza widok z daleka. Po STOP podejdź, sprawdź kołek i naciśnij spację.";
pub const PAD_CONNECTED: &str = "Pad połączony.";
pub const PAD_MISSING: &str =
    "Nie widzę pada. Połączysz go w ustawieniach Bluetooth systemu Windows.";
pub const NO_SPEAKER: &str = "Nie widzę głośnika ani słuchawek, więc sygnałów nie będzie.";

pub fn speaker_failed(reason: &str) -> String {
    format!("Dźwięk nie działa: {reason}. Sygnałów nie będzie.")
}

/// What a signal sounds like, and what it means.
pub fn cue(cue: Cue) -> (&'static str, &'static str) {
    match cue {
        Cue::Up => ("Dwa tony w górę", "naciągnij i uderz"),
        Cue::Down => ("Dwa tony w dół", "poluzuj i uderz"),
        Cue::Again => ("Jeden krótki", "puść klucz i uderz mocno"),
        Cue::Done => ("Trzy tony w górę", "gotowe, przełóż kliny"),
        Cue::Look => ("Jeden długi, niski", "spójrz na ekran"),
        Cue::Stop => ("Syrena", "STOP, puść klucz"),
    }
}

pub const START_TUNING: &str = "Zaczynam stroić";
pub const MUTES_READY: &str = "Kliny i klucz gotowe (spacja)";
pub const PIN_CHECKED: &str = "Sprawdzone, uderzę od nowa (spacja)";
pub const STOP: &str = "STOP";
pub const TIGHTEN: &str = "Naciągnij";
pub const LOOSEN: &str = "Poluzuj";
pub const STRIKE_ONLY: &str = "Uderz, nie kręć";
pub const STRIKE_FIRMLY: &str = "Uderz mocno";
pub const HOLD_HELP: &str = "Stroi. Puść klucz: sprawdzam, czy kołek trzyma.";
pub const SKIP_CHECK: &str = "Pomiń test";
pub const MUTES_OUT: &str = "Wyjmij kliny";
pub const MUTES_ARE_OUT: &str = "Kliny wyjęte (spacja)";
pub const WHOLE_HELP: &str = "Na koniec cały klawisz: wszystkie struny razem, jedno uderzenie.";
pub const KEY_MOVED: &str = "Klawisz nie stroi";
pub const KEY_MOVED_HELP: &str =
    "Uderz jeszcze raz, żeby się upewnić. Jeden mikrofon nie wskaże, która to struna.";
pub const REDO_KEY: &str = "Popraw klawisz (spacja)";
pub const THEN_STRIKE: &str = "Potem uderz klawisz.";
pub const SET_MUTES: &str = "Ustaw kliny";
pub const PUT_LEVER: &str = "Załóż klucz";
pub const SKIP_STRING: &str = "Pomiń strunę";
pub const END_TUNING: &str = "Zakończ";
pub const TUNING_DONE: &str = "Wszystkie struny gotowe";
pub const TUNING_DONE_HELP: &str =
    "Wyjmij kliny i zrób nową diagnozę. Dopiero ona pokaże, czy strój się trzyma.";
pub const TO_CURVE: &str = "Cel: krzywa tego pianina.";
pub const TO_UNISON: &str = "Cel: unison z pierwszą struną tego klawisza.";
pub const TEST_STRIKE: &str = "Próbne: uderz";
pub const TEST_TURN: &str = "Próbne: obróć kołek";

pub fn string_name(string: StringIndex, of: u8) -> &'static str {
    match (string.get(), of) {
        (_, 1) => "jedyna struna",
        (1, _) => "struna lewa",
        (2, 3) => "struna środkowa",
        _ => "struna prawa",
    }
}

pub fn card_title(key: KeyIndex, string: StringIndex, of: u8) -> String {
    format!("{}, {}", key_name(key), string_name(string, of))
}

pub fn mutes(strings: &[StringIndex], of: u8) -> String {
    let names: Vec<_> =
        strings.iter().map(|s| string_name(*s, of).trim_start_matches("struna ")).collect();
    if names.is_empty() { "Bez klinów.".into() } else { format!("Wycisz: {}.", names.join(" i ")) }
}

pub fn step(step_cents: f64, left_cents: f64) -> String {
    let step = number(step_cents, 1);
    if left_cents - step_cents < 0.05 {
        format!("o {step} centa")
    } else {
        format!("o {step} centa, do celu {}", number(left_cents, 1))
    }
}

pub fn hold(strikes_left: u32) -> String {
    if strikes_left == 1 { "jeszcze raz".into() } else { format!("jeszcze {strikes_left} razy") }
}

pub fn slipped(cents: f64) -> String {
    format!("Struna sama przesunęła się o {} centa.", signed(cents, 1))
}

pub fn whole_title(key: KeyIndex) -> String {
    format!("{}, cały klawisz", key_name(key))
}

pub fn check(c: Check) -> String {
    let spread = match c.spread {
        Spread::OneString => String::new(),
        Spread::Cents(s) => format!(", rozjazd {}", number(s, 1)),
        Spread::Unresolved(limit) => format!(", rozjazd poniżej {}", number(limit, 1)),
    };
    format!("{} centa{spread}", signed(c.offset_cents, 1))
}

pub fn key_passed(c: Check) -> String {
    format!("{} gotowy: {}.", key_name(c.key), check(c))
}

pub fn strings_done(done: usize, total: usize) -> String {
    format!("Struny: {done} z {total}")
}

pub fn stop_reason(reason: StopReason) -> &'static str {
    match reason {
        StopReason::NoResponse => {
            "Struna nie reaguje. Klucz jest pewnie na innym kołku. Zdejmij go i sprawdź."
        }
        StopReason::WrongWay => "Struna idzie w złą stronę. Sprawdź kołek i kierunek.",
        StopReason::TooHigh => "Struna jest za wysoko. Nie naciągaj dalej, sprawdź kołek.",
        StopReason::Blind => {
            "Nie słyszę struny, więc nie wiem, co się z nią dzieje. Sprawdź kliny."
        }
        StopReason::TooLow => {
            "Struna jest dużo za nisko na strojenie dokładne. Pomiń ją albo zapytaj stroiciela."
        }
    }
}

pub const HEARD_NOTHING: &str = "cisza";
pub const HEARD: &str = "Słychać teraz";
pub const LIGHT: (&str, &str) = ("Jasny", "Jasny motyw");
pub const SHEET: (&str, &str) = ("Ściąga", "Ściąga");
pub const TUTORIAL: (&str, &str) = ("Samouczek", "Samouczek");
pub const KEYBOARD: &str = "Klawiatura";
pub const KEYBOARD_CUSTOM: &str = "Inna:";
pub const KEYBOARD_FIRST: &str = "pierwszy klawisz";
pub const KEYBOARD_LAST: &str = "ostatni klawisz";
pub const BACK_STEP: &str = "Wstecz";
pub const NEXT_STEP: &str = "Dalej";
pub const USE_TEST_PIANO: &str = "Włącz pianino próbne";
pub const END_TUTORIAL: &str = "Zaczynam";
pub const CLOSE: &str = "Zamknij (Esc)";
pub const SHORTCUTS_TITLE: &str = "Skróty";
pub const SHORTCUTS: [(&str, &str); 13] = [
    ("Strzałki", "poprzedni i następny klawisz, poza strojeniem"),
    ("S", "ściąga o wybranym klawiszu"),
    ("I", "samouczek"),
    ("Z", "zgłasza zły odczyt"),
    ("M", "jasny lub ciemny motyw"),
    ("F", "siatka częstotliwości"),
    ("P", "pokazuje i chowa pięciolinię"),
    ("Spacja", "potwierdzenie klinów przy strojeniu"),
    ("D", "sygnały dźwiękowe przy strojeniu"),
    ("W", "widok z daleka przy strojeniu"),
    ("Pedał", "przy strojeniu: prawy potwierdza, lewy powtarza sygnał"),
    (
        "Pad Xbox",
        "krzyżak: klawisz lub oktawa, X: zły odczyt, Y: ściąga, Menu: diagnoza, B: wstecz",
    ),
    (
        "Pad przy strojeniu",
        "A: potwierdza, X: powtarza sygnał, Y: pomija strunę, Menu: widok z daleka",
    ),
];

pub fn db(level: f64) -> String {
    format!("{} dB", signed(level, 0).trim_start_matches('+'))
}

pub fn hz_label(hz: f64) -> String {
    if hz >= 1000.0 {
        format!("{} kHz", number(hz / 1000.0, 0))
    } else {
        format!("{} Hz", number(hz, 0))
    }
}

/// What lies under the pointer in the spectrum.
pub fn under_pointer(hz: f64, key: Option<KeyIndex>, level_db: f64) -> String {
    let name = key.map(key_name).unwrap_or_default();
    format!("{} Hz   {name}   {}", number(hz, 1), db(level_db))
}

pub fn keyboard(range: KeyRange) -> String {
    let (first, last) = (key_name(range.first()), key_name(range.last()));
    format!("{} klawiszy ({first}–{last})", range.count())
}

pub fn heard_key(key: KeyIndex) -> String {
    format!("klawisz {}, po angielsku {}", key.get(), english_name(key))
}

/// How far the note was moved to fit on the staff.
pub fn octave_shift(octaves: i32) -> &'static str {
    match octaves {
        1 => "zapis oktawę niżej (8va)",
        2.. => "zapis dwie oktawy niżej (15ma)",
        -1 => "zapis oktawę wyżej (8vb)",
        ..=-2 => "zapis dwie oktawy wyżej (15mb)",
        0 => "",
    }
}

/// Scientific name, as in most programs and English books: B is Polish H.
pub fn english_name(key: KeyIndex) -> String {
    const NAMES: [&str; 12] = ["C", "C#", "D", "D#", "E", "F", "F#", "G", "G#", "A", "A#", "B"];
    let midi = usize::from(key.midi());
    format!("{}{}", NAMES[midi % 12], midi / 12 - 1)
}

fn octave_name(key: KeyIndex) -> &'static str {
    match key.midi() / 12 {
        1 => "subkontra",
        2 => "kontra",
        3 => "wielka",
        4 => "mała",
        5 => "razkreślna",
        6 => "dwukreślna",
        7 => "trzykreślna",
        8 => "czterokreślna",
        _ => "pięciokreślna",
    }
}

pub fn sheet_title(key: KeyIndex) -> String {
    format!("{}, klawisz {}", key_name(key), key.get())
}

pub fn sheet_names(key: KeyIndex) -> String {
    let warning = match key.midi() % 12 {
        10 => " Polskie B to angielskie A#, czyli B flat.",
        11 => " Polskie H to angielskie B.",
        _ => "",
    };
    format!(
        "Oktawa {}. Po angielsku {}, MIDI {}.{warning}",
        octave_name(key),
        english_name(key),
        key.midi()
    )
}

pub fn sheet_target(hz: f64, stretch_cents: f64) -> String {
    format!(
        "Cel: {} Hz. To {} centa względem stroju równomiernego, bo struny pianina są sztywne.",
        number(hz, 2),
        signed(stretch_cents, 1)
    )
}

pub fn sheet_strings(strings: u8, wound: bool) -> String {
    let kind = if wound { "owijane miedzią" } else { "gładkie" };
    match strings {
        1 => format!("Jedna struna, {}.", if wound { "owijana miedzią" } else { "gładka" }),
        2 => format!("Dwie struny, {kind}. Kolejność strojenia: lewa, prawa."),
        _ => format!("Trzy struny, {kind}. Kolejność strojenia: środkowa, lewa, prawa."),
    }
}

pub fn sheet_cent(hz_per_cent: f64) -> String {
    format!(
        "1 cent to tutaj {} Hz. Dwie struny rozjechane o 5 centów dudnią {} raza na sekundę.",
        number(hz_per_cent, 3),
        number(5.0 * hz_per_cent, 1)
    )
}

pub const SHEET_PARTIALS: &str = "Alikwoty, czyli prążki na wodospadzie";

pub fn sheet_partial(n: u32, hz: f64, cents: f64) -> String {
    format!("{n}.   {} Hz   ({} c od wielokrotności)", number(hz, 1), signed(cents, 1))
}

pub fn sheet_last(cents: f64) -> String {
    format!("Ostatni odczyt: {} centa od celu.", signed(cents, 1))
}

/// What to expect from this part of the keyboard.
pub fn sheet_advice(key: KeyIndex) -> &'static str {
    match key.midi() {
        ..36 => {
            "Najniższy dźwięk struny jest tu tak cichy, że mikrofon często go nie łapie. Apka liczy wysokość z wyższych prążków. Przytrzymaj klawisz co najmniej 2 sekundy."
        }
        36..48 => {
            "Bas brzmi długo, więc odczyt jest spokojny. Uderzaj średnio mocno i czekaj, aż poprzedni dźwięk zgaśnie."
        }
        48..60 => {
            "W tej okolicy, w oktawie f–f¹, zaczyna się strojenie. Gdy struny klawisza się rozjadą, słychać falowanie."
        }
        60..72 => {
            "Najwygodniejszy rejestr do nauki: dźwięk jest głośny, długi i ma wyraźne prążki. Zacznij ćwiczenia tutaj."
        }
        72..84 => "Dźwięk gaśnie szybciej, a kołek reaguje mocniej. Małe ruchy klucza.",
        _ => {
            "Dźwięk trwa ułamek sekundy i ma jeden wyraźny prążek. Uderzaj mocniej i powtarzaj. Najwyższe klawisze nie mają tłumików."
        }
    }
}

/// Title and text of each step of the tutorial, in the order of `tutorial::PLACES`.
pub const TUTORIAL_STEPS: [(&str, &str); 11] = [
    (
        "Pianino bez pianina",
        "Nie potrzebujesz teraz instrumentu ani mikrofonu. Pianino próbne jest rozstrojone i samo gra klawisz, który wskażesz. Włączysz je przyciskiem poniżej albo w polu „Wejście”. Możesz tu wszystko klikać, niczego nie zepsujesz.",
    ),
    (
        "Widmo",
        "Każdy szczyt to jedna częstotliwość w dźwięku. Im wyżej, tym głośniej: skala po lewej jest w decybelach, a 0 dB to najgłośniejszy dźwięk, jaki przyjmie wejście. Najedź myszą, żeby odczytać częstotliwość.",
    ),
    (
        "Wodospad",
        "To samo widmo w czasie. Nowy dźwięk pojawia się na górze i spływa w dół. Jedna struna daje wiele prążków: pierwszy to wysokość klawisza, kolejne leżą coraz gęściej po prawej. Pionowe linie to częstotliwości, włączasz je klawiszem F.",
    ),
    (
        "Klawiatura",
        "Kliknij klawisz albo użyj strzałek. Każdy prążek spada na klawisz o tej samej wysokości. Kropka u góry pokazuje, co słychać, a kolor na dole wynik: niebieski za nisko, pomarańczowy za wysoko, zielony stroi. Liczbę klawiszy zmienisz w polu „Klawiatura”.",
    ),
    (
        "Karta z wynikiem",
        "Najważniejsze miejsce. Mówi, czy klawisz jest za nisko, czy za wysoko, i o ile centów. 100 centów to odległość do sąsiedniego klawisza, a różnicę 5 centów wiele osób już słyszy.",
    ),
    (
        "Igła",
        "Środek to cel. Skala sama zmienia się z ±50 na ±5 centów, gdy jesteś blisko, więc patrz na liczby przy łuku. Pasek pod spodem płynie w prawo, gdy jest za wysoko, w lewo, gdy za nisko, a stoi, gdy stroi.",
    ),
    (
        "Struny z bliska",
        "Klawisz ma zwykle trzy struny. Gdy się rozjadą, widać tu kilka smug zamiast jednej. Poćwicz: ustaw u góry „Brzmi strun” na 1, a potem na 3, i porównaj.",
    ),
    (
        "Pięciolinia",
        "Kulka leci do dźwięku, który słychać teraz, nawet gdy nie jest to wybrany klawisz. To tylko podgląd: do strojenia służą karta i igła. Bardzo niskie i wysokie dźwięki są przesunięte o oktawę lub dwie, a napis obok o tym mówi. Gdy rozprasza, klawisz P ją chowa, a wodospad zajmuje jej miejsce.",
    ),
    (
        "Diagnoza",
        "Przycisk „Diagnoza” prowadzi przez całą klawiaturę. Wpisz nazwę, na przykład „Próbne”, i kliknij „Zacznij lub wznów”. Wynik zapisuje się po każdym klawiszu, więc możesz przerwać w dowolnej chwili.",
    ),
    (
        "Strojenie",
        "Po diagnozie kliknij „Podsumuj”, a potem „Strojenie”. Karta podaje jedno polecenie naraz. Na pianinie próbnym kołek obracasz przyciskiem „Próbne: obróć kołek”. Uderz dwa razy bez obracania, a zobaczysz, jak działa STOP.",
    ),
    (
        "Pierwsze ćwiczenie",
        "Zostań przy a¹, ustaw „Brzmi strun” na 1 i przeczytaj kartę. Potem przejdź strzałką o kilka klawiszy i zgadnij z igły, co powie karta. Klawisz S pokaże ściągę o wybranym klawiszu, a I wróci do samouczka.",
    ),
];

pub fn step_of(step: usize, steps: usize) -> String {
    format!("{step} z {steps}")
}

pub const REPORT: &str = "Zły odczyt (Z)";
pub const REPORT_HELP: &str =
    "Zapisuje na tym komputerze nagranie ostatniego uderzenia i to, co apka z niego odczytała.";

pub fn reported(path: &str) -> String {
    format!("Zapisane. Do zgłoszenia dołącz ten plik i leżący obok plik .json: {path}")
}

pub const UPDATE_LOOK: &str = "Sprawdź nową wersję";
pub const UPDATE_ALWAYS: &str = "sprawdzaj przy każdym starcie";
pub const UPDATE_HELP: &str = "To jedyna chwila, gdy apka łączy się z siecią: pyta GitHub o numer ostatniego wydania. Niczego nie pobiera i nie wysyła danych o Tobie ani o pianinie.";
pub const UPDATE_LOOKING: &str = "Pytam GitHub…";
pub const UPDATE_LATEST: &str = "Masz najnowszą wersję.";
pub const UPDATE_ODD_ANSWER: &str = "niezrozumiała odpowiedź";
pub const UPDATE_ONLY_WINDOWS: &str = "wydania są tylko dla Windows";

pub fn version(number: &str) -> String {
    format!("Wersja {number}")
}

pub fn update_newer(number: &str) -> String {
    format!("Jest nowa wersja {number}. Pobierz ją stąd: {}", crate::update::PAGE)
}

pub fn update_failed(why: &str) -> String {
    format!("Nie udało się sprawdzić wersji: {why}")
}

pub const MIC_TEST: &str = "Test mikrofonu";
pub const MIC_HELP: &str = "Laptopy i słuchawki często same poprawiają dźwięk pod rozmowy: tłumią szum i wyrównują głośność. Długi dźwięk struny biorą wtedy za szum i wyciszają. Zrób oba testy, każdy trwa 15 sekund. Najważniejszy jest kamerton.";
pub const MIC_STOP: &str = "Przerwij";
pub const MIC_SPEAKER: &str = "1. Głośnik";
pub const MIC_SPEAKER_HELP: &str = "Ustaw głośność komputera na około połowę i zachowaj ciszę. Apka zagra siedem tonów, ton głośny i cichy, a na końcu jeden długi. Sprawdzi szum, pasmo i to, czy mikrofon nie zmienia głośności.";
pub const MIC_SPEAKER_START: &str = "Zagraj i posłuchaj";
pub const MIC_FORK: &str = "2. Kamerton";
pub const MIC_FORK_HELP: &str = "Kliknij, potem uderz kamertonem o kolano lub gumę i postaw stopkę na blacie obok mikrofonu. Nie ruszaj go, aż pasek dojdzie do końca. Kamerton nie zależy od komputera, więc sprawdza też wysokość dźwięku.";
pub const MIC_FORK_START: &str = "Słuchaj kamertonu";
pub const MIC_FORK_HZ: &str = "Hz, liczba wybita na kamertonie";
pub const MIC_CLEAN: &str = "Bez zastrzeżeń.";
pub const SPEAKER_MUTED: &str =
    "Apka działa z opcją --silent, więc nie użyje głośnika. Zrób test z kamertonem.";
pub const MIC_FIX: &str = "Gdy mikrofon poprawia dźwięk, wejdź w Ustawienia Windows, System, Dźwięk, Twój mikrofon i wyłącz „Ulepszenia audio”. Sprawdź też program producenta (np. Dolby, Realtek, Nahimic) i efekty w szybkich ustawieniach: skupienie na głosie. W słuchawkach z mikrofonem redukcji często nie da się wyłączyć. Wtedy weź inny mikrofon.";

pub fn mic_unknown(name: &str) -> String {
    format!(
        "Mikrofon „{name}” nie był jeszcze sprawdzony. Zrób test, zanim zaczniesz: trwa pół minuty."
    )
}

pub fn mic_known_bad(name: &str) -> String {
    format!("Mikrofon „{name}” wypadł w teście źle. Odczyty mogą być błędne.")
}

pub fn mic_known_good(name: &str) -> String {
    format!("Mikrofon „{name}” przeszedł test.")
}

pub fn mic_last_time(fit: bool) -> &'static str {
    if fit {
        "Poprzedni test tego mikrofonu wypadł dobrze."
    } else {
        "Poprzedni test tego mikrofonu wypadł źle."
    }
}

pub fn mic_fitness(fitness: Fitness) -> &'static str {
    match fitness {
        Fitness::Good => "Mikrofon nadaje się do strojenia.",
        Fitness::SpeakerInDoubt => {
            "Mikrofon nadaje się do strojenia. Kamerton wypadł czysto, więc uwagi z testu 1 to raczej głośnik, pokój albo tłumienie echa."
        }
        Fitness::Bad => {
            "Ten mikrofon zniekształca dźwięk. Nie strój z nim, dopóki test nie przejdzie."
        }
        Fitness::NeedsSpeaker => "Kamerton w porządku. Został test z głośnikiem.",
        Fitness::NeedsFork => "Jeszcze nie wiadomo. Potrzebny jest udany test z kamertonem.",
    }
}

/// What was found, in words; `fork` says in which test.
pub fn mic_fault(fault: Fault, fork: bool) -> String {
    match fault {
        Fault::Silent => "Zupełna cisza, same zera. Mikrofon jest wyciszony albo Windows nie pozwala apkom go słuchać (Ustawienia, Prywatność, Mikrofon).".into(),
        Fault::NotHeard if fork => "Nie słyszę kamertonu. Uderz mocniej, postaw go bliżej mikrofonu i sprawdź wpisaną częstotliwość.".into(),
        Fault::NotHeard => "Nie słyszę tonów. Podgłośnij komputer i odłącz słuchawki. Jeśli było głośno, mikrofon usuwa dźwięk własnego głośnika (tłumienie echa).".into(),
        Fault::Clipped => "Za głośno, dźwięk jest obcięty. Przycisz albo odsuń i powtórz.".into(),
        Fault::Gated => "Mikrofon wycina ciche dźwięki do zera (bramka szumów). Końcówki dźwięku strun przepadną.".into(),
        Fault::NarrowBand(hz) => format!(
            "Pasmo jak w telefonie: powyżej {} nic nie słychać. Tak działają mikrofony słuchawek Bluetooth.",
            hz_label(hz)
        ),
        Fault::LongTone(db) => format!(
            "Długi ton zmienił głośność o {} dB. Wygląda to na tłumienie szumu lub automatyczne wzmocnienie. Mogą to też robić ulepszenia głośnika.",
            signed(db, 0)
        ),
        Fault::Step(db) => format!(
            "Ton cichszy o 20 dB wyszedł cichszy o {} dB. Coś wyrównuje głośność: mikrofon albo ulepszenia głośnika.",
            number(db, 0)
        ),
        Fault::Pitch(cents) if fork => format!(
            "Wysokość różni się od kamertonu o {} centa. Sprawdź wybitą liczbę i powtórz. Jeśli wynik wraca, kamerton jest niedokładny albo system źle podaje częstotliwość próbkowania.",
            signed(cents, 1)
        ),
        Fault::Pitch(cents) => format!(
            "Ton wrócił przesunięty o {} centa. Mikrofon i głośnik mają różne zegary albo system źle przelicza dźwięk.",
            signed(cents, 1)
        ),
        Fault::Unsteady => "Dźwięk urwał się albo skakał. Powtórz i nie ruszaj kamertonem. Jeśli kamerton dalej słychać, a wynik wraca, mikrofon tłumi długie dźwięki.".into(),
        Fault::NotFading => "Kamerton powinien cichnąć, a poziom stał w miejscu. Mikrofon sam podnosi czułość (automatyczne wzmocnienie).".into(),
        Fault::CutOff(db) => format!(
            "Pod koniec dźwięk gasł za szybko, o {} dB. Mikrofon tłumi długie dźwięki albo kamerton się poruszył. Powtórz, żeby sprawdzić.",
            number(db, 0)
        ),
    }
}

pub fn percent(part: f32) -> String {
    format!("{}%", number(f64::from(part) * 100.0, 0))
}

pub fn mic_noise(db: f64) -> String {
    format!("Szum w ciszy: {} dB", signed(db, 0))
}

pub fn mic_scale(heard: &[String], missing: &[String]) -> String {
    if missing.is_empty() {
        return format!("Słychać wszystkie tony, {} do {}", heard[0], heard[heard.len() - 1]);
    }
    format!("Słychać: {}. Brak: {}", heard.join(", "), missing.join(", "))
}

pub const MIC_BASS: &str = "Brak najniższych tonów to zwykle mały głośnik, nie mikrofon.";

pub fn mic_step(db: f64) -> String {
    format!("Ton cichszy o 20 dB: zmierzono {} dB", number(db, 1))
}

pub fn mic_long(db: f64) -> String {
    format!("Głośność długiego tonu: zmiana o {} dB", signed(db, 1))
}

pub fn mic_pitch(hz: f64, cents: f64) -> String {
    format!("Wysokość: {} Hz, {} centa od kamertonu", number(hz, 2), signed(cents, 1))
}

pub fn mic_fade(db_per_s: f64) -> String {
    format!("Cichnie o {} dB na sekundę", number(db_per_s, 1))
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
