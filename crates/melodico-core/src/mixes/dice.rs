//! The chance of the mixes: numbers that look random but are the same for the same day, user, mix
//! and seed, so a mix stays the same all day and changes the next.

/// The finalizer of `SplitMix64`: mixes the bits of `x`.
fn mix(x: u64) -> u64 {
    let x = x.wrapping_add(0x9e37_79b9_7f4a_7c15);
    let x = (x ^ (x >> 30)).wrapping_mul(0xbf58_476d_1ce4_e5b9);
    let x = (x ^ (x >> 27)).wrapping_mul(0x94d0_49bb_1331_11eb);
    x ^ (x >> 31)
}

/// The dice of one mix on one day.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) struct Dice(u64);

impl Dice {
    /// The dice of `parts`: the day, the user, the mix and its seed.
    pub(crate) fn new(parts: &[i64]) -> Dice {
        Dice(parts.iter().fold(0, |acc, &p| mix(acc ^ p.cast_unsigned())))
    }

    /// A number between 0 and 1, both left out, for `item`.
    fn roll(self, item: i64) -> f64 {
        let bits = mix(self.0 ^ mix(item.cast_unsigned())) >> 11;
        #[allow(clippy::cast_precision_loss, reason = "53 bits fit an f64 exactly")]
        let (bits, scale) = (bits as f64, (1u64 << 53) as f64);
        (bits + 0.5) / scale
    }

    /// `count` of `items`, distinct ids with their weights, drawn without putting back, each with a
    /// chance by its weight: the highest keys ln(u) / weight (Efraimidis and Spirakis). An item
    /// without weight is never drawn.
    pub(crate) fn draw(self, items: &[(i64, f64)], count: usize) -> Vec<i64> {
        let mut keyed: Vec<(f64, i64)> = items
            .iter()
            .filter(|(_, weight)| *weight > 0.0)
            .map(|&(id, weight)| (self.roll(id).ln() / weight, id))
            .collect();
        keyed.sort_by(|a, b| b.0.total_cmp(&a.0).then(a.1.cmp(&b.1)));
        keyed.into_iter().take(count).map(|(_, id)| id).collect()
    }
}

#[cfg(test)]
mod tests;
