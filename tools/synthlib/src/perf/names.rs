//! Seeded random names for the perf library, from Italian word lists.

/// `SplitMix64`: small and seeded, so the same seed gives the same library.
pub struct Rng(u64);

impl Rng {
    pub fn new(seed: u64) -> Self {
        Rng(seed)
    }

    pub fn next(&mut self) -> u64 {
        self.0 = self.0.wrapping_add(0x9E37_79B9_7F4A_7C15);
        let mut z = self.0;
        z = (z ^ (z >> 30)).wrapping_mul(0xBF58_476D_1CE4_E5B9);
        z = (z ^ (z >> 27)).wrapping_mul(0x94D0_49BB_1331_11EB);
        z ^ (z >> 31)
    }

    /// A number in `0..n`.
    pub fn below(&mut self, n: usize) -> usize {
        usize::try_from(self.next() % n as u64).expect("a remainder below n fits usize")
    }

    pub fn pick<'a>(&mut self, words: &[&'a str]) -> &'a str {
        words[self.below(words.len())]
    }
}

const NAMES: &[&str] = &[
    "Ada", "Bruno", "Carla", "Dario", "Elena", "Fabio", "Giulia", "Ivo", "Lara", "Marco", "Nina",
    "Oscar", "Paola", "Rocco", "Sara", "Tullio", "Ugo", "Vera", "Zeno", "Bianca", "Cesare",
    "Delia", "Ettore", "Flora", "Guido", "Irene", "Leone", "Marta", "Nico", "Ornella",
];

const SURNAMES: &[&str] = &[
    "Rossi",
    "Bianchi",
    "Neri",
    "Galli",
    "Conti",
    "Marini",
    "Greco",
    "Costa",
    "Fontana",
    "Moretti",
    "Barbieri",
    "Lombardi",
    "Villa",
    "Ferri",
    "Serra",
    "Fabbri",
    "Monti",
    "Riva",
    "Sala",
    "Vitale",
    "Longo",
    "Gentile",
    "Martini",
    "Caruso",
    "Pellegrini",
    "Palumbo",
    "Sanna",
    "Farina",
    "Testa",
    "Valli",
];

const NOUNS: &[&str] = &[
    "Luna", "Mare", "Vento", "Fuoco", "Notte", "Alba", "Stella", "Fiume", "Neve", "Sole", "Terra",
    "Pioggia", "Nebbia", "Onda", "Strada", "Città", "Isola", "Ombra", "Luce", "Tempesta",
    "Giardino", "Specchio", "Treno", "Porto", "Deserto", "Foresta", "Cielo", "Sogno", "Silenzio",
    "Eco", "Ponte", "Lago", "Collina", "Valle", "Faro", "Vetro", "Sabbia", "Rame", "Argento",
    "Velluto",
];

const ADJECTIVES: &[&str] = &[
    "nero",
    "rosso",
    "blu",
    "lontano",
    "antico",
    "nuovo",
    "ultimo",
    "primo",
    "segreto",
    "elettrico",
    "dorato",
    "perduto",
    "infinito",
    "lento",
    "veloce",
    "selvaggio",
    "gentile",
    "profondo",
    "sottile",
    "d'inverno",
];

pub const GENRES: &[&str] = &[
    "Rock",
    "Pop",
    "Jazz",
    "Elettronica",
    "Classica",
    "Folk",
    "Hip hop",
    "Blues",
    "Soul",
    "Metal",
    "Reggae",
    "Ambient",
    "Cantautorato",
    "Punk",
    "Funk",
    "Country",
    "Indie",
    "Dance",
    "Colonna sonora",
    "Latin",
];

/// A person ("Marta Riva") or a band ("Faro elettrico").
pub fn artist(rng: &mut Rng) -> String {
    if rng.below(3) < 2 {
        format!("{} {}", rng.pick(NAMES), rng.pick(SURNAMES))
    } else {
        format!("{} {}", rng.pick(NOUNS), rng.pick(ADJECTIVES))
    }
}

pub fn album(rng: &mut Rng) -> String {
    match rng.below(3) {
        0 => rng.pick(NOUNS).to_owned(),
        1 => format!("{} {}", rng.pick(NOUNS), rng.pick(ADJECTIVES)),
        _ => format!("{} di {}", rng.pick(NOUNS), rng.pick(NOUNS).to_lowercase()),
    }
}

pub fn title(rng: &mut Rng) -> String {
    match rng.below(4) {
        0 => rng.pick(NOUNS).to_owned(),
        1 => format!("{} {}", rng.pick(NOUNS), rng.pick(ADJECTIVES)),
        2 => format!("{} e {}", rng.pick(NOUNS), rng.pick(NOUNS).to_lowercase()),
        _ => format!("Canzone per {}", rng.pick(NAMES)),
    }
}
