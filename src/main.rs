mod layout;
mod pictures;
use layout::wrap;
use pulldown_cmark::{CodeBlockKind, Event, Options, Parser, Tag, TagEnd};
use std::{
    env, fs,
    io::{self, IsTerminal, Read, Write},
    path::{Path, PathBuf},
};
use terminal_size::{Height, Width, terminal_size};

const HELP: &str = "mdview 0.1.6  在终端阅读 Markdown

用法  mdview [选项] 文件.md
      cat 文件.md | mdview -

  -w, --width N     指定列数，默认使用当前终端宽度
  --show-images     显示本地图片，默认自动选择终端协议
  --image MODE      指定渲染方式并启用图片，支持 auto / kitty / iterm2 / blocks / none
  --no-images       只显示图片说明和路径（默认）
  --no-links        仅渲染标准 Markdown 图片，跳过普通截图链接
  -h, --help        查看帮助

本地图片相对 Markdown 文件解析，标准输入使用当前目录。不会下载远程图片。
--show-images 可通过 MDVIEW_IMAGE 指定协议。自动模式下普通终端使用彩色字符预览，重定向到文件或管道时只输出文本。
SSH 仅传入 xterm-256color 时可在 ~/.config/mdview/ssh-image 设置 iterm2、kitty 或 blocks。
手动指定 --image 可覆盖自动选择。SSH 弹窗名称读取 ~/.config/mdview/ssh-iterm-name。
设置 MDVIEW_ITERM_NAME=utf8 或 pinyin 可临时切换原名和拼音。";

fn clean(s: &str) -> String {
    s.chars()
        .filter(|&ch| ch == '\n' || ch == '\t' || !ch.is_control())
        .collect::<String>()
        .replace('\t', "    ")
}
struct Viewer<W> {
    out: W,
    width: usize,
    height: usize,
    mode: String,
    root: PathBuf,
    color: bool,
    links: bool,
    text: String,
    queued: Vec<(usize, String)>,
    serial: usize,
}
impl<W: Write> Viewer<W> {
    fn lines(&mut self, s: &str, prefix: &str, style: &str) -> io::Result<()> {
        let w = self.width - unicode_width::UnicodeWidthStr::width(prefix);
        for l in wrap(s, w) {
            if self.color && !style.is_empty() {
                writeln!(self.out, "\x1b[{style}m{prefix}{l}\x1b[0m")?
            } else {
                writeln!(self.out, "{prefix}{l}")?
            }
        }
        Ok(())
    }
    fn images(&mut self) -> io::Result<()> {
        for (n, url) in std::mem::take(&mut self.queued) {
            let local = !url.contains("://") || url.starts_with("file://");
            if self.mode == "none" || !local || url.starts_with("data:") {
                let name = if url.starts_with("data:") {
                    "内嵌数据已略过"
                } else {
                    &url
                };
                self.lines(&format!("[图{n}] {name}"), "", "2")?;
                continue;
            }
            self.lines(
                &format!(
                    "[图{n}] {}",
                    Path::new(&clean(&pictures::path(&url)))
                        .file_name()
                        .unwrap_or_default()
                        .to_string_lossy()
                ),
                "",
                "2",
            )?;
            if let Err(e) = pictures::show(
                &mut self.out,
                &self.root,
                &url,
                &self.mode,
                self.width,
                self.height,
            ) {
                if e.kind() == io::ErrorKind::BrokenPipe {
                    return Err(e);
                }
                self.lines(&format!("无法显示图片 {url}（{e}）"), "", "33")?;
            }
        }
        Ok(())
    }
    fn flush(&mut self, style: &str, quote: bool) -> io::Result<()> {
        let text = std::mem::take(&mut self.text);
        if !text.is_empty() {
            self.lines(text.trim_end(), if quote { "│ " } else { "" }, style)?
        }
        self.images()
    }
    fn render(&mut self, md: &str) -> io::Result<()> {
        let mut align = Vec::new();
        let mut rows = Vec::new();
        let mut row = Vec::new();
        let mut lists: Vec<Option<u64>> = vec![];
        let mut quote = 0usize;
        let mut code = false;
        let mut image = None;
        let mut link = None;
        let opts =
            Options::ENABLE_TABLES | Options::ENABLE_STRIKETHROUGH | Options::ENABLE_TASKLISTS;
        for event in Parser::new_ext(md, opts) {
            match event {
                Event::Start(Tag::Table(a)) => {
                    self.flush("", false)?;
                    align = a;
                    rows.clear()
                }
                Event::End(TagEnd::TableCell) => row.push(std::mem::take(&mut self.text)),
                Event::End(TagEnd::TableHead | TagEnd::TableRow) => {
                    rows.push(std::mem::take(&mut row))
                }
                Event::End(TagEnd::Table) => {
                    layout::table(&mut self.out, &rows, &align, self.width)?;
                    self.images()?;
                    writeln!(self.out)?
                }
                Event::Start(Tag::CodeBlock(kind)) => {
                    self.flush("", false)?;
                    let name = match kind {
                        CodeBlockKind::Fenced(s) => clean(&s),
                        _ => String::new(),
                    };
                    self.lines(&format!("┌─ {name}"), "", "36")?;
                    code = true;
                }
                Event::End(TagEnd::CodeBlock) => {
                    let text = std::mem::take(&mut self.text);
                    self.lines(text.strip_suffix('\n').unwrap_or(&text), "│ ", "36")?;
                    writeln!(self.out, "└{}\n", "─".repeat(self.width - 1))?;
                    code = false
                }
                Event::Start(Tag::List(start)) => {
                    self.flush("", quote > 0)?;
                    lists.push(start)
                }
                Event::End(TagEnd::List(_)) => {
                    lists.pop();
                    if lists.is_empty() {
                        writeln!(self.out)?
                    }
                }
                Event::Start(Tag::Item) => {
                    self.text
                        .push_str(&"  ".repeat(lists.len().saturating_sub(1)));
                    if let Some(Some(i)) = lists.last_mut() {
                        self.text.push_str(&format!("{i}. "));
                        *i = i.saturating_add(1)
                    } else {
                        self.text.push_str("• ")
                    }
                }
                Event::End(TagEnd::Item) => self.flush("", quote > 0)?,
                Event::Start(Tag::BlockQuote(_)) => quote += 1,
                Event::End(TagEnd::BlockQuote(_)) => quote = quote.saturating_sub(1),
                Event::Start(Tag::Image { dest_url, .. }) => image = Some(clean(&dest_url)),
                Event::Start(Tag::Link { dest_url, .. }) => {
                    link = Some((clean(&dest_url), self.serial))
                }
                Event::End(TagEnd::Image) => {
                    if let Some(url) = image.take() {
                        self.queue(url)
                    }
                }
                Event::End(TagEnd::Link) => {
                    if let Some((url, serial)) = link.take()
                        && self.serial == serial
                    {
                        if self.links && pictures::linked(&url) {
                            self.queue(url)
                        } else if !self.text.ends_with(&url) {
                            self.text.push_str(&format!(" ({url})"))
                        }
                    }
                }
                Event::End(TagEnd::Heading(_)) => {
                    self.flush("1;96", quote > 0)?;
                    writeln!(self.out, "{}", "─".repeat(self.width))?
                }
                Event::End(TagEnd::Paragraph) => {
                    self.flush("", quote > 0)?;
                    if lists.is_empty() {
                        writeln!(self.out)?
                    }
                }
                Event::Text(s) | Event::Code(s) => self.text.push_str(&clean(&s)),
                Event::Html(s) | Event::InlineHtml(s) => {
                    if matches!(
                        s.trim().to_lowercase().as_str(),
                        "<br>" | "<br/>" | "<br />"
                    ) {
                        self.text.push('\n')
                    } else {
                        self.text.push_str(&clean(&s))
                    }
                }
                Event::End(TagEnd::HtmlBlock) => self.flush("", false)?,
                Event::SoftBreak | Event::HardBreak => self.text.push('\n'),
                Event::Rule => writeln!(self.out, "{}", "─".repeat(self.width))?,
                Event::TaskListMarker(done) => {
                    self.text.push_str(if done { "[x] " } else { "[ ] " })
                }
                _ => {}
            }
        }
        self.flush(if code { "36" } else { "" }, false)?;
        self.out.flush()
    }
    fn queue(&mut self, url: String) {
        self.serial += 1;
        self.text.push_str(&format!("[图{}]", self.serial));
        self.queued.push((self.serial, url));
    }
}

fn run() -> Result<(), Box<dyn std::error::Error>> {
    let tty = io::stdout().is_terminal();
    let mut mode = "none".to_string();
    let mut args = env::args().skip(1);
    let mut file = None;
    let mut links = true;
    let (Width(cols), Height(rows)) = terminal_size().unwrap_or_else(|| {
        (
            Width(
                env::var("COLUMNS")
                    .ok()
                    .and_then(|s| s.parse().ok())
                    .unwrap_or(80),
            ),
            Height(36),
        )
    });
    let mut width = cols as usize;
    let mut flags = true;
    while let Some(a) = args.next() {
        if flags {
            match a.as_str() {
                "--help" | "-h" => {
                    println!("{HELP}");
                    return Ok(());
                }
                "--version" | "-V" => {
                    println!("mdview {}", env!("CARGO_PKG_VERSION"));
                    return Ok(());
                }
                "-w" | "--width" => {
                    width = args.next().ok_or("缺少列数")?.parse()?;
                    continue;
                }
                "--show-images" => {
                    if mode == "none" {
                        mode = env::var("MDVIEW_IMAGE").unwrap_or_else(|_| "auto".into());
                    }
                    continue;
                }
                "--image" => {
                    mode = args.next().ok_or("缺少图片模式")?;
                    continue;
                }
                "--no-images" => {
                    mode = "none".into();
                    continue;
                }
                "--no-links" => {
                    links = false;
                    continue;
                }
                "--" => {
                    flags = false;
                    continue;
                }
                _ if a.starts_with('-') && a != "-" => {
                    return Err(format!("未知选项 {a}，请查看 mdview -h").into());
                }
                _ => {}
            }
        }
        if file.replace(a).is_some() {
            return Err("请指定一个文件".into());
        }
    }
    if mode == "auto" {
        mode = pictures::auto_mode(tty).into()
    }
    if !matches!(mode.as_str(), "none" | "blocks" | "kitty" | "iterm2") {
        return Err("不支持的图片模式，请查看 mdview -h".into());
    }
    if !(4..=65535).contains(&width) {
        return Err("宽度应为 4 到 65535 列".into());
    }
    if file.is_none() && io::stdin().is_terminal() {
        println!("{HELP}");
        return Ok(());
    }
    let file = file.unwrap_or_else(|| "-".into());
    let mut md = String::new();
    let mut root = PathBuf::from(".");
    if file == "-" {
        io::stdin().read_to_string(&mut md)?;
    } else {
        md = fs::read_to_string(&file).map_err(|e| format!("{file}: {e}"))?;
        root = Path::new(&file).parent().unwrap_or(Path::new(".")).into();
    }
    let color = tty && env::var_os("NO_COLOR").is_none();
    let mut viewer = Viewer {
        out: io::BufWriter::new(io::stdout().lock()),
        width,
        height: (rows as usize).saturating_sub(3).clamp(1, 256),
        mode,
        root,
        color,
        links,
        text: String::new(),
        queued: vec![],
        serial: 0,
    };
    viewer.render(md.trim_start_matches('\u{feff}'))?;
    Ok(())
}
fn main() {
    if let Err(e) = run() {
        if e.downcast_ref::<io::Error>()
            .is_some_and(|e| e.kind() == io::ErrorKind::BrokenPipe)
        {
            return;
        }
        eprintln!("mdview: {e}");
        std::process::exit(1)
    }
}
