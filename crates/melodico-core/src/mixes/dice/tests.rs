use super::Dice;

fn even(n: i64) -> Vec<(i64, f64)> {
    (1..=n).map(|id| (id, 1.0)).collect()
}

#[test]
fn the_same_day_draws_the_same_and_the_next_day_differs() {
    let items = even(200);
    let today = Dice::new(&[20_000, 1, 0, 0]).draw(&items, 50);
    assert_eq!(today, Dice::new(&[20_000, 1, 0, 0]).draw(&items, 50));
    assert_ne!(today, Dice::new(&[20_001, 1, 0, 0]).draw(&items, 50));
    assert_ne!(
        today,
        Dice::new(&[20_000, 2, 0, 0]).draw(&items, 50),
        "each user has theirs"
    );
}

#[test]
fn a_draw_has_no_repeats_and_at_most_count_items() {
    let drawn = Dice::new(&[1]).draw(&even(30), 50);
    assert_eq!(drawn.len(), 30);
    let mut sorted = drawn.clone();
    sorted.sort_unstable();
    sorted.dedup();
    assert_eq!(sorted.len(), 30);
    assert_eq!(Dice::new(&[1]).draw(&even(30), 5).len(), 5);
    assert!(
        Dice::new(&[1]).draw(&[(1, 0.0)], 5).is_empty(),
        "no weight, no chance"
    );
}

#[test]
fn a_heavier_item_comes_first_more_often() {
    let items = [(1, 1.0), (2, 9.0)];
    let first = (0..1000)
        .filter(|day| Dice::new(&[*day]).draw(&items, 1) == [2])
        .count();
    assert!((850..=950).contains(&first), "about 90%: {first}");
}

#[test]
fn adding_an_item_keeps_the_order_of_the_others() {
    let dice = Dice::new(&[7]);
    let before = dice.draw(&even(20), 20);
    let after: Vec<i64> = dice
        .draw(&even(21), 21)
        .into_iter()
        .filter(|id| *id != 21)
        .collect();
    assert_eq!(before, after);
}
