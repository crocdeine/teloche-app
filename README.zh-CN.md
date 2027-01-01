<p align="center">
  <picture>
    <source media="(prefers-color-scheme: dark)" srcset="images/logo-sombre.svg">
    <img src="images/logo-clair.svg" alt="Téloche" width="420">
  </picture>
</p>

<p align="center">
  适用于 Mac 和 iPhone 的 IPTV 播放器。Téloche 会合并各个来源的流，让每个频道只显示一次；测量流的真实画质；画面出现故障时自动切换到其他流。Téloche 没有服务器，一切都在你的设备上完成。
</p>

<p align="center">
  <a href="https://github.com/crocdeine/teloche-app/releases/latest"><img src="https://img.shields.io/badge/版本-0.3-FF9F0A" alt="版本 0.3"></a>
  <img src="https://img.shields.io/badge/macOS-14%2B-0A84FF?logo=apple" alt="macOS 14+">
  <img src="https://img.shields.io/badge/iOS-17%2B-0A84FF?logo=apple" alt="iOS 17+">
  <img src="https://img.shields.io/badge/SwiftUI-F05138?logo=swift&amp;logoColor=white" alt="SwiftUI">
  <img src="https://img.shields.io/badge/Rust-B7410E?logo=rust&amp;logoColor=white" alt="Rust">
  <a href="LICENSE"><img src="https://img.shields.io/badge/MPL--2.0-30D158" alt="MPL-2.0"></a>
</p>

<p align="center"><a href="README.md">English</a> · <a href="README.fr.md">Français</a> · <a href="README.de.md">Deutsch</a> · <a href="README.es.md">Español</a> · <b>简体中文</b></p>

<p align="center">
  <a href="#工作原理">工作原理</a> •
  <a href="#功能">功能</a> •
  <a href="#安装">安装</a> •
  <a href="#初次设置">初次设置</a> •
  <a href="#常见问题">常见问题</a>
</p>

<p align="center">
  <img src="images/apercu-zh.svg" alt="Mac 和 iPhone 上的 Téloche" width="100%">
  <br><sub>首页示意图。频道和节目均为虚构。</sub>
</p>

> **Téloche 不提供任何频道、电影或播放列表。** 你需要添加自己有权使用的来源。

> **0.3 版。** Téloche 仍处于早期阶段：部分功能只在少数设备上试用过，请参阅[项目状态](#项目状态)。App 支持简体中文、英语、法语、德语和西班牙语。

## 工作原理

<p align="center"><img src="images/etapes-zh.svg" alt="添加、识别、测量、观看" width="100%"></p>

1. **添加**：输入 Xtream 账户或 M3U 播放列表（地址或文件），可以添加多个。
2. **识别**：Téloche 会整理名称，并与按国家和地区划分的词典进行比对。“FR | 示例 1 FHD”和“示例 1 HD”会合并为一个频道“示例 1”。无法确定时，它会询问你，而不是猜测。
3. **测量**：逐个打开流（不显示画面、不播放声音），读取真实分辨率。名为“4K”但实测为 1080 的流会显示为 FHD。
4. **观看**：播放最佳的流。如果出现黑屏或中断，会切换到同一频道的其他流。如果画面冻结，“换一个流”按钮会亮起，由你决定。

## 功能

<table>
<tr>
<td valign="top" width="50%">

### 📺 电视

- 可选择画质、提供商、音轨和字幕
- 声音或缓冲有问题时，可使用“换一个流”按钮
- 电视节目指南（XMLTV）：正在播出的节目、各频道节目单、“今晚”、提醒
- 回看过往节目（需 Xtream 来源提供存档）
- 录制正在观看的频道，无需重新编码
- 频道按类别或套餐分组，以卡片或列表显示
- 收藏、最近观看的频道，可重命名、隐藏或重新排序频道
- 按主题分类的直播赛事与活动

</td>
<td valign="top" width="50%">

### 🎬 电影和剧集（Xtream 来源）

- 同一作品的所有版本集中在一个页面，可选择语言和画质
- 继续播放、已看标记、个人列表
- 自动播放下一集、“我看到哪了？”提示、标出缺少的剧集
- 使用你自己的免费密钥：详细信息和评分（TMDB）、字幕（OpenSubtitles）

</td>
</tr>
<tr>
<td valign="top" colspan="2">

### 💻 Mac 和 iPhone

- **Mac**：始终可见的小窗口，⌘K 快速搜索，⌘L 频道列表
- **iPhone**：通过本地网络遥控 Mac，锁屏时可收听广播
- 在“聚焦”中搜索收藏的频道，自动备份设置和更正

</td>
</tr>
</table>

## 安装

请从[发布页面](https://github.com/crocdeine/teloche-app/releases/latest)下载最新版本。Téloche 未在 App Store 上架，也没有使用付费的 Apple 开发者账户签名，因此 Mac 和 iPhone 需要多一个步骤。

### Mac (.dmg)

需要配备 Apple 芯片的 Mac（不支持 Intel Mac）和 macOS 14 或更高版本。

1. 打开 `.dmg` 文件，将 **Téloche** 拖到**应用程序**文件夹。
2. 打开 Téloche。macOS 会提示无法验证此 App：点按**完成**。
3. 前往**系统设置 → 隐私与安全性**，向下滚动，在 Téloche 旁点按**仍要打开**。每个版本只需操作一次。

更新后，macOS 可能会要求输入 Mac 的密码，以便 Téloche 读取已保存的账户：输入密码，然后点按**始终允许**。

### iPhone (.ipa)

需要 iOS 17 或更高版本。iPhone 只能运行已签名的 App，因此需要使用 [AltStore](https://altstore.io)、[SideStore](https://sidestore.io) 或 [Sideloadly](https://sideloadly.io) 等工具，以你自己的 Apple 账户为 `.ipa` 文件签名。使用免费 Apple 账户时，App 需要每 7 天续签一次；这些工具可以代为完成。

你也可以按照下文说明，使用 Xcode 自行构建。

### 从源代码构建

需要 Xcode（使用 27.3 版开发）、稳定版 [Rust](https://rustup.rs)（使用 1.99 版开发）和一个 Apple 账户（免费账户即可）。

```bash
git clone https://github.com/crocdeine/teloche-app.git
cd teloche-app
rustup target add aarch64-apple-darwin aarch64-apple-ios
bash outils/recuperer-vlckit.sh   # VLCKit, ~340 MB
open apple/Teloche.xcodeproj
```

在 Xcode 中选择 **Teloche** target → **Signing & Capabilities**，选择你的团队，并将 Bundle Identifier 替换为你自己的。选择你的 Mac 或 iPhone，然后按 ⌘R 运行。Rust 核心会自动构建，首次构建需要较长时间。

## 初次设置

首次启动时选择你所在的国家或地区，然后打开**设置 → 来源 → 添加来源…** 未选择的国家或地区的频道会集中显示在最下方的“其他国家或地区”中。App 会使用设备的语言，你可以在**设置 → 语言**中更改。

| 类型 | 需要填写 |
|---|---|
| Xtream 账户 | 服务器、用户名、密码 |
| 播放列表（地址） | M3U 播放列表的地址 |
| 播放列表（文件） | 设备上的 M3U 文件 |

其他设置均为可选：

| 设置 | 作用 |
|---|---|
| 电视节目指南 | 添加外部 XMLTV 节目指南，或校正其时间偏移 |
| 播放 | 限制画质以节省流量 |
| 电影和剧集（TMDB） | [TMDB](https://www.themoviedb.org/settings/api) 密钥：详细信息、评分和流媒体平台 |
| 字幕 | [OpenSubtitles](https://www.opensubtitles.com/consumers) 密钥和搜索语言 |
| 台标 | 导入你自己的频道台标；App 不附带任何台标 |

## ⚠️ 安全与隐私

**你的登录信息。** 用户名、密码和密钥保存在设备的钥匙串中，不会包含在备份或 App 日志里。

**Xtream 协议的局限。** 该协议会把用户名和密码写入每个流的地址。如果你的来源使用 `http://` 而非 `https://`，这些信息会在网络上以明文传输。请使用专用密码，并且**绝不要公开流地址**，即使是为了报告问题。

**App 会连接哪些服务。** Téloche 没有账户、没有服务器，也不进行跟踪，但会连接：

| 服务 | 何时 |
|---|---|
| 你的来源和节目指南 | 播放列表、播放、电视节目指南、图像 |
| TMDB | 输入密钥后：查找你的电影和剧集标题、图像 |
| IMDb | 下载公开的评分文件，每周最多一次 |
| TheIntroDB | 播放已识别的剧集时，用于提供跳过片头的选项（可在设置中关闭） |
| OpenSubtitles | 使用你的密钥搜索字幕时 |

## 常见问题

<details>
<summary><b>为什么提示连接被占用？</b></summary>

许多来源同一时间只允许一个连接。Téloche 会遵守此限制，你可以在**设置 → 来源**中调整。

</details>

<details>
<summary><b>为什么某个频道被归入“其他”？</b></summary>

其名称未能识别。你可以使用来源的**匹配**按钮自行匹配，更正会被保留。

</details>

<details>
<summary><b>是否支持 Android、Windows 或电视？</b></summary>

目前不支持。正在考虑推出电视版本，暂无日期。

</details>

<details>
<summary><b>如何报告问题？</b></summary>

请用英语或法语提交 [issue](https://github.com/crocdeine/teloche-app/issues)，并注明 macOS 或 iOS 版本以及操作过程。切勿附上流地址、登录信息或播放列表。

</details>

## 架构

```
coeur/      Rust 核心：来源、识别、测量、节目指南、SQLite 数据库
apple/      适用于 Mac 和 iPhone 的 SwiftUI App，使用 VLCKit 播放
donnees/    频道词典，每个国家或地区一个文件
outils/     构建 App 所需的两个脚本
images/     本页使用的标志和插图
```

核心包含全部逻辑，App 负责显示和播放，两者通过 [UniFFI](https://github.com/mozilla/uniffi-rs) 连接。代码中的名称和注释使用法语。运行核心测试：`cd coeur && cargo test`。

## 项目状态

Téloche 是个人项目。电视功能最为成熟，电影和剧集功能较新。将频道从 Mac 转到 iPhone（接力）以及 OpenSubtitles 字幕功能已编写完成，但尚未在实际环境中试用。翻译未经母语人士审校，欢迎指正。

## 许可证与致谢

代码采用 [MPL-2.0](LICENSE) 许可证。所用组件及其许可证：[THIRD-PARTY.md](THIRD-PARTY.md)（英文）。

- 视频播放：VideoLAN 的 [VLCKit](https://code.videolan.org/videolan/VLCKit)（LGPL-2.1）
- 频道数据：[iptv-org](https://github.com/iptv-org/database)
- This product uses the TMDB API but is not endorsed or certified by TMDB.
- 流媒体平台信息：JustWatch 数据。
- IMDb 评分：[IMDb](https://developer.imdb.com/non-commercial-datasets/) 公开文件，仅限个人非商业用途。

频道和服务名称归其各自所有者所有。Téloche 与它们均无关联。
