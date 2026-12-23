//! What the targets share: PDFs made from the fuzzer's bytes, so that it gets
//! past a PDF's structure to what's in it, and the stack that the program has.

use std::io::Write;
use std::sync::mpsc::{channel, Receiver, Sender};
use std::sync::OnceLock;

/// As in `src/main.rs`.
const STACK_BYTES: usize = 256 * 1024 * 1024;

const END_OF_OBJECT: &[u8] = b"\nendobj\n";
const STREAM: &[u8] = b"\nstream\n";

/// Runs `work` with as deep a stack as the program has, which libFuzzer's own
/// thread doesn't. A panic in it ends the fuzzing, as the message of any is a
/// finding: the program would lose a page to it.
pub fn with_stack(input: &[u8], work: fn(&[u8])) {
    type Work = (Vec<u8>, fn(&[u8]));
    static THREAD: OnceLock<(Sender<Work>, std::sync::Mutex<Receiver<()>>)> = OnceLock::new();
    let (inputs, done) = THREAD.get_or_init(|| {
        let (inputs, received) = channel::<Work>();
        let (finish, done) = channel();
        std::thread::Builder::new()
            .stack_size(STACK_BYTES)
            .spawn(move || {
                for (input, work) in received {
                    work(&input);
                    finish.send(()).unwrap();
                }
            })
            .unwrap();
        (inputs, done.into())
    });
    inputs.send((input.to_vec(), work)).unwrap();
    done.lock().unwrap().recv().unwrap();
}

/// The PDF that `input` is or describes. One that starts with `%PDF` is as it
/// is. Any other is a byte that says how the PDF is written, and then its
/// objects, which end with `endobj` in a line of its own: the first is number
/// 1, and the catalog. `stream` in a line of its own starts an object's data,
/// whose length needn't be in its dictionary. The first byte is `0` for a table
/// of the objects, `1` for object streams and `2` for neither, or that and 4 for
/// each 32nd that's cut off the end.
///
/// `fuzz/seeds/pages` has some.
pub fn pdf(input: &[u8]) -> Vec<u8> {
    if input.starts_with(b"%PDF") {
        return input.to_vec();
    }
    let Some((&way, objects)) = input.split_first() else {
        return Vec::new();
    };
    let objects = objects_in(objects);
    let way = way.wrapping_sub(b'0');
    let mut pdf = match way % 4 {
        0 | 3 => with_table(&objects),
        1 => with_object_streams(&objects),
        _ => without_offsets(&objects),
    };
    pdf.truncate(pdf.len() - pdf.len() * (usize::from(way) / 4 % 32) / 32);
    pdf
}

/// The objects in `text`, as in [`pdf`], with the lengths of their streams.
pub fn objects_in(text: &[u8]) -> Vec<Vec<u8>> {
    let mut objects = Vec::new();
    let mut rest = text;
    while !rest.is_empty() {
        let (object, after) = split_at(rest, END_OF_OBJECT).unwrap_or((rest, b""));
        objects.push(match split_at(object, STREAM) {
            Some((dictionary, data)) => stream(dictionary, data),
            None => object.to_vec(),
        });
        rest = after;
    }
    objects
}

/// A stream with `data`, and the entries of `dictionary` before its `>>`.
pub fn stream(dictionary: &[u8], data: &[u8]) -> Vec<u8> {
    let entries = dictionary.trim_ascii_end();
    let entries = entries.strip_suffix(b">>").unwrap_or(entries);
    let mut stream = entries.to_vec();
    write!(stream, " /Length {} >>\nstream\n", data.len()).unwrap();
    stream.extend(data);
    stream.extend(b"\nendstream");
    stream
}

/// `bytes` before and after the first `separator`.
pub fn split_at<'a>(bytes: &'a [u8], separator: &[u8]) -> Option<(&'a [u8], &'a [u8])> {
    let at = bytes
        .windows(separator.len())
        .position(|part| part == separator)?;
    Some((&bytes[..at], &bytes[at + separator.len()..]))
}

/// `data` as Flate compresses it.
pub fn deflated(data: &[u8]) -> Vec<u8> {
    let mut encoder = flate2::write::ZlibEncoder::new(Vec::new(), flate2::Compression::fast());
    encoder.write_all(data).unwrap();
    encoder.finish().unwrap()
}

/// A PDF whose catalog is the first of `objects`, with a table of where each
/// one is.
pub fn with_table(objects: &[Vec<u8>]) -> Vec<u8> {
    let mut pdf = b"%PDF-1.7\n".to_vec();
    let offsets = write_objects(&mut pdf, objects.iter().enumerate());
    let start = pdf.len();
    let size = objects.len() + 1;
    write!(pdf, "xref\n0 {size}\n0000000000 65535 f \n").unwrap();
    for (_, offset) in offsets {
        write!(pdf, "{offset:010} 00000 n \n").unwrap();
    }
    write!(pdf, "trailer\n<< /Root 1 0 R /Size {size} >>\nstartxref\n{start}\n%%EOF\n").unwrap();
    pdf
}

/// One that has the objects that aren't streams inside one, and the table in
/// another.
fn with_object_streams(objects: &[Vec<u8>]) -> Vec<u8> {
    let is_stream = |object: &[u8]| object.ends_with(b"\nendstream");
    let mut pdf = b"%PDF-1.7\n".to_vec();
    let (streams, others): (Vec<_>, Vec<_>) = objects
        .iter()
        .enumerate()
        .partition(|(_, object)| is_stream(object));

    let (mut numbers, mut contents) = (Vec::new(), Vec::new());
    for (i, object) in &others {
        write!(numbers, "{} {} ", i + 1, contents.len()).unwrap();
        contents.extend(object.iter());
        contents.push(b'\n');
    }
    let entries = format!(
        "<< /Type /ObjStm /N {} /First {} /Filter /FlateDecode >>",
        others.len(),
        numbers.len()
    );
    numbers.extend(contents);
    let holder = stream(entries.as_bytes(), &deflated(&numbers));

    let mut offsets = write_objects(&mut pdf, streams.into_iter());
    let holder_number = objects.len() + 1;
    offsets.extend(write_objects(&mut pdf, [(holder_number - 1, &holder)].into_iter()));

    let start = pdf.len();
    let table_number = holder_number + 1;
    let mut rows = vec![[0; 7]; table_number + 1];
    let row = |kind: u8, field: usize, index: usize| {
        let mut row = [kind, 0, 0, 0, 0, 0, 0];
        row[1..5].copy_from_slice(&(field as u32).to_be_bytes());
        row[5..].copy_from_slice(&(index as u16).to_be_bytes());
        row
    };
    for (number, offset) in offsets {
        rows[number] = row(1, offset, 0);
    }
    for (index, (i, _)) in others.iter().enumerate() {
        rows[i + 1] = row(2, holder_number, index);
    }
    rows[table_number] = row(1, start, 0);
    let entries = format!(
        "<< /Type /XRef /Size {} /W [1 4 2] /Root 1 0 R /Filter /FlateDecode >>",
        table_number + 1
    );
    let table = stream(entries.as_bytes(), &deflated(rows.as_flattened()));
    write_objects(&mut pdf, [(table_number - 1, &table)].into_iter());
    write!(pdf, "startxref\n{start}\n%%EOF\n").unwrap();
    pdf
}

/// One that has lost its table, so its objects have to be looked for.
fn without_offsets(objects: &[Vec<u8>]) -> Vec<u8> {
    let mut pdf = b"%PDF-1.7\n".to_vec();
    write_objects(&mut pdf, objects.iter().enumerate());
    pdf.extend(b"trailer\n<< /Root 1 0 R >>\n%%EOF\n");
    pdf
}

/// Writes objects, given with how many come before each, and returns the
/// number of each and where it is.
fn write_objects<'a>(
    pdf: &mut Vec<u8>,
    objects: impl Iterator<Item = (usize, &'a Vec<u8>)>,
) -> Vec<(usize, usize)> {
    let mut offsets = Vec::new();
    for (i, object) in objects {
        offsets.push((i + 1, pdf.len()));
        write!(pdf, "{} 0 obj\n", i + 1).unwrap();
        pdf.extend(object);
        pdf.extend(END_OF_OBJECT);
    }
    offsets
}
