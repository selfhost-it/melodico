use super::size;

#[test]
fn a_size_is_the_next_size_of_the_image_service() {
    let cases = [
        (None, 1024),
        (Some(0), 1024),
        (Some(1), 64),
        (Some(64), 64),
        (Some(65), 128),
        (Some(300), 512),
        (Some(1024), 1024),
        (Some(3000), 1024),
    ];
    for (asked, served) in cases {
        assert_eq!(size(asked), served, "{asked:?}");
    }
}
