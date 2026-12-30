# mdview

使用 Rust 编写的终端 Markdown 阅读器。支持中文、表格、代码块、列表和本地图片。默认根据终端宽度排版，窄屏下宽表会按行展示。

## 使用

```sh
mdview README.md
mdview --show-images 报告.md
mdview -w 120 报告.md
cat README.md | mdview -
mdview --help
```

默认只显示图片说明和路径。使用 `--show-images` 后，程序会读取 Markdown 图片和普通图片链接指向的本地文件。路径相对于文档目录，标准输入则使用当前目录。不下载远程图片。用 `--no-links` 可跳过普通图片链接。

| 选项 | 作用 |
| --- | --- |
| `--image iterm2` | 使用 iTerm2 内嵌图片协议 |
| `--image kitty` | 使用 Kitty 图形协议 |
| `--image blocks` | 用彩色字符预览 |
| `--no-images` | 关闭图片渲染 |

SSH 会话只传入 `xterm-256color` 时，可在 `~/.config/mdview/ssh-image` 写入 `iterm2`、`kitty` 或 `blocks`。旧版 iTerm2 弹窗中文乱码时，可设置环境变量 `MDVIEW_ITERM_NAME=pinyin`，正文仍保留中文。

## 下载与安装

进入 [GitHub Actions](https://github.com/popopopoqw/mdview/actions/workflows/build.yml)，选择成功运行的任务，在 Artifacts 中下载匹配系统和架构的构建产物。解压外层文件，在同一目录校验 SHA-256 后解压软件包。将 `mdview` 或 `mdview.exe` 放进 PATH 中的目录。

| 系统 | 架构 | 软件包 |
| --- | --- | --- |
| Linux GNU | x86_64、ARM64 | tar.gz |
| macOS | Apple Silicon、Intel | tar.gz |
| Windows | x86_64 | zip |

Linux 可用 `sha256sum -c *.sha256` 校验，macOS 可用 `shasum -a 256 -c *.sha256`。Windows 可用 PowerShell 的 `Get-FileHash *.zip` 与校验文件比对。

## 从源码构建

安装稳定版 Rust 后运行以下命令。

```sh
cargo test --locked
cargo build --release --locked
cargo install --path . --locked
```

推送到 main、提交面向 main 的拉取请求、推送 v 开头的标签或手动运行工作流时，GitHub Actions 会在各平台测试和打包。每个包包含程序、README 和 MIT 许可证。
