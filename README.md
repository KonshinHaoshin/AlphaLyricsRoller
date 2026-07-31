# AlphaLyricsRoller

面向 macOS 的透明滚动歌词编辑器。导入音频后可以使用本地 Whisper 生成句级字幕，也可以直接导入 SRT、ASS/SSA；编辑完成后导出透明 WebM 或 MOV，适合网页、Final Cut Pro、Premiere 和 DaVinci Resolve。

> 当前版本是 v1 原型，首发平台为 macOS，字幕同步粒度为句/行，不包含逐词卡拉 OK。

## 功能

- 导入 SRT、ASS、SSA，保留多行字幕和同起始时间的双语歌词组。
- 导入 MP3、WAV、M4A、AAC、FLAC、OGG，并读取音频时长。
- 使用本地 whisper.cpp 转写，模型下载后可离线生成可编辑字幕。
- 编辑文本、开始/结束时间，新增、删除、拆分、合并并按时间排序。
- Apple Music 风格滚动布局：当前句高亮、放大、平滑过渡，前后句渐隐。
- 预览背景可切换为深色、黑色、白色、透明棋盘格或自定义颜色。
- 输出透明 WebM（VP9 Alpha，文件更小）或 MOV（ProRes 4444，适合后期剪辑），可选择是否携带原始音频。
- 默认画布为 `1080 × 1920 / 30 FPS`，可修改画布、帧率、时长和歌词样式。

## 环境要求

- macOS 12 或更高版本。
- Node.js 18+、npm。
- Rust stable 和 Tauri 2 的 macOS 构建工具。
- FFmpeg：需要 `ass`/libass 滤镜、ProRes 编码器和 VP9 编码器。
- whisper.cpp 的 `whisper-cli`，以及首次使用时下载的多语言模型。

可以使用 Homebrew 安装常用依赖：

```sh
brew install ffmpeg whisper-cpp
```

确认依赖可用：

```sh
ffmpeg -filters | grep ass
whisper-cli --help
```

## 开发运行

```sh
npm install
npm run tauri -- dev
```

首次打开应用后，在左侧点击“下载 Whisper 模型”。模型会保存到 macOS 应用数据目录，之后可以在没有网络的情况下转写。

如果依赖不在 PATH 中，可以显式指定路径：

```sh
export LYRICS_ROLLER_FFMPEG=/absolute/path/to/ffmpeg
export LYRICS_ROLLER_FFPROBE=/absolute/path/to/ffprobe
export LYRICS_ROLLER_WHISPER_CLI=/absolute/path/to/whisper-cli
npm run tauri -- dev
```

## 构建 macOS 应用

```sh
npm run tauri -- build --bundles app
```

构建产物位于 Cargo `target-dir` 下的 `release/bundle/macos/`（以及 `release/bundle/dmg/`）。项目已将 Cargo target 目录固定到本机缓存目录，避免在外置盘上构建时被 macOS AppleDouble 文件（`._*`）污染。

## 使用流程

1. 点击“导入 SRT / ASS”或“导入音频”。
2. 导入音频后，下载模型并点击“从音频生成字幕”，或直接编辑导入的时间轴。
3. 在右侧调整字体、字号、颜色、描边、阴影、透明度、对齐和高亮位置。
4. 点击左侧任意歌词，播放头会跳转到该句开始时间；底部播放条可预览滚动效果。
5. 在“透明导出”中选择 WebM 或 MOV，并决定是否包含原始音频。
6. 点击“导出透明视频”。导出的视频背景保持透明，预览背景只影响编辑器显示。

## 项目文件

项目保存为 `.lyricsroller.json`，包含：

- 画布尺寸、帧率和时长；
- 音频文件引用；
- 字幕 Cue（文本、开始时间、结束时间）；
- 歌词样式和预览背景；
- 导出格式及音轨设置。

音频和字体使用绝对路径引用。将项目移动到另一台 Mac 时，需要重新选择这些文件。

## 技术结构

```text
src/                  React + TypeScript 编辑器和实时预览
src/lib/              时间格式化等前端工具
src-tauri/src/model.rs       项目、字幕、样式数据模型
src-tauri/src/subtitles.rs   SRT / ASS / SSA 解析
src-tauri/src/renderer.rs    滚动布局和 ASS 动画事件生成
src-tauri/src/services.rs    音频探测、Whisper、FFmpeg 导出
```

前端预览和 Rust 导出共用同一套时间轴数据。导出阶段由 FFmpeg + libass 生成透明 RGBA 字幕层：WebM 使用 VP9 Alpha，MOV 使用 ProRes 4444。

## 验证

```sh
npm run check
npm run build

cd src-tauri
cargo fmt --check
cargo test
cargo check
```

## 排错

- **找不到 FFmpeg**：安装带 libass 的 FFmpeg，或设置 `LYRICS_ROLLER_FFMPEG` 和 `LYRICS_ROLLER_FFPROBE`。
- **没有 `ass` 滤镜**：执行 `ffmpeg -filters | grep ass`；没有输出时需要换用完整 FFmpeg 构建。
- **找不到 Whisper**：安装 `whisper-cpp`，或设置 `LYRICS_ROLLER_WHISPER_CLI`。
- **模型下载失败**：检查网络后重试；模型下载完成后转写过程不需要网络。
- **Tauri 构建出现 `._default.toml` UTF-8 错误**：确认使用项目内 `.cargo/config.toml` 指定的本机 Cargo 缓存目录，并删除后重新构建 `src-tauri/target`。

## 许可证

项目自身的许可证和随应用分发的 FFmpeg、whisper.cpp 许可证说明将在正式发布前补充。使用第三方组件时请遵守其各自许可证。
