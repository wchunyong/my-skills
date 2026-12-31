# My Skills

使用 Rust 和 [CPUI](https://github.com/DEEIX-AI/cpui) 构建的本地多 Agent 技能浏览器。借鉴 [Winc](https://github.com/DEEIX-AI/Winc) 的深色编辑器体验，使用原生桌面窗口、后台扫描、虚拟列表和按需读取。无需启动本地服务。

## 运行

使用支持 Rust 2024 的稳定版工具链。本机已验证 macOS Apple Silicon。

```sh
cargo run --locked --release
```

macOS 打包需要 Xcode 命令行工具。以下命令生成本地签名的应用，未做 Developer ID 签名或公证。

```sh
./scripts/package-mac.sh
open "dist/My Skills.app"
```

## 使用

- 左栏可选择全局、Agent、共享入口、链接引用、异常和项目。项目旁的加号用于单独添加，底部「扫描项目目录」可从父目录中发现多个项目。管理范围保存在 `~/.my-skills/roots.json`。移出项目不删除任何项目内容。
- 中栏单击技能可展开或收起，点击文件夹逐层展开。使用 ⌘F 搜索名称、路径和描述，⌘R 重新扫描。重复名称保留各自来源，共用实际目录的入口合并展示。
- 右栏默认显示技能说明。点击中栏文件可阅读 Markdown、源文本或 PNG/JPEG。文本预览最多 512 KiB，超过 100 KB 的 Markdown 以源码展示，图片文件上限 8 MiB。可复制当前预览、在 Finder 定位或查看来源。两条竖向分隔线可拖动。
- 从中栏拖一项技能到左栏的全局、可写 Agent 或项目，检查目的路径后确认复制。默认保留原件，遇到同名目录停止，包内特殊文件及链接不自动展开复制。测试复制请使用临时项目。

## 当前边界

这是三栏客户端预览版。只扫描已知目录及主动选择的项目范围。目录与计数表示磁盘发现情况，并不验证客户端的真实加载、禁用状态或同名优先级。项目内指向未收录外部位置的链接会跳过。未实现全盘授权向导、自动监控、多项分发、创建链接、移动、覆盖或撤销。项目配置的读写能力与首版交付目标见 [PRD](./docs/My%20Skills%20V1%20产品需求文档.md)。

## 验证

```sh
cargo fmt --check
cargo clippy --release --all-targets -- -D warnings
cargo test --release
```

可选运行 `cargo test --release preview -- --ignored --nocapture` 读取当前用户全局目录并生成 `target/preview.png`。预览可能含本地文件内容，默认不纳入版本控制。离屏首帧不代表窗口冷启动耗时。
