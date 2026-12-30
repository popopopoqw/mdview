use std::{
    io::Write,
    process::{Command, Stdio},
};
use unicode_width::UnicodeWidthStr;
fn render(md: &str, args: &[&str]) -> String {
    render_name(md, args, "utf8")
}
fn render_name(md: &str, args: &[&str], mode: &str) -> String {
    let mut cmd = Command::new(env!("CARGO_BIN_EXE_mdview"))
        .args(args)
        .arg("-")
        .env("MDVIEW_IMAGE", "blocks")
        .env("MDVIEW_ITERM_NAME", mode)
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .spawn()
        .unwrap();
    cmd.stdin.take().unwrap().write_all(md.as_bytes()).unwrap();
    let out = cmd.wait_with_output().unwrap();
    assert!(out.status.success());
    String::from_utf8(out.stdout).unwrap()
}
#[test]
fn table() {
    for w in [12, 21, 37, 80, 139] {
        let out = render(
            "| 编号 | 结论 | 详细情况 |\n|:--|:-:|--:|\n|1234|✅|中文测试👩‍💻换行<br>正常|",
            &["-w", &w.to_string()],
        );
        assert!(out.lines().all(|l| l.width() <= w), "{out}");
        assert_eq!(out.lines().next().unwrap().width(), w);
        assert!(out.contains("✅") && out.contains("👩‍💻"));
    }
}
#[test]
fn code() {
    let out = render(
        "```rust\n    ![x](missing.png)\n    let a = 42;\n```",
        &["--image", "blocks"],
    );
    assert!(
        out.contains("│     ![x](missing.png)")
            && out.contains("│     let a = 42;")
            && !out.contains("[图")
    );
}
#[test]
fn links() {
    let out = render(
        "![示例](a.png) [链接](b.jpg)\n\n![例](https://example.org/a.png)",
        &["--no-images"],
    );
    assert!(
        out.contains("[图1] a.png")
            && out.contains("[图2] b.jpg")
            && out.contains("[图3] https://")
    );
    assert!(!out.contains('\x1b'));
}
#[test]
fn missing() {
    let out = render("![缺失](bad%1B.png)\n\n继续阅读", &["--image", "blocks"]);
    assert!(out.contains("无法显示图片") && out.contains("继续阅读") && !out.contains('\x1b'));
}

#[test]
fn iterm2_preserves_png_and_fits_width() {
    use base64::{Engine, engine::general_purpose::STANDARD};
    let file = std::env::temp_dir().join(format!("mdview-{}-集群接管.png", std::process::id()));
    let mut png = std::io::Cursor::new(Vec::new());
    image::DynamicImage::new_rgb8(16, 256)
        .write_to(&mut png, image::ImageFormat::Png)
        .unwrap();
    let mut f = std::fs::File::create_new(&file).unwrap();
    f.write_all(png.get_ref()).unwrap();
    drop(f);
    let markdown = format!("![截图](<{}>)", file.to_string_lossy().replace('\\', "/"));
    let output = render(&markdown, &["--image", "iterm2", "-w", "135"]);
    let alias = render_name(&markdown, &["--image", "iterm2"], "pinyin");
    let latin = STANDARD.encode(format!("mdview-{}-jiqunjieguan.png", std::process::id()));
    assert!(alias.contains(&format!("name={latin};")));
    let name = STANDARD.encode(file.file_name().unwrap().as_encoded_bytes());
    assert!(output.contains("集群接管.png"));
    let size = png.get_ref().len();
    std::fs::remove_file(file).unwrap();
    assert!(output.contains(&format!(
        "\x1b]1337;File=inline=1;name={name};size={size};width=135;height=auto;preserveAspectRatio=1:{}\x07",
        STANDARD.encode(png.into_inner())
    )));
}

#[test]
fn pictures_require_opt_in() {
    let md = "![截图](missing.png) [链接](missing.jpg)";
    let plain = render(md, &[]);
    assert!(plain.contains("[图1] missing.png") && plain.contains("[图2] missing.jpg"));
    assert!(!plain.contains("无法显示图片"));
    assert_eq!(plain, render(md, &["--show-images", "--no-images"]));
    assert_eq!(
        render(md, &["--show-images"])
            .matches("无法显示图片")
            .count(),
        2
    );
}
