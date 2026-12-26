# 编译手册

## 环境

- Windows 10 / 11，64 位。
- Rust 稳定版，MSVC 工具链(`stable-x86_64-pc-windows-msvc`)。发布版是用 Rust 1.99.1 编的，更旧的版本没有试过。
- Visual Studio Build Tools 的「使用 C++ 的桌面开发」(链接器和 Windows SDK)。
- Git。界面工具包 [windows-widget-kit](https://github.com/Simohara/windows-widget-kit) 由 cargo 按 `crates/radar-app/Cargo.toml` 里钉住的提交自动拉取，不用手动下载。

## 编译桌面程序

```powershell
git clone https://github.com/Simohara/potato-radar
Set-Location potato-radar
```

```powershell
cargo build --release -p radar-app --target-dir target/portable
```

产物为 `target\portable\release\radar-app.exe`。需要完整功能时，请下载 [Releases](https://github.com/Simohara/potato-radar/releases/latest) 中的正式版。

## 自行编译的功能范围

公开源码用占位实现替代胜率预测、伤害估算和个人实力评分。部分数字可能显示为默认值，不能用于判断对局。`crates/radar-model-sys/lib/x86_64-pc-windows-msvc/radar_model.lib` 是过时的研究参考文件，当前构建不会链接它。

读取实况需要游戏版本对应的实体定义，公开仓库没有附带这些文件。编译时 `crates/radar-app/build.rs` 会从 `%RADAR_MODELS%\defs\<游戏版本>.json` 读取定义。未设置 `RADAR_MODELS` 时，默认目录是 `%LOCALAPPDATA%\potato-radar\model\export\defs`。缺少定义仍可编译，但会限制实况解码。补齐实体定义也不会启用上述预测和评分。

## 测试

```powershell
cargo test --workspace
```

- 出图的测试默认不跑，要加 `-- --include-ignored`，图片写到 `target\shots\`。
- 有几项测试要用作者本机的对局留底，找不到时会直接跳过并算通过。

## 命令行

不开窗口、只打印一局的数据：

```powershell
cargo run --release -p radar-cli -- --karma --pretty
```

不给文件时读游戏 `replays` 目录下最新的对局；`--region ASIA|NA|EU|RU` 指定区服，`--game 目录` 指定游戏位置。

程序每次启动都会自己去拉最新的船表和船强弱表，exe 里带的那份只是拉不到时的底。

## 发布

把 `radar-app.exe` 单独发，或者压成 zip。程序没有别的文件。
