//! Cuts from the command line: `cut out.mp4 in.mp4 1.5-4 in.mp4 10-12`. With only a file it says what is in it.
use skew_cut::{export, Piece, Source};
use std::path::Path;

fn main() -> Result<(), Box<dyn std::error::Error>> {
    let args: Vec<String> = std::env::args().skip(1).collect();
    if let [file] = &args[..] {
        let t = std::time::Instant::now();
        let s = Source::open(Path::new(file))?;
        let t = t.elapsed();
        println!("{:.3} s, {} bytes, {:.2} pictures a second, {} tracks left out", s.length, s.bytes, s.pace(), s.left_out);
        for t in s.video().into_iter().chain(s.sounds()) {
            println!("{:?} {} {:?}", t.kind, t.codec, t.size);
        }
        println!("{} places to cut, {:.1} ms to open", s.keys().len(), t.as_secs_f64() * 1000.0);
        return Ok(());
    }
    let (mut sources, mut pieces) = (vec![], vec![]);
    for p in args.get(1..).unwrap_or_default().as_chunks::<2>().0 {
        let s = Source::open(Path::new(&p[0]))?;
        let (from, to) = p[1].split_once('-').ok_or("from-to")?;
        let piece = Piece { from: from.parse()?, to: if to.is_empty() { s.length } else { to.parse()? } };
        if let Some(real) = s.snap(piece, pieces.is_empty()) {
            println!("{:.4} {:.4}", real.from, real.to);
        }
        pieces.push((sources.len(), piece).into());
        sources.push(s);
    }
    let r = export(&sources.iter().collect::<Vec<_>>(), &pieces, Path::new(args.first().ok_or("out")?), &mut |_| true)?;
    println!("{:.4} s, {} bytes", r.length, r.bytes);
    r.rest.wait()?;
    Ok(())
}
