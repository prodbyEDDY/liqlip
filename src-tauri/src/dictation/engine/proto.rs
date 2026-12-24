//! The little of protobuf the engine reads itself: the custom metadata and the symbolic input
//! dimensions of an `.onnx` file (onnx.proto3; the weights are seeked past, not loaded) and the
//! pieces of a SentencePiece `bpe.model`.

use std::collections::HashMap;
use std::fs::File;
use std::io::{self, BufReader, Read};
use std::path::Path;

#[derive(Debug, Default, PartialEq)]
pub struct OnnxMeta {
    /// `ModelProto.metadata_props`
    pub props: HashMap<String, String>,
    /// Names of the symbolic dimensions of the graph inputs: `(input, axis, dim_param)`.
    pub dims: Vec<(String, usize, String)>,
}

impl OnnxMeta {
    pub fn read(path: &Path) -> io::Result<OnnxMeta> {
        let file = File::open(path)?;
        let len = file.metadata()?.len();
        let mut r = Reader { inner: BufReader::with_capacity(1 << 16, file), pos: 0 };
        let mut out = OnnxMeta::default();
        while r.pos < len {
            match r.field()? {
                // graph
                (7, Value::Len(n)) => {
                    let end = r.pos + n;
                    while r.pos < end {
                        match r.field()? {
                            // input: ValueInfoProto
                            (11, Value::Len(n)) => out.input(&r.bytes(n)?)?,
                            (_, Value::Len(n)) => r.skip(n)?,
                            _ => {}
                        }
                    }
                }
                // metadata_props: StringStringEntryProto
                (14, Value::Len(n)) => {
                    let body = r.bytes(n)?;
                    let f = fields(&body)?;
                    out.props.insert(text(&f, 1), text(&f, 2));
                }
                (_, Value::Len(n)) => r.skip(n)?,
                _ => {}
            }
        }
        Ok(out)
    }

    fn input(&mut self, body: &[u8]) -> io::Result<()> {
        let info = fields(body)?;
        let name = text(&info, 1);
        // type → tensor_type → shape → dim[] → dim_param
        let Some(ty) = sub(&info, 2) else { return Ok(()) };
        let ty = fields(ty)?;
        let Some(tensor) = sub(&ty, 1) else { return Ok(()) };
        let tensor = fields(tensor)?;
        let Some(shape) = sub(&tensor, 2) else { return Ok(()) };
        for (axis, (_, dim)) in fields(shape)?.iter().filter(|(n, _)| *n == 1).enumerate() {
            let param = text(&fields(dim)?, 2);
            if !param.is_empty() {
                self.dims.push((name.clone(), axis, param));
            }
        }
        Ok(())
    }

    pub fn prop(&self, key: &str) -> &str {
        self.props.get(key).map(String::as_str).unwrap_or("")
    }

    pub fn int(&self, key: &str) -> Option<usize> {
        self.prop(key).trim().parse().ok()
    }
}

enum Value {
    Scalar,
    /// Wire type 5; the only use here is `float`.
    Float(f32),
    Len(u64),
}

struct Reader<R> {
    inner: R,
    pos: u64,
}

impl Reader<BufReader<File>> {
    fn skip(&mut self, n: u64) -> io::Result<()> {
        self.inner.seek_relative(i64::try_from(n).map_err(|_| broken())?)?;
        self.pos += n;
        Ok(())
    }
}

impl<R: Read> Reader<R> {
    fn bytes(&mut self, n: u64) -> io::Result<Vec<u8>> {
        // Names, shapes and metadata only: anything big means a broken file.
        if n > 1 << 24 {
            return Err(broken());
        }
        let mut v = vec![0; n as usize];
        self.inner.read_exact(&mut v)?;
        self.pos += n;
        Ok(v)
    }

    fn varint(&mut self) -> io::Result<u64> {
        let mut out = 0u64;
        for shift in (0..64).step_by(7) {
            let b = self.bytes(1)?[0];
            out |= u64::from(b & 0x7f) << shift;
            if b & 0x80 == 0 {
                return Ok(out);
            }
        }
        Err(broken())
    }

    fn field(&mut self) -> io::Result<(u64, Value)> {
        let tag = self.varint()?;
        let value = match tag & 7 {
            0 => {
                self.varint()?;
                Value::Scalar
            }
            1 => {
                self.bytes(8)?;
                Value::Scalar
            }
            2 => Value::Len(self.varint()?),
            5 => {
                let b = self.bytes(4)?;
                Value::Float(f32::from_le_bytes([b[0], b[1], b[2], b[3]]))
            }
            _ => return Err(broken()),
        };
        Ok((tag >> 3, value))
    }
}

/// The pieces of a SentencePiece model with their scores, by id (`sentencepiece_model.proto`).
pub fn sentence_pieces(model: &Path) -> io::Result<Vec<(String, f32)>> {
    let body = std::fs::read(model)?;
    let mut out = Vec::new();
    for (_, piece) in fields(&body)?.into_iter().filter(|(n, _)| *n == 1) {
        let mut r = Reader { inner: &piece[..], pos: 0 };
        let mut score = 0.0;
        while r.pos < piece.len() as u64 {
            match r.field()? {
                (2, Value::Float(f)) => score = f,
                (_, Value::Len(n)) => drop(r.bytes(n)?),
                _ => {}
            }
        }
        out.push((text(&fields(&piece)?, 1), score));
    }
    Ok(out)
}

fn broken() -> io::Error {
    io::Error::new(io::ErrorKind::InvalidData, "not an ONNX file")
}

/// The length-delimited fields of a message.
fn fields(body: &[u8]) -> io::Result<Vec<(u64, Vec<u8>)>> {
    let mut r = Reader { inner: body, pos: 0 };
    let mut out = Vec::new();
    while r.pos < body.len() as u64 {
        if let (n, Value::Len(len)) = r.field()? {
            out.push((n, r.bytes(len)?));
        }
    }
    Ok(out)
}

fn sub(f: &[(u64, Vec<u8>)], n: u64) -> Option<&[u8]> {
    f.iter().find(|(k, _)| *k == n).map(|(_, v)| v.as_slice())
}

fn text(f: &[(u64, Vec<u8>)], n: u64) -> String {
    String::from_utf8_lossy(sub(f, n).unwrap_or_default()).into_owned()
}

#[cfg(test)]
mod tests {
    use super::*;

    fn msg(n: u8, body: &[u8]) -> Vec<u8> {
        let mut v = vec![n << 3 | 2, body.len() as u8];
        v.extend_from_slice(body);
        v
    }

    #[test]
    fn reads_sentence_pieces() {
        let piece = |t: &[u8], s: f32| msg(1, &[msg(1, t), vec![2 << 3 | 5], s.to_le_bytes().to_vec(), vec![3 << 3, 1]].concat());
        let path = std::env::temp_dir().join(format!("liqlip-bpe-{}.model", std::process::id()));
        std::fs::write(&path, [piece(b"<unk>", 0.0), piece("▁да".as_bytes(), -1.5)].concat()).unwrap();
        let got = sentence_pieces(&path).unwrap();
        let _ = std::fs::remove_file(&path);
        assert_eq!(got, [("<unk>".into(), 0.0), ("▁да".into(), -1.5)]);
    }

    #[test]
    fn reads_metadata_and_input_dims() {
        let dims = [msg(1, &msg(2, b"batch")), msg(1, &[8, 64]), msg(1, &msg(2, b"seq"))].concat();
        let ty = msg(2, &msg(1, &[vec![8, 1], msg(2, &dims)].concat()));
        let input = msg(11, &[msg(1, b"audio"), ty].concat());
        let graph = msg(7, &[msg(1, b"node"), input].concat());
        let meta = msg(14, &[msg(1, b"is_giga_am"), msg(2, b"1")].concat());
        let path = std::env::temp_dir().join(format!("liqlip-onnx-{}.onnx", std::process::id()));
        std::fs::write(&path, [vec![8, 9], graph, meta].concat()).unwrap();
        let m = OnnxMeta::read(&path).unwrap();
        std::fs::write(&path, b"<html>not found</html>").unwrap();
        let broken = OnnxMeta::read(&path);
        let _ = std::fs::remove_file(&path);
        assert_eq!(m.int("is_giga_am"), Some(1));
        assert_eq!(m.dims, [("audio".into(), 0, "batch".into()), ("audio".into(), 2, "seq".into())]);
        assert!(broken.is_err());
    }
}
