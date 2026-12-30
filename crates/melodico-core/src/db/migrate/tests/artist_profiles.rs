use super::{Db, MIGRATOR, Migrator};

#[tokio::test]
async fn existing_artist_id_keeps_user_references_and_selected_photo_on_upgrade() {
    let dir = tempfile::tempdir().unwrap();
    let before = MIGRATOR
        .iter()
        .filter(|m| m.version < 66)
        .cloned()
        .collect();
    let db = Db::open_with(dir.path(), &Migrator::with_migrations(before))
        .await
        .unwrap();
    sqlx::raw_sql(
        r#"
        INSERT INTO users (username,display_name) VALUES ('anna','Anna');
        INSERT INTO folders(id,path,name,mtime) VALUES(1,'A','A',1),(2,'B','B',1),(3,'C','C',1);
        INSERT INTO artists(id,name,sort_name,name_norm,deezer_artist_id,image_ref)
        VALUES(45,'Solo','solo','solo',900,'900'),(46,'Duo','duo','duo',NULL,NULL);
        INSERT INTO albums(id,folder_id,title,sort_title,album_artist_id,track_count) VALUES
            (1,1,'A','a',45,2),(2,2,'B','b',46,1),(3,3,'C','c',46,1);
        INSERT INTO tracks(id,album_id,folder_id,path,file_size,file_mtime,fingerprint,
            title,sort_title,codec,container,is_lossless,is_hires,file_tags)
        SELECT id,id,id,title||'/song.flac',12,1,title,title,title,'FLAC','FLAC',1,0,
            json_object('musicbrainz',json_object('album_artists',json_array(
                CASE id WHEN 1 THEN '02712537-abce-454a-a0ff-9abcdeffedcb'
                    WHEN 2 THEN '15712537-abce-454a-a0ff-9abcdeffedcb'
                    ELSE '63712537-abce-454a-a0ff-9abcdeffedcb' END)))
        FROM albums;
        INSERT INTO tracks(id,album_id,folder_id,path,file_size,file_mtime,fingerprint,
            title,sort_title,codec,container,is_lossless,is_hires,file_tags)
        VALUES(4,1,1,'A/bonus.flac',12,1,'bonus','Bonus','bonus','FLAC','FLAC',1,0,'{}');
        INSERT INTO track_artists(track_id,artist_id,role,position,name)
            VALUES(1,45,'primary',0,'Solo'),(4,45,'primary',0,'Solo');
        INSERT INTO ratings(user_id,kind,ref_id,rating) VALUES (1,'artist',45,5);
        INSERT INTO favorites(user_id,kind,ref_id) VALUES(1,'artist',45);
        INSERT INTO playlists(owner_id,name,kind,rules)
            VALUES(1,'Solo tracks','smart','{"rules":[{"field":"artist","value":45}]}');
    "#,
    )
    .execute(db.write())
    .await
    .unwrap();
    db.close().await;
    let db = Db::open(dir.path()).await.unwrap();
    let kept=sqlx::query_scalar::<_,i64>(
        "SELECT a.id FROM artists a JOIN albums b ON a.id=b.album_artist_id
         JOIN tracks t ON b.id=t.album_id JOIN track_artists c ON t.id=c.track_id AND c.artist_id=a.id
         JOIN ratings r ON r.kind='artist' AND r.ref_id=a.id AND r.rating=5
         JOIN favorites f ON f.kind='artist' AND f.ref_id=a.id
         JOIN playlists l ON l.kind='smart' AND json_extract(l.rules,'$.rules[0].value')=a.id
         JOIN artist_profiles p ON a.id=p.artist_id
         WHERE a.mbid='02712537-abce-454a-a0ff-9abcdeffedcb' AND a.deezer_artist_id=900 AND a.image_ref='900' GROUP BY a.id HAVING count(DISTINCT t.id)=2")
        .fetch_one(db.read()).await.unwrap();
    assert_eq!(kept, 45);
    let ambiguous = sqlx::query_scalar::<_, bool>("SELECT mbid IS NULL FROM artists WHERE id=46")
        .fetch_one(db.read())
        .await
        .unwrap();
    assert!(ambiguous);
}
