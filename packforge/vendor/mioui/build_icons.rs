//! Compile the 24-unit UI paths once. The application only transforms points.
use kurbo::{BezPath, PathEl, Point};
use std::fmt::Write;

pub fn compile(root: &str) {
    println!("cargo:rerun-if-changed={root}res/ui.paths");
    println!("cargo:rerun-if-changed={root}build_icons.rs");
    let mut names = Vec::new();
    let mut code = String::new();
    let mut part = 0;
    #[cfg(feature = "mobile")]
    let mobile = {
        println!("cargo:rerun-if-changed={root}res/mobile.paths");
        include_str!("res/mobile.paths")
    };
    #[cfg(not(feature = "mobile"))]
    let mobile = "";
    for raw in include_str!("res/ui.paths").lines().chain(mobile.lines()) {
        let line = raw.split('#').next().unwrap().trim();
        if line.is_empty() {
            continue;
        }
        if line.starts_with('[') {
            if !names.is_empty() {
                code.push_str("],");
            }
            let name = line.trim_matches(['[', ']']);
            names.push(name);
            write!(code, "Self::{name}=>&[").unwrap();
            part = 0;
            continue;
        }
        let mut fields = line.splitn(3, ' ');
        let fill = match fields.next().unwrap() {
            "fill" => true,
            "stroke" => false,
            _ => panic!("{line}"),
        };
        let angle = fields.next().unwrap().parse::<f64>().unwrap().to_radians();
        let path = BezPath::from_svg(fields.next().unwrap()).expect("SVG icon path");
        let mut points = Vec::new();
        let mut flush = |points: &mut Vec<Point>, closed| {
            if points.len() < 2 {
                points.clear();
                return;
            }
            if points.first() == points.last() {
                points.pop();
            }
            write!(
                code,
                "Part{{index:{part},fill:{fill},closed:{closed},points:&["
            )
            .unwrap();
            for v in points.drain(..) {
                let (x, y) = (v.x - 12., v.y - 12.);
                let (s, c) = angle.sin_cos();
                let (u, v) = ((x * c - y * s) * 100., (x * s + y * c) * 100.);
                write!(code, "[{},{}],", u.round() as i16, v.round() as i16).unwrap();
            }
            code.push_str("]},");
        };
        kurbo::flatten(path.iter(), 0.085, |el| match el {
            PathEl::MoveTo(p) => {
                flush(&mut points, false);
                points.push(p);
            }
            PathEl::LineTo(p) => points.push(p),
            PathEl::ClosePath => flush(&mut points, true),
            _ => unreachable!(),
        });
        flush(&mut points, false);
        part += 1;
    }
    code.push_str("]}}}");
    let file = std::path::PathBuf::from(std::env::var_os("OUT_DIR").unwrap()).join("ui_icons.rs");
    let types = names.join(",");
    let mut output=format!("#[allow(dead_code)] #[derive(Clone,Copy,Debug,PartialEq,Eq)] pub enum Ic{{{types}}} impl Ic{{fn paths(self)->&'static [Part]{{match self{{{code}");
    let all = names
        .iter()
        .map(|n| format!("Ic::{n}"))
        .collect::<Vec<_>>()
        .join(",");
    write!(output, "#[cfg(test)] pub const ALL:&[Ic]=&[{all}];").unwrap();
    std::fs::write(file, output).unwrap();
}
