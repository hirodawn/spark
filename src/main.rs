//! spark — instantly render Markdown beautifully in your terminal.
//!
//! Reads a file (or stdin), renders it to styled, wrapped, ANSI-colored text,
//! and prints to stdout. Pipe-friendly: `spark README.md | less -R`.

use clap::Parser;
use ratatui::style::{Color, Modifier, Style};
use ratatui::text::{Line, Span};
use std::io::{self, IsTerminal, Read, Write};

mod markdown;

#[derive(Parser, Debug)]
#[command(name = "spark", version, about = "Render Markdown beautifully in your terminal")]
struct Args {
    /// Markdown file. If omitted, reads stdin.
    file: Option<String>,
    /// Force wrap width (default: terminal width, or 80 if not a tty).
    #[arg(short = 'w', long)]
    width: Option<usize>,
    /// Light theme (default: dark/auto).
    #[arg(short = 'l', long)]
    light: bool,
    /// Page through a pager (`less -R`) when output is a terminal.
    #[arg(short = 'p', long)]
    page: bool,
    /// Live mode: re-render whenever the file changes, until Ctrl+C.
    #[arg(short = 'W', long)]
    watch: bool,
}

fn main() -> io::Result<()> {
    let args = Args::parse();

    let text = match &args.file {
        Some(p) => std::fs::read_to_string(p)?,
        None => {
            let mut s = String::new();
            io::stdin().read_to_string(&mut s)?;
            s
        }
    };

    let is_tty = io::stdout().is_terminal();
    let width = args.width.unwrap_or_else(|| {
        if is_tty {
            term_width().unwrap_or(80)
        } else {
            80
        }
    });

    let theme = if args.light { "InspiredGitHub" } else { "base16-ocean.dark" };
    let ss = syntect::parsing::SyntaxSet::load_defaults_newlines();
    let ts = syntect::highlighting::ThemeSet::load_defaults();

    if args.watch {
        if args.file.is_none() {
            eprintln!("spark: --watch requires a file argument");
            std::process::exit(2);
        }
        return watch(&args, &ss, &ts, theme);
    }

    let lines = markdown::render_lines(&text, &ss, &ts, theme);
    let wrapped = wrap(&lines, width.saturating_sub(1).max(1));

    let out = render_ansi(&wrapped);

    // Paging: only when stdout is a tty and requested (or implicit when long + tty).
    let use_pager = args.page || (is_tty && out.lines().count() > term_height().unwrap_or(24));
    if use_pager && is_tty {
        page_through(&out)?;
    } else {
        let stdout = io::stdout();
        let mut h = stdout.lock();
        h.write_all(out.as_bytes())?;
    }
    Ok(())
}

fn term_width() -> Option<usize> {
    unsafe {
        let mut ws: libc::winsize = std::mem::zeroed();
        if libc::ioctl(libc::STDOUT_FILENO, libc::TIOCGWINSZ, &mut ws as *mut _) == 0 {
            if ws.ws_col > 0 {
                return Some(ws.ws_col as usize);
            }
        }
    }
    std::env::var("COLUMNS").ok().and_then(|s| s.parse().ok())
}

fn term_height() -> Option<usize> {
    unsafe {
        let mut ws: libc::winsize = std::mem::zeroed();
        if libc::ioctl(libc::STDOUT_FILENO, libc::TIOCGWINSZ, &mut ws as *mut _) == 0 {
            if ws.ws_row > 0 {
                return Some(ws.ws_row as usize);
            }
        }
    }
    None
}

fn page_through(content: &str) -> io::Result<()> {
    use std::process::{Command, Stdio};
    let pager = std::env::var("PAGER").unwrap_or_else(|_| "less -R".to_string());
    let mut parts = pager.split_whitespace();
    let prog = parts.next().unwrap_or("less");
    let opts: Vec<&str> = parts.collect();
    let mut child = Command::new(prog)
        .args(&opts)
        .stdin(Stdio::piped())
        .spawn()
        .or_else(|_| {
            Command::new("less")
                .args(["-R"])
                .stdin(Stdio::piped())
                .spawn()
        })
        .or_else(|_| {
            Command::new("more").stdin(Stdio::piped()).spawn()
        });
    match child.as_mut() {
        Ok(c) => {
            if let Some(sin) = c.stdin.as_mut() {
                let _ = sin.write_all(content.as_bytes());
            }
            let _ = c.wait();
            Ok(())
        }
        Err(_) => {
            // no pager available; just print
            let stdout = io::stdout();
            let mut h = stdout.lock();
            h.write_all(content.as_bytes())
        }
    }
}

/// Wrap styled lines to `width` cells.
fn wrap(lines: &[Line<'static>], width: usize) -> Vec<Line<'static>> {
    let width = width.max(1);
    let mut out = Vec::new();
    for line in lines {
        let mut current = Line::default();
        let mut curw = 0usize;
        for span in &line.spans {
            let mut buf = String::new();
            for c in span.content.chars() {
                let cw = char_cell(c);
                if curw + cw > width && (!buf.is_empty() || curw > 0) {
                    if !buf.is_empty() {
                        current.spans.push(Span::styled(std::mem::take(&mut buf), span.style));
                    }
                    out.push(std::mem::take(&mut current));
                    curw = 0;
                }
                if c == '\n' {
                    if !buf.is_empty() {
                        current.spans.push(Span::styled(std::mem::take(&mut buf), span.style));
                    }
                    out.push(std::mem::take(&mut current));
                    curw = 0;
                    continue;
                }
                buf.push(c);
                curw += cw;
            }
            if !buf.is_empty() {
                current.spans.push(Span::styled(std::mem::take(&mut buf), span.style));
            }
        }
        out.push(current);
    }
    if out.is_empty() {
        out.push(Line::raw(""));
    }
    out
}

/// Render styled lines to an ANSI-colored string.
fn render_ansi(lines: &[Line<'static>]) -> String {
    let mut out = String::new();
    let mut style = Style::default();
    for line in lines {
        if line.spans.is_empty() {
            out.push('\n');
            continue;
        }
        for span in &line.spans {
            if span.style != style {
                push_transition(&mut out, span.style, style);
                style = span.style;
            }
            out.push_str(&span.content);
        }
        out.push_str("\x1b[0m");
        style = Style::default();
        out.push('\n');
    }
    out
}

fn push_transition(out: &mut String, new: Style, _old: Style) {
    out.push_str("\x1b[0m");
    if new.add_modifier != Modifier::empty() {
        let m = new.add_modifier;
        if m.contains(Modifier::BOLD) {
            out.push_str("\x1b[1m");
        }
        if m.contains(Modifier::ITALIC) {
            out.push_str("\x1b[3m");
        }
        if m.contains(Modifier::UNDERLINED) {
            out.push_str("\x1b[4m");
        }
        if m.contains(Modifier::CROSSED_OUT) {
            out.push_str("\x1b[9m");
        }
    }
    if let Some(fg) = new.fg {
        out.push_str(&color_fg(fg));
    }
    if let Some(bg) = new.bg {
        out.push_str(&color_bg(bg));
    }
}

fn color_fg(c: Color) -> String {
    let code = match c {
        Color::Reset | Color::Gray => "39".to_string(),
        Color::Black => "30".to_string(),
        Color::Red => "31".to_string(),
        Color::Green => "32".to_string(),
        Color::Yellow => "33".to_string(),
        Color::Blue => "34".to_string(),
        Color::Magenta => "35".to_string(),
        Color::Cyan => "36".to_string(),
        Color::LightRed => "91".to_string(),
        Color::LightGreen => "92".to_string(),
        Color::LightYellow => "93".to_string(),
        Color::LightBlue => "94".to_string(),
        Color::LightMagenta => "95".to_string(),
        Color::LightCyan => "96".to_string(),
        Color::White => "97".to_string(),
        Color::DarkGray => "90".to_string(),
        Color::Rgb(r, g, b) => format!("38;2;{};{};{}", r, g, b),
        _ => "39".to_string(),
    };
    format!("\x1b[{}m", code)
}

fn color_bg(c: Color) -> String {
    match c {
        Color::Rgb(r, g, b) => format!("\x1b[48;2;{};{};{}m", r, g, b),
        Color::Black => "\x1b[40m".to_string(),
        Color::Reset => "\x1b[49m".to_string(),
        _ => "\x1b[49m".to_string(),
    }
}

fn char_cell(c: char) -> usize {
    use unicode_width::UnicodeWidthChar;
    c.width().unwrap_or(0)
}

fn render_source(path: &str, ss: &syntect::parsing::SyntaxSet, ts: &syntect::highlighting::ThemeSet, theme: &str, width: usize) -> String {
    let text = std::fs::read_to_string(path).unwrap_or_default();
    let lines = markdown::render_lines(&text, ss, ts, theme);
    let wrapped = wrap(&lines, width.saturating_sub(1).max(1));
    render_ansi(&wrapped)
}

fn watch(args: &Args, ss: &syntect::parsing::SyntaxSet, ts: &syntect::highlighting::ThemeSet, theme: &str) -> io::Result<()> {
    let path = args.file.as_deref().unwrap();
    let is_tty = io::stdout().is_terminal();
    let width = args.width.unwrap_or_else(|| if is_tty { term_width().unwrap_or(80) } else { 80 });
    let mut last_mtime = std::fs::metadata(path).and_then(|m| m.modified()).ok();

    print!("\x1b[H\x1b[2J");
    let _ = io::stdout().flush();
    let out = render_source(path, ss, ts, theme, width);
    print!("{}", out);
    let _ = io::stdout().flush();
    eprintln!("spark --watch {}  (Ctrl+C to exit)", path);

    loop {
        std::thread::sleep(std::time::Duration::from_millis(150));
        let m = std::fs::metadata(path).and_then(|m| m.modified()).ok();
        if m != last_mtime {
            last_mtime = m;
            print!("\x1b[H\x1b[2J");
            let out = render_source(path, ss, ts, theme, width);
            print!("{}", out);
            let _ = io::stdout().flush();
        }
    }
}
