use super::*;

fn cd(d: u32, n: u32, total: u32) -> Numbers {
    [Some(n), Some(total), Some(d), Some(2)]
}

fn gap(disc: Option<u32>, first: u32, last: u32) -> AlbumGap {
    AlbumGap { disc, first, last }
}

#[test]
fn track_numbers_restart_per_disc_and_the_order_of_files_does_not_matter() {
    assert_eq!(
        gaps(&[cd(2, 1, 1), cd(1, 3, 3), cd(1, 1, 3)]),
        Some(vec![gap(Some(1), 2, 2)])
    );
    assert_eq!(gaps(&[cd(1, 1, 1), cd(2, 1, 1)]), Some(vec![]));
    assert_eq!(gaps(&[cd(1, 1, 1)]), Some(vec![gap(None, 2, 2)]));
    assert_eq!(
        gaps(&[3, 4, 5].map(|n| [Some(n), Some(6), None, None])),
        Some(vec![gap(Some(1), 1, 2), gap(Some(1), 6, 6)])
    );
}

#[test]
fn continuous_track_numbers_do_not_identify_a_disc_with_missing_tracks() {
    assert_eq!(gaps(&[cd(1, 1, 3), cd(1, 2, 3), cd(2, 3, 3)]), Some(vec![]));
    assert_eq!(gaps(&[cd(1, 1, 3), cd(2, 3, 3)]), None);
}

#[test]
fn singles_bonus_tracks_and_uncertain_totals_give_no_warning() {
    for tags in [
        vec![cd(1, 1, 2), cd(1, 1, 2)],
        vec![cd(1, 1, 1), cd(1, 2, 1)],
        vec![cd(1, 1, 3), cd(1, 3, 4)],
        vec![cd(1, 0, 3)],
        vec![cd(1, 1, 10)],
        vec![cd(1, 1, u32::MAX)],
        vec![[Some(1), Some(1), Some(1), Some(u32::MAX)]],
        vec![[Some(1), Some(1), None, Some(2)]],
        vec![[Some(1), Some(1), None, None]; 3],
        vec![[Some(1), None, None, None], [Some(3), None, None, None]],
        vec![cd(1, 1, 1), [Some(1), Some(1), Some(2), Some(3)]],
        vec![[None; 4]],
    ] {
        assert!(gaps(&tags).is_none_or(|v| v.is_empty()), "{tags:?}");
    }
}

#[test]
fn an_album_wide_total_can_accompany_numbers_that_restart_on_each_disc() {
    let tracks = [cd(1, 1, 4), cd(1, 2, 4), cd(2, 1, 4), cd(2, 2, 4)];
    assert_eq!(gaps(&tracks), Some(vec![]));
}

#[test]
fn different_totals_do_not_prove_a_restart_on_the_next_disc() {
    let tracks = [cd(1, 1, 2), cd(1, 2, 2), cd(2, 3, 4), cd(2, 4, 4)];
    assert_eq!(gaps(&tracks), None);
}
