//! joy-shape: make 3D objects from Joy Shape text without Joy Create.
//!
//! Built from the joy-shape crate alone (no A.T.O.M, no app), so Joy OS or
//! a script can run it. Exit codes:
//!   0  made (and every part is a closed solid)
//!   1  the shape has problems (each printed as LINE:COL [code] message, then a hint)
//!   2  the command line is wrong
//!   3  a file could not be read or written

use joy_shape::{export, preview, Detail, View, GUIDE};
use std::io::Read;
use std::path::PathBuf;
use std::process::ExitCode;

const HELP: &str = "joy-shape: make 3D objects from Joy Shape text.

USAGE
  joy-shape [FILE | -] [OPTIONS]        (- or no FILE reads the text from stdin)

OPTIONS
  --check               only check; write no files
  --glb OUT.glb         binary glTF in metres, y up (Joy Space, the web, Joy 3D)
  --stl OUT.stl         binary STL in millimetres, z up (slicers, 3D printing)
  --joy3d OUT.glb       a Joy 3D world object: .glb standing on its base at 0,0,0,
                        plus OUT.json with the add command for a Joy 3D world
  --png OUT.png         a preview picture
  --render OUT.png      a lit picture: sun, sky, soft shadows, a floor (slower;
                        --size up to 1600, --angle for the camera)
  --angle A             for --render: corner, front, right, back, left, top, low,
                        or TURN,TILT in degrees (default corner)
  --view all|front|right|top|corner   which preview (default all: four views)
  --size N              preview size in pixels (default 512, 64 to 2048)
  --detail light|normal|heavy         how many sides round things get
                        (overrides the file's detail line; light for big worlds)
  --part NAME           only this part in the files (repeat for more)
  --lenient             write files even when a part is not a closed solid
  --split-for WxDxH     cut parts too big for a printer's bed (mm, e.g. 220x220x250)
                        into pieces that fit, with pegs to line them up; the files
                        then hold the pieces, spread apart
  --no-pegs             with --split-for: plain cuts, no pegs
  --json                print the report as JSON (problems too)
  --language            print the Joy Shape language guide and stop
  --help                print this help and stop

EXIT CODES
  0 made   1 problems in the shape   2 bad command line   3 file error
";

struct Args {
    input: Option<String>,
    check: bool,
    glb: Option<PathBuf>,
    stl: Option<PathBuf>,
    joy3d: Option<PathBuf>,
    png: Option<PathBuf>,
    render: Option<PathBuf>,
    angle: (f64, f64),
    view: Option<View>,
    size: u32,
    detail: Option<Detail>,
    parts: Vec<String>,
    lenient: bool,
    json: bool,
    split: Option<[f64; 3]>,
    pegs: bool,
}

enum Ask {
    Run(Args),
    Print(&'static str),
}

fn parse(argv: &[String]) -> Result<Ask, String> {
    let mut a = Args { input: None, check: false, glb: None, stl: None, joy3d: None, png: None, render: None, angle: (30.0, 22.0), view: None, size: 512, detail: None, parts: vec![], lenient: false, json: false, split: None, pegs: true };
    let mut it = argv.iter();
    while let Some(arg) = it.next() {
        let mut value = |what: &str| it.next().cloned().ok_or_else(|| format!("{arg} needs {what} after it"));
        match arg.as_str() {
            "--help" | "-h" => return Ok(Ask::Print(HELP)),
            "--language" => return Ok(Ask::Print(GUIDE)),
            "--check" => a.check = true,
            "--lenient" => a.lenient = true,
            "--no-pegs" => a.pegs = false,
            "--split-for" => {
                let v = value("a bed size like 220x220x250")?;
                let n: Vec<f64> = v.split(['x', 'X', ',']).filter_map(|s| s.trim().parse().ok()).collect();
                if n.len() != 3 || n.iter().any(|x| !(*x >= 10.0)) {
                    return Err(format!("--split-for takes the bed's width x depth x height in mm, like 220x220x250, not '{v}'"));
                }
                a.split = Some([n[0], n[1], n[2]]);
            }
            "--json" => a.json = true,
            "--glb" => a.glb = Some(value("a file name")?.into()),
            "--stl" => a.stl = Some(value("a file name")?.into()),
            "--joy3d" => a.joy3d = Some(value("a file name")?.into()),
            "--png" => a.png = Some(value("a file name")?.into()),
            "--render" => a.render = Some(value("a file name")?.into()),
            "--angle" => {
                let v = value("an angle")?;
                a.angle = joy_shape::render::Shot::angle(&v).ok_or_else(|| format!("--angle takes corner, front, right, back, left, top, low or TURN,TILT, not '{v}'"))?;
            }
            "--part" => a.parts.push(value("a part name")?),
            "--view" => {
                let v = value("all, front, right, top or corner")?;
                a.view = match v.as_str() {
                    "all" => None,
                    other => Some(View::parse(other).ok_or_else(|| format!("--view takes all, front, right, top or corner, not '{other}'"))?),
                };
            }
            "--size" => {
                let v = value("a number")?;
                a.size = v.parse().ok().filter(|n| (64..=2048).contains(n)).ok_or_else(|| format!("--size takes a number from 64 to 2048, not '{v}'"))?;
            }
            "--detail" => {
                let v = value("light, normal or heavy")?;
                a.detail = Some(Detail::parse(&v).ok_or_else(|| format!("--detail takes light, normal or heavy, not '{v}'"))?);
            }
            s if s.starts_with("--") => return Err(format!("unknown option {s} (see joy-shape --help)")),
            s => {
                if a.input.is_some() {
                    return Err(format!("only one shape file at a time; '{s}' is a second one"));
                }
                a.input = Some(s.to_string());
            }
        }
    }
    Ok(Ask::Run(a))
}

fn run(a: Args) -> Result<ExitCode, (u8, String)> {
    let io = |e: std::io::Error, what: &str| (3u8, format!("{what}: {e}"));
    let src = match a.input.as_deref() {
        None | Some("-") => {
            let mut s = String::new();
            std::io::stdin().read_to_string(&mut s).map_err(|e| io(e, "stdin"))?;
            s
        }
        Some(f) => std::fs::read_to_string(f).map_err(|e| io(e, f))?,
    };
    // Files the shape names (models and pictures) are read from next to the
    // shape file (or the working folder for stdin); a missing picture is
    // said, not fatal; a missing model is a problem from make.
    let mut pictures = joy_shape::Files::new();
    let mut missing = vec![];
    let dir = a.input.as_deref().filter(|f| *f != "-").and_then(|f| std::path::Path::new(f).parent().map(|d| d.to_path_buf())).unwrap_or_default();
    for f in joy_shape::files_needed(&src) {
        match std::fs::read(dir.join(&f)) {
            Ok(b) => {
                pictures.insert(f, b);
            }
            Err(e) => missing.push(format!("{f}: {e}")),
        }
    }
    let model = match joy_shape::make_files(&src, !a.lenient, a.detail, &pictures) {
        Ok(m) => m,
        Err(problems) => {
            if a.json {
                println!("{}", serde_json::json!({ "ok": false, "problems": problems }));
            } else {
                for p in &problems {
                    eprintln!("{p}");
                }
            }
            return Ok(ExitCode::from(1));
        }
    };
    let model = match a.split {
        Some(bed) => match joy_shape::split::split_to_fit(&model, bed, a.pegs) {
            // Its notes come out with the model's own.
            Ok(s) => s.model(&model),
            Err(e) => return Err((1, e)),
        },
        None => model,
    };
    for p in &a.parts {
        if !model.parts.iter().any(|x| &x.name == p) {
            return Err((2, format!("there is no part '{p}' (parts: {})", model.part_names().join(", "))));
        }
    }
    for f in model.picture_files() {
        if pictures.get(&f).is_some_and(|b| joy_shape::surface::picture_kind(b).is_none()) {
            missing.push(format!("{f} is not a PNG or JPEG picture"));
        }
    }
    let mut wrote = vec![];
    if !a.check {
        let mut write = |path: &PathBuf, bytes: Vec<u8>| -> Result<(), (u8, String)> {
            std::fs::write(path, bytes).map_err(|e| io(e, &path.display().to_string()))?;
            wrote.push(path.display().to_string());
            Ok(())
        };
        if let Some(p) = &a.glb {
            write(p, export::glb_with(&model, &a.parts, &pictures))?;
        }
        if let Some(p) = &a.stl {
            write(p, export::stl(&model, &a.parts))?;
        }
        if let Some(p) = &a.joy3d {
            let name = p.file_stem().and_then(|s| s.to_str()).unwrap_or("shape").to_string();
            let file = p.file_name().and_then(|s| s.to_str()).unwrap_or("shape.glb").to_string();
            let (glb, obj) = export::joy3d_with(&model, &a.parts, &name, &file, &pictures);
            write(p, glb)?;
            write(&p.with_extension("json"), serde_json::to_vec_pretty(&obj).unwrap_or_default())?;
        }
        if let Some(p) = &a.png {
            write(p, preview::png_with(&model, a.size, a.view, &pictures))?;
        }
        if let Some(p) = &a.render {
            let shot = joy_shape::render::Shot { size: a.size.min(1600), turn: a.angle.0, tilt: a.angle.1, ..Default::default() };
            write(p, joy_shape::render::png_with(&model, &shot, &pictures))?;
        }
    }
    let mut report = model.report();
    report["ok"] = serde_json::json!(model.warnings.is_empty());
    report["wrote"] = serde_json::json!(wrote);
    if !missing.is_empty() {
        report["pictures_missing"] = serde_json::json!(missing);
    }
    if a.json {
        println!("{report}");
    } else {
        for w in &model.warnings {
            eprintln!("{w}");
        }
        for m in &missing {
            eprintln!("picture not used (shown as the plain colour): {m}");
        }
        for n in &model.notes {
            eprintln!("{n}");
        }
        for p in &model.parts {
            let c = &p.check;
            println!(
                "{}: {} triangles, {:.1} x {:.1} x {:.1} {}, {}{}",
                p.name,
                c.triangles,
                c.size[0],
                c.size[1],
                c.size[2],
                model.unit.name(),
                if c.watertight { "closed solid" } else { "NOT closed" },
                c.holes.map(|h| format!(", {h} holes")).unwrap_or_default()
            );
        }
        for w in &wrote {
            println!("wrote {w}");
        }
    }
    Ok(ExitCode::from(if model.warnings.is_empty() { 0 } else { 1 }))
}

fn main() -> ExitCode {
    let argv: Vec<String> = std::env::args().skip(1).collect();
    match parse(&argv) {
        Ok(Ask::Print(text)) => {
            print!("{text}");
            ExitCode::SUCCESS
        }
        Ok(Ask::Run(a)) => match run(a) {
            Ok(code) => code,
            Err((code, msg)) => {
                eprintln!("joy-shape: {msg}");
                ExitCode::from(code)
            }
        },
        Err(msg) => {
            eprintln!("joy-shape: {msg}");
            ExitCode::from(2)
        }
    }
}
