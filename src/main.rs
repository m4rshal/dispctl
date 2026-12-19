use std::process::ExitCode;

const HELP: &str = "dispctl dpi <percent> [--monitor N]\ndispctl res <WIDTHxHEIGHT> [--monitor N]\ndispctl list\ndispctl status\nMonitor N corresponds to DISPLAYN; default is the primary display.";
const SCALES: [u32; 12] = [100, 125, 150, 175, 200, 225, 250, 300, 350, 400, 450, 500];

#[derive(Debug, PartialEq, Eq)]
enum Command {
    List,
    Dpi(u32, Option<u32>),
    Res(u32, u32, Option<u32>),
    Help,
    Version,
}

fn parse(args: &[String]) -> Result<Command, String> {
    let args: Vec<&str> = args.iter().map(String::as_str).collect();
    let (cmd, rest) = args.split_first().ok_or("Missing command; use --help")?;
    match (*cmd, rest) {
        ("list" | "status", []) => return Ok(Command::List),
        ("help" | "--help" | "-h", []) => return Ok(Command::Help),
        ("version" | "--version" | "-V" | "-v", []) => return Ok(Command::Version),
        _ => {}
    }
    let (value, monitor) = match rest {
        [value] => (*value, None),
        [value, "--monitor", n] => {
            let n: u32 = n.parse().map_err(|_| "Invalid monitor number")?;
            if n == 0 { return Err("Monitor must be positive".into()); }
            (*value, Some(n))
        }
        _ => return Err("Invalid arguments; use --help".into()),
    };
    match *cmd {
        "dpi" => {
            let p = value.trim_end_matches('%').parse().map_err(|_| "Invalid scale")?;
            if !SCALES.contains(&p) { return Err("Unsupported scale percentage".into()); }
            Ok(Command::Dpi(p, monitor))
        }
        "res" => {
            let (w, h) = value.split_once('x').ok_or("Use WIDTHxHEIGHT")?;
            let w = w.parse().map_err(|_| "Invalid width")?;
            let h = h.parse().map_err(|_| "Invalid height")?;
            if w == 0 || h == 0 { return Err("Dimensions must be positive".into()); }
            Ok(Command::Res(w, h, monitor))
        }
        _ => Err("Unknown command; use --help".into()),
    }
}

#[cfg(any(windows, test))]
fn scale_step(percent: u32, min: i32, max: i32) -> Result<i32, String> {
    let index = SCALES.iter().position(|&p| p == percent).ok_or("Invalid scale")? as i32;
    if min > 0 || max < 0 || min < -11 || max > 11 || max - min > 11 {
        return Err("Unexpected Windows DPI range".into());
    }
    let step = index + min;
    if step < min || step > max { return Err("Scale unavailable on this display".into()); }
    Ok(step)
}

#[cfg(windows)]
mod win;

fn run() -> Result<(), String> {
    let command = parse(&std::env::args().skip(1).collect::<Vec<_>>())?;
    match command {
        Command::Help => { println!("{HELP}"); Ok(()) }
        Command::Version => { println!("{}", env!("CARGO_PKG_VERSION")); Ok(()) }
        other => {
            #[cfg(windows)]
            { win::run(other) }
            #[cfg(not(windows))]
            { let _ = other; Err("Windows is required".into()) }
        }
    }
}

fn main() -> ExitCode {
    match run() {
        Ok(()) => ExitCode::SUCCESS,
        Err(e) => { eprintln!("dispctl: {e}"); ExitCode::FAILURE }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    fn p(s: &str) -> Result<Command, String> {
        parse(&s.split_whitespace().map(str::to_owned).collect::<Vec<_>>())
    }
    #[test]
    fn commands() {
        assert_eq!(p("dpi 125 --monitor 2"), Ok(Command::Dpi(125, Some(2))));
        assert_eq!(p("res 1920x1080"), Ok(Command::Res(1920, 1080, None)));
        assert_eq!(p("status"), Ok(Command::List));
    }
    #[test]
    fn invalid() {
        for s in ["dpi 110", "res 0x1080", "dpi 125 --monitor 0", "res abc", "list extra"] {
            assert!(p(s).is_err());
        }
    }
    #[test]
    fn relative_scale() {
        assert_eq!(scale_step(125, -2, 3), Ok(-1));
        assert_eq!(scale_step(150, -2, 3), Ok(0));
        assert!(scale_step(500, -2, 3).is_err());
        assert!(scale_step(125, i32::MIN, 3).is_err());
    }
}
