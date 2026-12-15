use std::path::Path;

use super::title_from_name;

#[test]
fn titles_come_from_the_name() {
    for (name, title) in [
        ("01 - Pioggia.flac", "Pioggia"),
        ("02. Vento.mp3", "Vento"),
        ("Lena Varo - Neve.ogg", "Neve"),
        ("7 - Uno - Due.flac", "Uno - Due"),
        ("traccia_03_finale(1).mp3", "traccia_03_finale(1)"),
        ("REC-20190503-WA0007.m4a", "REC-20190503-WA0007"),
        ("grandine live hq.opus", "grandine live hq"),
        ("2019.flac", "2019"),
        ("01 - .flac", "01 - "),
        ("Crème brûlée.flac", "Crème brûlée"),
    ] {
        assert_eq!(title_from_name(Path::new(name)), title, "{name}");
    }
}
