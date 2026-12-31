//! Minimal OTLP/HTTP **protobuf** logs decoder (`ExportLogsServiceRequest`), for tools that cannot
//! send OTLP/JSON (Grok Build offers only `http/protobuf` and `grpc`). The output has the same
//! shape as OTLP/JSON, so the mappers in `otlp.rs` work on both. Only what those mappers read is
//! decoded (resource attributes, record time, body, attributes, event name); unknown fields are
//! skipped. Field numbers: opentelemetry-proto `logs/v1/logs.proto`, `common/v1/common.proto`,
//! `resource/v1/resource.proto` (v1.x, stable).

use serde_json::{json, Map, Value};

/// Nesting limit for AnyValue arrays / key-value lists (a hostile body must not recurse deeply).
const MAX_DEPTH: u8 = 8;

struct Reader<'a> {
    b: &'a [u8],
    i: usize,
}

enum Field<'a> {
    Varint(u64),
    Fixed64(u64),
    Bytes(&'a [u8]),
    Fixed32,
}

impl<'a> Reader<'a> {
    fn new(b: &'a [u8]) -> Self {
        Reader { b, i: 0 }
    }

    fn varint(&mut self) -> Option<u64> {
        let mut v = 0u64;
        for shift in (0..70).step_by(7) {
            let byte = *self.b.get(self.i)?;
            self.i += 1;
            if shift < 64 {
                v |= u64::from(byte & 0x7f) << shift;
            }
            if byte & 0x80 == 0 {
                return Some(v);
            }
        }
        None
    }

    fn take(&mut self, n: usize) -> Option<&'a [u8]> {
        let end = self.i.checked_add(n)?;
        let s = self.b.get(self.i..end)?;
        self.i = end;
        Some(s)
    }

    /// Next `(field number, value)`; `None` at the end. A malformed field is `Some(Err(()))`.
    fn next(&mut self) -> Option<Result<(u64, Field<'a>), ()>> {
        if self.i >= self.b.len() {
            return None;
        }
        Some((|| {
            let key = self.varint().ok_or(())?;
            let f = match key & 7 {
                0 => Field::Varint(self.varint().ok_or(())?),
                1 => Field::Fixed64(u64::from_le_bytes(self.take(8).ok_or(())?.try_into().map_err(|_| ())?)),
                2 => {
                    let n = usize::try_from(self.varint().ok_or(())?).map_err(|_| ())?;
                    Field::Bytes(self.take(n).ok_or(())?)
                }
                5 => {
                    self.take(4).ok_or(())?;
                    Field::Fixed32
                }
                _ => return Err(()),
            };
            Ok((key >> 3, f))
        })())
    }
}

fn text(b: &[u8]) -> Result<String, ()> {
    std::str::from_utf8(b).map(str::to_string).map_err(|_| ())
}

fn any_value(b: &[u8], depth: u8) -> Result<Value, ()> {
    let mut out = Value::Object(Map::new());
    let mut r = Reader::new(b);
    while let Some(f) = r.next() {
        out = match f? {
            (1, Field::Bytes(s)) => json!({ "stringValue": text(s)? }),
            (2, Field::Varint(v)) => json!({ "boolValue": v != 0 }),
            // OTLP/JSON writes int64 as a string
            (3, Field::Varint(v)) => json!({ "intValue": (v as i64).to_string() }),
            (4, Field::Fixed64(v)) => json!({ "doubleValue": f64::from_bits(v) }),
            (5, Field::Bytes(s)) if depth < MAX_DEPTH => {
                let mut vals = vec![];
                let mut a = Reader::new(s);
                while let Some(f) = a.next() {
                    if let (1, Field::Bytes(v)) = f? {
                        vals.push(any_value(v, depth + 1)?);
                    }
                }
                json!({ "arrayValue": { "values": vals } })
            }
            (6, Field::Bytes(s)) if depth < MAX_DEPTH => {
                let mut vals = vec![];
                let mut a = Reader::new(s);
                while let Some(f) = a.next() {
                    if let (1, Field::Bytes(v)) = f? {
                        vals.push(key_value(v, depth + 1)?);
                    }
                }
                json!({ "kvlistValue": { "values": vals } })
            }
            _ => continue,
        };
    }
    Ok(out)
}

fn key_value(b: &[u8], depth: u8) -> Result<Value, ()> {
    let mut key = String::new();
    let mut value = Value::Object(Map::new());
    let mut r = Reader::new(b);
    while let Some(f) = r.next() {
        match f? {
            (1, Field::Bytes(s)) => key = text(s)?,
            (2, Field::Bytes(s)) => value = any_value(s, depth)?,
            _ => {}
        }
    }
    Ok(json!({ "key": key, "value": value }))
}

fn attributes(b: &[u8], field: u64) -> Result<Vec<Value>, ()> {
    let mut out = vec![];
    let mut r = Reader::new(b);
    while let Some(f) = r.next() {
        match f? {
            (n, Field::Bytes(s)) if n == field => out.push(key_value(s, 0)?),
            _ => {}
        }
    }
    Ok(out)
}

fn log_record(b: &[u8]) -> Result<Value, ()> {
    let mut m = Map::new();
    let mut attrs = vec![];
    let mut r = Reader::new(b);
    while let Some(f) = r.next() {
        match f? {
            (1, Field::Fixed64(v)) => drop(m.insert("timeUnixNano".into(), v.to_string().into())),
            (11, Field::Fixed64(v)) => drop(m.insert("observedTimeUnixNano".into(), v.to_string().into())),
            (5, Field::Bytes(s)) => drop(m.insert("body".into(), any_value(s, 0)?)),
            (6, Field::Bytes(s)) => attrs.push(key_value(s, 0)?),
            (12, Field::Bytes(s)) => drop(m.insert("eventName".into(), text(s)?.into())),
            _ => {}
        }
    }
    m.insert("attributes".into(), attrs.into());
    Ok(Value::Object(m))
}

/// Decode an `ExportLogsServiceRequest` into the OTLP/JSON shape. `None` = not valid protobuf.
pub fn logs_request_to_json(body: &[u8]) -> Option<Value> {
    decode(body).ok()
}

fn decode(body: &[u8]) -> Result<Value, ()> {
    let mut resource_logs = vec![];
    let mut r = Reader::new(body);
    while let Some(f) = r.next() {
        let (1, Field::Bytes(rl)) = f? else { continue };
        let mut resource_attrs = vec![];
        let mut scope_logs = vec![];
        let mut r2 = Reader::new(rl);
        while let Some(f) = r2.next() {
            match f? {
                (1, Field::Bytes(res)) => resource_attrs = attributes(res, 1)?,
                (2, Field::Bytes(sl)) => {
                    let mut records = vec![];
                    let mut r3 = Reader::new(sl);
                    while let Some(f) = r3.next() {
                        if let (2, Field::Bytes(rec)) = f? {
                            records.push(log_record(rec)?);
                        }
                    }
                    scope_logs.push(json!({ "logRecords": records }));
                }
                _ => {}
            }
        }
        resource_logs.push(json!({ "resource": { "attributes": resource_attrs }, "scopeLogs": scope_logs }));
    }
    Ok(json!({ "resourceLogs": resource_logs }))
}

/// Test-only protobuf writer (also used by the integration tests).
#[doc(hidden)]
pub mod tests {
    #[cfg(test)]
    use super::*;

    // A tiny protobuf writer, used only to build test bodies.
    fn varint(mut v: u64, out: &mut Vec<u8>) {
        loop {
            let b = (v & 0x7f) as u8;
            v >>= 7;
            if v == 0 {
                out.push(b);
                return;
            }
            out.push(b | 0x80);
        }
    }
    fn bytes(field: u64, data: &[u8]) -> Vec<u8> {
        let mut o = vec![];
        varint(field << 3 | 2, &mut o);
        varint(data.len() as u64, &mut o);
        o.extend_from_slice(data);
        o
    }
    fn fixed64(field: u64, v: u64) -> Vec<u8> {
        let mut o = vec![];
        varint(field << 3 | 1, &mut o);
        o.extend_from_slice(&v.to_le_bytes());
        o
    }
    fn var(field: u64, v: u64) -> Vec<u8> {
        let mut o = vec![];
        varint(field << 3, &mut o);
        varint(v, &mut o);
        o
    }
    pub fn kv_str(k: &str, v: &str) -> Vec<u8> {
        [bytes(1, k.as_bytes()), bytes(2, &bytes(1, v.as_bytes()))].concat()
    }
    pub fn kv_int(k: &str, v: i64) -> Vec<u8> {
        [bytes(1, k.as_bytes()), bytes(2, &var(3, v as u64))].concat()
    }

    /// One resource, one scope, one record with the given attributes.
    pub fn request(resource: &[Vec<u8>], time_nanos: u64, record_attrs: &[Vec<u8>], event_name: Option<&str>) -> Vec<u8> {
        let mut rec = fixed64(1, time_nanos);
        rec.extend(var(2, 9)); // severity_number: skipped
        for a in record_attrs {
            rec.extend(bytes(6, a));
        }
        rec.extend([0x45, 1, 0, 0, 0]); // flags (field 8, fixed32): skipped
        if let Some(n) = event_name {
            rec.extend(bytes(12, n.as_bytes()));
        }
        let scope_logs = [bytes(1, &bytes(1, b"ai.xai.grok_code")), bytes(2, &rec)].concat();
        let res: Vec<u8> = resource.iter().flat_map(|a| bytes(1, a)).collect();
        let rl = [bytes(1, &res), bytes(2, &scope_logs)].concat();
        bytes(1, &rl)
    }

    #[cfg(test)]
    #[test]
    fn decodes_to_the_json_shape() {
        let body = request(
            &[kv_str("service.name", "grok-cli")],
            1_797_000_000_000_000_000,
            &[kv_str("event.name", "grok_code.api_request"), kv_int("input_tokens", 1200), kv_int("neg", -1), [bytes(1, b"ok"), bytes(2, &var(2, 1))].concat(), [bytes(1, b"d"), bytes(2, &fixed64(4, 1.5f64.to_bits()))].concat()],
            Some("grok_code.api_request"),
        );
        let v = logs_request_to_json(&body).unwrap();
        let rl = &v["resourceLogs"][0];
        assert_eq!(rl["resource"]["attributes"][0], json!({"key": "service.name", "value": {"stringValue": "grok-cli"}}));
        let rec = &rl["scopeLogs"][0]["logRecords"][0];
        assert_eq!(rec["timeUnixNano"], "1797000000000000000");
        assert_eq!(rec["eventName"], "grok_code.api_request");
        let attrs = crate::otlp::flatten_attrs(rec.get("attributes"));
        assert_eq!(attrs["input_tokens"], 1200);
        assert_eq!(attrs["neg"], -1);
        assert_eq!(attrs["ok"], true);
        assert_eq!(attrs["d"], 1.5);
    }

    #[cfg(test)]
    #[test]
    fn garbage_and_truncated_bodies_are_errors_not_panics() {
        let good = request(&[], 1, &[kv_int("a", 1)], None);
        assert!(logs_request_to_json(&good[..good.len() - 3]).is_none());
        assert!(logs_request_to_json(&[0xff; 40]).is_none());
        assert!(logs_request_to_json(b"{\"resourceLogs\":[]}").is_none());
        assert_eq!(logs_request_to_json(&[]).unwrap(), json!({"resourceLogs": []}));
        // deeply nested arrays stop at the depth limit instead of recursing
        let mut v = bytes(1, b"x");
        for _ in 0..40 {
            v = bytes(5, &bytes(1, &v));
        }
        let rec = bytes(6, &[bytes(1, b"k"), bytes(2, &v)].concat());
        let body = bytes(1, &bytes(2, &bytes(2, &rec)));
        assert!(logs_request_to_json(&body).is_some());
    }
}
