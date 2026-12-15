use std::time::Duration;

use serde_json::json;

use super::{Code, Error, Format, Payload, Reply, payload, render, respond};

const SERVER: &str = env!("CARGO_PKG_VERSION");

fn wrong() -> Reply {
    Err(Error::new(
        Code::WrongCredentials,
        "Wrong username or password",
    ))
}

#[test]
fn ping_in_xml() {
    assert_eq!(
        render(&Ok(Payload::new()), Format::Xml),
        format!(
            r#"<?xml version="1.0" encoding="UTF-8"?><subsonic-response xmlns="http://subsonic.org/restapi" openSubsonic="true" serverVersion="{SERVER}" status="ok" type="melodico" version="1.16.1"/>"#
        )
    );
}

#[test]
fn ping_in_json() {
    assert_eq!(
        render(&Ok(Payload::new()), Format::Json),
        format!(
            r#"{{"subsonic-response":{{"openSubsonic":true,"serverVersion":"{SERVER}","status":"ok","type":"melodico","version":"1.16.1"}}}}"#
        )
    );
}

#[test]
fn an_error_in_xml() {
    assert_eq!(
        render(&wrong(), Format::Xml),
        format!(
            r#"<?xml version="1.0" encoding="UTF-8"?><subsonic-response xmlns="http://subsonic.org/restapi" openSubsonic="true" serverVersion="{SERVER}" status="failed" type="melodico" version="1.16.1"><error code="40" message="Wrong username or password"/></subsonic-response>"#
        )
    );
}

#[test]
fn an_error_in_json() {
    assert_eq!(
        render(&wrong(), Format::Json),
        format!(
            r#"{{"subsonic-response":{{"error":{{"code":40,"message":"Wrong username or password"}},"openSubsonic":true,"serverVersion":"{SERVER}","status":"failed","type":"melodico","version":"1.16.1"}}}}"#
        )
    );
}

#[test]
fn objects_arrays_and_text_become_elements() {
    let reply = Ok(payload(json!({
        "musicFolders": { "musicFolder": [{ "id": 1, "name": "A & <B>" }, { "id": 2, "name": "\"C\"" }] },
        "user": { "username": "giulia", "email": null, "folder": [1, 3], "adminRole": false },
        "genre": { "songCount": 2, "value": "Rock & Roll" },
    })));
    let xml = render(&reply, Format::Xml);
    let body = xml.split_once("version=\"1.16.1\">").unwrap().1;
    assert_eq!(
        body,
        concat!(
            r#"<genre songCount="2">Rock &amp; Roll</genre>"#,
            r#"<musicFolders><musicFolder id="1" name="A &amp; &lt;B&gt;"/><musicFolder id="2" name="&quot;C&quot;"/></musicFolders>"#,
            r#"<user adminRole="false" username="giulia"><folder>1</folder><folder>3</folder></user>"#,
            "</subsonic-response>"
        )
    );
}

#[test]
fn the_format_is_xml_unless_json_is_asked() {
    assert_eq!(Format::parse(Some("json")), Format::Json);
    for f in [None, Some("xml"), Some("other")] {
        assert_eq!(Format::parse(f), Format::Xml);
    }
}

#[test]
fn too_many_attempts_is_a_429_with_retry_after() {
    let mut error = Error::new(Code::Generic, "too many failed attempts");
    error.retry_after = Some(Duration::from_millis(1500));
    let response = respond(&Err(error), Format::Xml);
    assert_eq!(response.status(), 429);
    assert_eq!(response.headers()["retry-after"], "2");
    assert_eq!(
        respond(&wrong(), Format::Json).status(),
        200,
        "other errors are answers"
    );
}

#[test]
fn the_scalars_of_the_info_of_an_artist_are_elements_in_xml() {
    let info =
        payload(json!({ "artistInfo2": { "biography": "", "similarArtist": [{ "id": "ar-2" }] } }));
    let xml = render(&Ok(info), Format::Xml);
    assert!(
        xml.ends_with(r#"<artistInfo2><biography></biography><similarArtist id="ar-2"/></artistInfo2></subsonic-response>"#),
        "{xml}"
    );
}

#[test]
fn the_children_of_the_info_come_in_the_order_of_the_schema() {
    let info = payload(json!({ "artistInfo2": {
        "biography": "",
        "similarArtist": [{ "id": "ar-2" }, { "id": "ar-3" }],
        "smallImageUrl": "s",
        "mediumImageUrl": "m",
        "largeImageUrl": "l",
    } }));
    let xml = render(&Ok(info), Format::Xml);
    assert!(
        xml.ends_with(concat!(
            "<artistInfo2><biography></biography><smallImageUrl>s</smallImageUrl>",
            "<mediumImageUrl>m</mediumImageUrl><largeImageUrl>l</largeImageUrl>",
            r#"<similarArtist id="ar-2"/><similarArtist id="ar-3"/></artistInfo2></subsonic-response>"#,
        )),
        "{xml}"
    );
    let info = payload(json!({ "albumInfo": {
        "largeImageUrl": "l", "mediumImageUrl": "m", "notes": "", "smallImageUrl": "s",
    } }));
    let xml = render(&Ok(info), Format::Xml);
    assert!(
        xml.ends_with(concat!(
            "<albumInfo><notes></notes><smallImageUrl>s</smallImageUrl>",
            "<mediumImageUrl>m</mediumImageUrl><largeImageUrl>l</largeImageUrl></albumInfo>",
            "</subsonic-response>",
        )),
        "{xml}"
    );
}
