# 天堂 · JMComic3-RS

基于 [piehang/jmcomic3-mod](https://github.com/piehang/jmcomic3-mod)（JMComic3 v2.1.12 修改版）完整协议逆向提取的 **纯 Rust 核心 + Tauri v2 跨平台（Windows 桌面端 + Android APK）** 精简重构版。

## 核心特性

- **零广告、零臃肿**：彻底移除原版 Capacitor/React/MUI/Cordova 运行时、80+ 广告位、游戏/电影板块、开屏倒计时与赞助弹窗；默认简体中文（`lang=CN`），启动直达主页。
- **100% 忠实兼容 JMComic3 v2.1.12 协议**：
  - 自动发现并并发测速 `newsvr-2025.txt` 线路（含内置 AES-256-ECB 备用线路兜底）与图源分流（`app_shunts`）。
  - 纯 Rust 实现 `Token`/`Tokenparam` 签名、AES-256-ECB 响应解密与多线程章图拼图反混淆还原（WebP/JPEG/PNG 原生解码，零 C 依赖）。
  - 核心签名、解密与拼图算法已通过 `rust-anything` 与原版 JS 逻辑进行 1,246 组用例等价性录制与 `gate` 验证。
- **完整漫画功能**：
  - 首页精选（含「查看更多」）、最新更新、随机推荐
  - 分类筛选、子分类、日/周/月/总/爱心/图片排行榜、主题标签
  - 每周必看（分期与日漫/韩漫切换）
  - 关键词搜索 + JM 车牌号直达 + 热门搜索 + 本地搜索历史
  - 漫画详情（作者/作品/角色/标签点击搜索、相关推荐、章节目录、点赞）
  - 沉浸式阅读器（条漫连续下拉 / 单页左右翻页、画幅与缩放、自动隐藏 HUD、阅读进度记忆、预加载、离线直读）
  - 账号登录、云端收藏夹（新建/删除/移动文件夹）、云端历史同步、评论区（查看/回复/发表/点赞/删除）
  - 本地书架、本地阅读历史、多并发章节离线下载器（断网可离线阅读）
- **极简现代阅读器设计**：支持 **暗夜 / 护眼纸感 / 纯净浅色** 三套主题，桌面侧边栏与移动端底部导航自适应。
- **高并发加速与多 CDN 容灾**：
  - 内置并动态扩展 6+ 官方互通图床镜像池，支持 **2.2s 对冲竞速（Hedged Request）**、自动冷却降级与故障转移。
  - Rust 侧 **10 并发**（可在设置中调至 `4 / 8 / 10 / 16`）阅读后台预取与独立高优通道、内存 LRU 缓存（桌面/安卓 64 MB、iOS 32 MB）、Singleflight 请求去重与前端自动 3 次重试。
  - Windows 自动识别系统代理与环境变量，支持「自动检测 / 手动指定 / 强制直连」三模式切换。
- **应用标识对齐原 Mod**：应用名「天堂」、Android 包名 `com.a7m3p9xv.t6qk2z9.app` / iOS 包名 `com.a7m3p9xv.t6qk2z9.ios`（均与官方版共存）、沿用原仓库白色圆底小猫图标。

## 目录结构

| 路径 | 说明 |
| --- | --- |
| `crates/jm-core/` | 纯 Rust 核心库（协议加解密、拼图反混淆、线路测速、全量 API、本地存储、离线下载） |
| `src-tauri/` | Tauri v2 跨平台宿主（IPC 命令 + `jmimg://` 异步图片缓存与拼图还原协议） |
| `ui/` | 零构建依赖轻量现代前端（原生 ES Modules + CSS 主题系统） |
| `rust/` | `DECISIONS.md`、`GLOSSARY.md`、`MAP.md` 与 `rust-anything` 等价性验证工程 |
| `build-windows.ps1` | Windows Release 单文件 EXE 构建脚本（自动 `subst` ASCII 路径） |
| `build-android.ps1` | Android ARM64 APK 构建脚本（自动 `subst` ASCII 路径） |
| `build-ios.sh` | macOS 本地一键构建无签名 iOS ARM64 `.ipa` 脚本（适配巨魔 / AltStore / SideStore / Sideloadly） |
| `.github/workflows/build-apple.yml` | GitHub Actions 云端 `macos-latest` 免费自动打包 iOS `.ipa`（及可选 macOS `.dmg`）工作流 |

## 构建方法

```powershell
# 运行纯 Rust 核心单元测试
cargo test -p jm-core

# 运行真实线上接口端到端测试（可选代理）
$env:HTTPS_PROXY='http://127.0.0.1:7877'
cargo test -p jm-core --test live_api -- --ignored --nocapture

# 构建 Windows Release EXE
powershell -ExecutionPolicy Bypass -File .\build-windows.ps1

# 构建 Android ARM64 APK
powershell -ExecutionPolicy Bypass -File .\build-android.ps1
```

### 构建 iOS `.ipa`（iPhone / iPad）

- **方式 A（无需 Mac，推荐）**：将本目录推送到你的 GitHub 仓库 → 打开 **Actions → Build Apple (iOS IPA & macOS DMG) → Run workflow** → 等待约 4~6 分钟即可在 Artifacts 下载 `天堂-JMComic3-RS-v2.1.12-ios-arm64.ipa`。
- **方式 B（本地 Mac，需 Xcode）**：
  ```bash
  chmod +x ./build-ios.sh && ./build-ios.sh
  ```
- **安装到 iPhone / iPad**：使用 **巨魔 TrollStore**（永久免签）、**AltStore / SideStore**、**Sideloadly** 或 **爱思助手** 直接导入 `.ipa` 安装即可。包名为 `com.a7m3p9xv.t6qk2z9.ios`，可与官方版共存。

## 免责声明

本项目仅供个人学习与技术研究使用，请于 24 小时内自行删除，不得用于商业用途。
