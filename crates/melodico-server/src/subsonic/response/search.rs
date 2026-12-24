//! Encode the arrays of a music search as the items arrive. Keep the bytes
//! private until all reads succeed, so even the last read can return an error.

use super::{
    BytesEnd, BytesStart, Event, Format, NAMESPACE, Payload, Response, Value, Writer, element,
    encoded, envelope, put, scalar_text, xml_writer,
};

pub(in crate::subsonic) enum Search {
    Json {
        body: Vec<u8>,
        suffix: Vec<u8>,
        previous: Option<&'static str>,
    },
    Xml {
        writer: Writer<Vec<u8>>,
        name: &'static str,
        empty: bool,
    },
}

impl Search {
    pub(in crate::subsonic) fn new(format: Format, id3: bool) -> Self {
        let name = if id3 {
            "searchResult3"
        } else {
            "searchResult2"
        };
        let root = envelope(Ok(Payload::new()));
        match format {
            Format::Json => {
                // Keep the same sorted envelope as the general renderer.
                let mut body = br#"{"subsonic-response":{"#.to_vec();
                let mut suffix = Vec::new();
                for (key, value) in root {
                    if key.as_str() < name {
                        field(&mut body, &key, &value);
                        body.push(b',');
                    } else {
                        suffix.push(b',');
                        field(&mut suffix, &key, &value);
                    }
                }
                json(&mut body, name);
                body.extend_from_slice(b":{");
                suffix.extend_from_slice(b"}}");
                Self::Json {
                    body,
                    suffix,
                    previous: None,
                }
            }
            Format::Xml => {
                let mut writer = xml_writer();
                let mut start = BytesStart::new("subsonic-response");
                start.push_attribute(("xmlns", NAMESPACE));
                for (key, value) in root {
                    start.push_attribute((key.as_str(), scalar_text(&value).as_str()));
                }
                put(&mut writer, Event::Start(start));
                Self::Xml {
                    writer,
                    name,
                    empty: true,
                }
            }
        }
    }

    /// Consecutive batches of one kind form a single array. An empty
    /// batch still declares the key in JSON, and contributes no XML.
    pub(in crate::subsonic) fn list(
        &mut self,
        key: &'static str,
        values: impl Iterator<Item = Value>,
    ) {
        match self {
            Self::Json { body, previous, .. } => {
                if *previous != Some(key) {
                    if previous.is_some() {
                        body.extend_from_slice(b"],");
                    }
                    json(body, key);
                    body.extend_from_slice(b":[");
                    *previous = Some(key);
                }
                for value in values {
                    if body.last() != Some(&b'[') {
                        body.push(b',');
                    }
                    json(body, &value);
                }
            }
            Self::Xml {
                writer,
                name,
                empty,
            } => {
                for value in values {
                    if *empty {
                        put(writer, Event::Start(BytesStart::new(*name)));
                        *empty = false;
                    }
                    element(writer, key, value.as_object().expect("search item"), None);
                }
            }
        }
    }

    pub(in crate::subsonic) fn finish(self) -> Response {
        let (bytes, format) = match self {
            Self::Json {
                mut body,
                suffix,
                previous,
            } => {
                if previous.is_some() {
                    body.push(b']');
                }
                body.push(b'}');
                body.extend(suffix);
                (body, Format::Json)
            }
            Self::Xml {
                mut writer,
                name,
                empty,
            } => {
                if empty {
                    put(&mut writer, Event::Empty(BytesStart::new(name)));
                } else {
                    put(&mut writer, Event::End(BytesEnd::new(name)));
                }
                put(&mut writer, Event::End(BytesEnd::new("subsonic-response")));
                (writer.into_inner(), Format::Xml)
            }
        };
        encoded(String::from_utf8(bytes).expect("UTF-8 response"), format)
    }
}

fn field(body: &mut Vec<u8>, key: &str, value: &Value) {
    json(body, key);
    body.push(b':');
    json(body, value);
}

fn json(body: &mut Vec<u8>, value: &(impl serde::Serialize + ?Sized)) {
    serde_json::to_writer(body, value).expect("writing JSON to memory");
}
