use super::{State, document, load};
use serde_json::{Value, json};
use sqlx::{SqliteConnection, types::Json};

pub(crate) fn field(fields: &mut Value, name: &str, value: Value, source: &str) {
    if !value.is_null() && !value.as_array().is_some_and(Vec::is_empty) && value != "" {
        fields[name] = json!({"source":source});
        fields[name]["value"] = value;
    }
}

// Limit provider data to explicitly supported bibliographic fields.
pub(crate) async fn imported(conn: &mut SqliteConnection, id: i64) -> sqlx::Result<Value> {
    let (Json(values),Json(edition))=sqlx::query_as::<_,(Json<Value>,Json<Value>)>(
        "SELECT b.override_values,json_object('openLibraryWork',w.provider_id,
        'openLibraryEdition',e.provider_id,'languages',json(e.languages),'publishers',json(e.publishers),
        'isbn',json((SELECT json_group_array(value) FROM (SELECT value FROM json_each(e.isbn_13)
         UNION ALL SELECT value FROM json_each(e.isbn_10)))))
        FROM audiobooks b LEFT JOIN audiobook_imports i ON b.id=i.book_id
        LEFT JOIN book_works w ON w.id=i.work_id LEFT JOIN book_editions e ON e.id=i.edition_id
        WHERE b.id=?")
        .bind(id).fetch_one(conn).await?;
    let mut fields = json!({});
    for key in ["authors", "description", "year"] {
        field(&mut fields, key, values[key].clone(), "openlibrary");
    }
    for key in [
        "openLibraryWork",
        "openLibraryEdition",
        "isbn",
        "languages",
        "publishers",
    ] {
        field(&mut fields, key, edition[key].clone(), "openlibrary");
    }
    Ok(fields)
}

// Bootstrap installations that have never scanned a portable document.
pub(crate) async fn snapshot(conn: &mut SqliteConnection, id: i64) -> sqlx::Result<State> {
    if let Some(state) = load(conn, id).await? {
        return Ok(state);
    }
    let (Json(values),date,cover,archived)=sqlx::query_as::<_,(Json<Value>,String,Option<String>,bool)>(
        "SELECT json_object('title',title,'authors',json(json_extract(file_values,'$.authors')),
         'narrators',json(narrators),'series',series,'seriesIndex',series_index,
         'year',json_extract(file_values,'$.year'),'description',json_extract(file_values,'$.description'),
         'genres',CASE WHEN genre IS NOT NULL THEN json_array(genre) END),
         strftime('%Y-%m-%dT%H:%M:%SZ',coalesce(i.imported_at,added_at),'unixepoch'),
         CASE WHEN cover_source='folder' THEN cover_ref END,
         json_extract(override_values,'$.cover_hash') IS NOT NULL
         FROM audiobooks b LEFT JOIN audiobook_imports i ON b.id=i.book_id WHERE b.id=?")
         .bind(id).fetch_one(&mut *conn).await?;
    let mut book = json!({"updatedAt":date});
    for (name, value) in values.as_object().into_iter().flatten() {
        field(&mut book, name, value.clone(), "tags");
    }
    let rows = sqlx::query_as::<_, (String, String, i64, Json<Value>)>(
        "SELECT f.path,f.fingerprint,f.duration_ms,
          (SELECT json_group_array(json_object('title',json_object('source','tags','value',c.title),
          'startMs',c.start_ms,'endMs',c.end_ms,'fileOffsetMs',c.file_offset_ms) ORDER BY idx)
          FROM audiobook_chapters c WHERE c.file_id=f.id)
        FROM audiobook_files f WHERE f.book_id=? ORDER BY ord",
    )
    .bind(id)
    .fetch_all(&mut *conn)
    .await?;
    let files:Vec<_>=rows.into_iter().map(|(path,fingerprint,duration,Json(chapters))|{
        let mut file=json!({"path":path.rsplit('/').next(),"durationMs":duration,"fingerprint":fingerprint});
        if chapters.as_array().is_some_and(|v|!v.is_empty()){file["chapters"]=chapters;}
        file
    }).collect();
    let tags = document(book, json!(files));
    let fallback = imported(conn, id).await?;
    let mut visible = tags.clone();
    for (key, value) in fallback.as_object().into_iter().flatten() {
        visible["audiobook"][key] = value.clone();
    }
    let mut state = State {
        tags,
        visible,
        fallback,
        ..State::default()
    };
    if archived {
        state.cover.updated_at = Some(date.clone());
    }
    if let Some(path) = cover {
        state.visible["cover"] =
            json!({"path":path.rsplit('/').next(),"updatedAt":date,"source":"manual"});
    }
    Ok(state)
}
