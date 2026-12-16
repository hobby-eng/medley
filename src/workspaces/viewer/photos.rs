//! The public inspector reads JPEG structure without opening a private session.
use stego_core::inspect;

pub fn bytes_text(n: usize) -> String {
    match n {
        n if n >= 1 << 20 => format!("{:.1} MB", n as f64 / 1_048_576.0),
        n if n >= 1 << 10 => format!("{:.1} KB", n as f64 / 1024.0),
        n => format!("{n} B"),
    }
}

pub fn details(bytes: &[u8]) -> Vec<(String, String)> {
    let i = inspect(bytes);
    let mut lines = vec![
        ("File".to_owned(), bytes_text(i.file_bytes)),
        ("Format".to_owned(), i.format.name().to_owned()),
        ("Coding".to_owned(), format!("{:?}", i.coding)),
        (
            "Usable".to_owned(),
            match &i.usable {
                Ok(()) => "yes".to_owned(),
                Err(e) => format!("no: {e:?}"),
            },
        ),
    ];
    if let Some(p) = &i.photo {
        lines.push((
            "Pixels".into(),
            format!(
                "{} × {}, {} components, {}",
                p.width, p.height, p.components, p.subsampling
            ),
        ));
        lines.push((
            "Quality".into(),
            p.quality
                .map_or_else(|| "not known".into(), |q| q.to_string()),
        ));
        lines.push((
            "Scans · restart".into(),
            format!("{} · {}", p.scans, p.restart_interval),
        ));
        lines.push((
            "After the image".into(),
            format!("{:?}, {} extra images", p.after_image, p.extra_images),
        ));
    }
    lines.extend(i.segments.iter().map(|s| {
        (
            format!("{:>9}  {}", s.offset, s.name),
            format!("{} · {}", bytes_text(s.bytes), s.label),
        )
    }));
    if i.trailing_bytes > 0 {
        lines.push(("After the end".into(), bytes_text(i.trailing_bytes)));
    }
    if i.truncated {
        lines.push(("Cut short".into(), "the file ends inside the image".into()));
    }
    lines
}
