# 编译手册

## 环境

- Windows 10 / 11，64 位。
- Rust 稳定版，MSVC 工具链(`stable-x86_64-pc-windows-msvc`)。发布版是用 Rust 1.99.1 编的，更旧的版本没有试过。
- Visual Studio Build Tools 的「使用 C++ 的桌面开发」(链接器和 Windows SDK)。
- Git。界面工具包 [windows-widget-kit](https://github.com/Simohara/windows-widget-kit) 由 cargo 按 `crates/radar-app/Cargo.toml` 里钉住的提交自动拉取，不用手动下载。

## 编译桌面程序

```powershell
git clone https://github.com/Simohara/potato-radar
```

```powershell
cargo build --release -p radar-app --target-dir target/portable
```

产物是 `target\portable\release\radar-app.exe`，单个文件，约 14 MB；从头编约 1 分半钟。

## 胜率计算和实体定义

胜率计算是预编译好的 `crates/radar-model-sys/lib/x86_64-pc-windows-msvc/radar_model.lib`，编译时直接链接，不用另外准备文件，只支持 Windows x64。

读对局要用游戏的实体定义。编译时 `crates/radar-app/build.rs` 从 `RADAR_MODELS`(默认 `%LOCALAPPDATA%\potato-radar\model\export`)下的 `defs\<游戏版本>.json` 把它嵌进 exe；没有时编译照样通过，只是会打印警告，编出来的程序跟不了对局中的实况。Releases 里的 exe 带着它。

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

## macOS 与局域网（主辅机分离）

同一台路由器下的两台机器可以一台只开游戏、一台只开软件（有线、无线一样）：

- **主机（开游戏的那台，Windows）**：在设置里勾上「允许局域网连接」，窗口会把自带的后台服务带 `--lan` 重启（第一次运行 Windows 防火墙可能会询问，要允许）。也可以命令行跑 `radar-app.exe serve --lan`（或 `cargo build --release -p radar-cli` 后的 `radar-cli serve --lan`）。`serve` 默认只监听 `127.0.0.1`；`--lan` 绑到所有网卡并把局域网地址打印出来（如 `http://192.168.1.20:5174/battle`），`--host IP` 只绑一个网卡，其余参数同 `serve`。主机算好阵容、评分、实况胜率和历史，别的机器只读它。
- **辅机（只开软件的那台，macOS）**：`cargo build --release -p radar-mac`，直接运行 `./target/release/radar-mac` 就行：启动时会用 UDP 广播（和 HTTP 同端口）自动寻找同网段的主机并连上；也可以在窗口里点「自动寻找主机」，或手动填地址（`radar-mac 192.168.1.20:5174`，或在「设置」里填，记在数据目录的 `mac-ui.json`）。主机换了 IP 也不用改配置。
- 辅机读主机的 `/battle`、`/live`、`/frames`、`/history`，显示 阵容 / 实况 / 历史 三页。

macOS 说明：

- `radar-app`（Win32 + Direct2D）仍是 Windows 专用；macOS 上的窗口是 `crates/radar-mac`（egui），界面只做了主辅机查看用的部分。
- 胜率模型 `radar_model.lib` 只有 Windows x64：macOS 编译 `radar-core` / `radar-cli` 时 `radar-model-sys` 用一个无模型的宿主机（每个调用都答「没有模型」），所以 macOS 本地跑 `serve` 没有实时/赛前胜率；主辅机模式下这些都由主机算好，不受影响。
- macOS 的数据目录是 `~/Library/Application Support/potato-radar`（其他 Unix 是 `$XDG_DATA_HOME/potato-radar` 或 `~/.local/share/potato-radar`）。
- 需要模型的测试（`radar-cli` 的 `learn`、排位相关的几项）在没有模型的平台上直接跳过。

## 发布

把 `radar-app.exe` 单独发，或者压成 zip。程序没有别的文件。
