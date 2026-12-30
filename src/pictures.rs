use base64::{Engine, engine::general_purpose::STANDARD};
use image::{ImageFormat, ImageReader, Limits};
use percent_encoding::percent_decode_str;
use std::{
    env,
    io::{self, Cursor, Write},
    path::Path,
};

pub fn auto_mode(tty: bool) -> &'static str {
    let var = |k| env::var(k).unwrap_or_default();
    if !tty {
        return "none";
    }
    if !var("TMUX").is_empty() || var("TERM").starts_with("screen") {
        return "blocks";
    }
    if var("TERM").contains("kitty")
        || var("TERM").contains("ghostty")
        || !var("KITTY_WINDOW_ID").is_empty()
    {
        return "kitty";
    }
    if !var("ITERM_SESSION_ID").is_empty() {
        return "iterm2";
    }
    match var("TERM_PROGRAM").as_str() {
        "iTerm.app" | "WezTerm" => "iterm2",
        "" if var("TERM") == "xterm-256color" && !var("SSH_TTY").is_empty() => ssh_default(),
        _ => "blocks",
    }
}

// SSH normally forwards TERM but omits TERM_PROGRAM. Do not guess the client
// from xterm-256color alone or read terminal responses from the user's input.
fn preference(key: &str) -> Option<String> {
    use std::path::PathBuf;
    let config = env::var_os("XDG_CONFIG_HOME")
        .filter(|d| !d.is_empty())
        .map(PathBuf::from)
        .or_else(|| env::var_os("HOME").map(|h| PathBuf::from(h).join(".config")));
    config.and_then(|dir| std::fs::read_to_string(dir.join("mdview").join(key)).ok())
}
fn ssh_default() -> &'static str {
    let pref = preference("ssh-image");
    match pref.as_deref().map(str::trim) {
        Some("iterm2") => "iterm2",
        Some("kitty") => "kitty",
        Some("none") => "none",
        _ => "blocks",
    }
}

pub fn path(url: &str) -> String {
    let name = url.split(['#', '?']).next().unwrap_or_default();
    percent_decode_str(name.strip_prefix("file://").unwrap_or(name))
        .decode_utf8_lossy()
        .into_owned()
}

pub fn linked(url: &str) -> bool {
    matches!(
        path(url)
            .as_str()
            .rsplit('.')
            .next()
            .unwrap_or("")
            .to_ascii_lowercase()
            .as_str(),
        "png" | "jpg" | "jpeg" | "gif" | "webp" | "bmp"
    )
}

// Some iTerm2 approval dialogs decode UTF-8 filenames as single-byte text.
// Use an ASCII alias only in the OSC metadata, never for the local path.
fn dialog_name(file: &Path) -> String {
    use pinyin::ToPinyin;
    use std::fmt::Write;
    let mode = env::var("MDVIEW_ITERM_NAME").ok().or_else(|| {
        env::var_os("SSH_TTY").filter(|v| !v.is_empty())?;
        preference("ssh-iterm-name")
    });
    if mode.as_deref().map(str::trim) != Some("pinyin") {
        return file
            .file_name()
            .unwrap_or_default()
            .to_string_lossy()
            .into_owned();
    }
    let mut name = String::new();
    for c in file
        .file_name()
        .unwrap_or_default()
        .to_string_lossy()
        .chars()
    {
        if c.is_ascii_graphic() || c == ' ' {
            name.push(c);
        } else if let Some(syllable) = c.to_pinyin() {
            name.push_str(syllable.plain());
        } else {
            write!(name, "_u{:04x}", c as u32).unwrap();
        }
    }
    name
}

pub fn show(
    out: &mut impl Write,
    root: &Path,
    url: &str,
    mode: &str,
    width: usize,
    height: usize,
) -> io::Result<()> {
    let file = root.join(path(url));
    if !file.is_file() || file.metadata()?.len() > 64 * 1024 * 1024 {
        return Err(io::Error::other("文件不存在、不是常规文件或超过 64 MiB"));
    }
    let source = std::fs::read(&file)?;
    let mut reader = ImageReader::new(Cursor::new(&source)).with_guessed_format()?;
    let png_source = reader.format() == Some(ImageFormat::Png);
    let mut limits = Limits::default();
    limits.max_image_width = Some(16384);
    limits.max_image_height = Some(16384);
    limits.max_alloc = Some(256 * 1024 * 1024);
    reader.limits(limits);
    let img = reader.decode().map_err(io::Error::other)?;
    let ratio = img.width() as f64 / img.height() as f64;
    let cols = width
        .min((height as f64 * 2. * ratio).round() as usize)
        .max(1);
    let rows = ((cols as f64 / ratio / 2.).round() as usize).clamp(1, height);
    if mode == "blocks" {
        let pixels = img.thumbnail_exact(cols as u32, rows as u32 * 2).to_rgb8();
        for y in 0..rows as u32 {
            for x in 0..cols as u32 {
                let [r, g, b] = pixels.get_pixel(x, y * 2).0;
                let [a, c, d] = pixels.get_pixel(x, y * 2 + 1).0;
                write!(out, "\x1b[38;2;{r};{g};{b};48;2;{a};{c};{d}m▀")?;
            }
            writeln!(out, "\x1b[0m")?;
        }
        return Ok(());
    }
    // iTerm2 scales the original raster in its own cell geometry. Do not
    // constrain it to the viewport height or downsample it to character cells.
    if mode == "iterm2" {
        let mut data = Cursor::new(Vec::new());
        if png_source {
            data = Cursor::new(source);
        } else {
            img.write_to(&mut data, ImageFormat::Png)
                .map_err(io::Error::other)?;
        }
        // iTerm2 expects a Base64 filename and the byte count before Base64 encoding.
        let name = STANDARD.encode(dialog_name(&file));
        let size = data.get_ref().len();
        return writeln!(
            out,
            "\x1b]1337;File=inline=1;name={name};size={size};width={width};height=auto;preserveAspectRatio=1:{}\x07",
            STANDARD.encode(data.into_inner())
        );
    }
    let mut png = Cursor::new(Vec::new());
    let img = if img.width() > 2400 || img.height() > 2400 {
        img.thumbnail(2400, 2400)
    } else {
        img
    };
    img.write_to(&mut png, ImageFormat::Png)
        .map_err(io::Error::other)?;
    let bytes = STANDARD.encode(png.into_inner());
    let mut chunks = bytes.as_bytes().chunks(4096).peekable();
    write!(out, "\x1b_Ga=T,f=100,q=2,c={cols},r={rows},")?;
    while let Some(chunk) = chunks.next() {
        write!(out, "m={};", u8::from(chunks.peek().is_some()))?;
        out.write_all(chunk)?;
        write!(out, "\x1b\\")?;
        if chunks.peek().is_some() {
            write!(out, "\x1b_G")?
        }
    }
    writeln!(out)?;
    Ok(())
}
