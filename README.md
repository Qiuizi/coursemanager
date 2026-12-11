<p align="center">
  <img src="src-tauri/icons/icon.png" width="74" height="74" alt="">
</p>
<h1 align="center">CourseManager</h1>
<p align="center">一门课，一个地方。课程资料、截止日期和学习问答，不再散在不同窗口。</p>
<p align="center">
  <a href="https://github.com/Qiuizi/CourseManager/releases/latest">下载 Windows 版</a>
  &nbsp;·&nbsp; <a href="#配置-ai-助手">配置 AI</a>
  &nbsp;·&nbsp; <a href="#从-courseworkspace-迁移">迁移旧资料库</a>
</p>

![CourseManager 的课程界面：左侧为学期和课程，右侧并排显示资料与待办](docs/coursemanager.png)

## 下载并打开

**Windows 10/11 x64**。在 [最新 Release](https://github.com/Qiuizi/CourseManager/releases/latest) 的 Assets 里按你的需要选一个：

| 文件 | 适合谁 | 用法 |
| --- | --- | --- |
| `*-Windows-x64-Setup.exe` | 想从开始菜单打开 | 运行安装程序，按向导完成 |
| `*-Windows-x64-Portable.zip` | 不想安装 | 解压后双击 `CourseManager.exe` |
| `SHA256SUMS.txt` | 想核验下载 | 用 `Get-FileHash -Algorithm SHA256` 比对 |

依赖 Microsoft Edge WebView2 Runtime，不需要单独安装 .NET 或 Node.js。当前安装包未做 Windows 代码签名，SmartScreen 可能显示提示；请从本仓库的 Release 下载并按需校验。

## 初次使用

1. 在左栏建立一个学期，点学期旁的 **＋** 加课程。
2. 把老师发的讲义或作业文件拖入窗口，检查归属后导入。文件只复制，同课同内容去重，同名不同内容不覆盖。
3. 在课程里记录截止日期；回到**总览**就能看到待办，在**资料**里按名称或课程搜索。

## 配置 AI 助手

打开左栏的 **AI 助手**，填写你在 [DeepSeek 控制台](https://platform.deepseek.com/) 创建的 API Key，再选模型开始对话。可以让它解释概念、梳理复习计划，或针对你主动粘贴的资料提问。

- **DeepSeek Flash** 适合日常提问，也可切换 **DeepSeek V4 Pro**。API 用量由你的 DeepSeek 账户承担。
- Key 仅保留在本次应用会话；关闭应用后需重新填写，不写入资料库或配置文件。
- 只有点击发送时，Rust 后端才把当前问题及必要的聊天上下文交给 DeepSeek。不会自动读取课程、打开本地文件或上传整个资料库。不使用 AI 时，课程、搜索和待办仍可离线使用。
- 这是学习问答，不等同于旧版 JARVIS 的自动整理、工具调用或知识地图。

![CourseManager AI 助手：模型选择、示例问题和输入区](docs/assistant.png)

## 从 CourseWorkspace 迁移

在左下角点 **连接旧资料库**，选择包含 `workspace.json` 的目录。CourseManager 会添加活跃的学期与课程，并在原位置索引已有的课程文件和已归课的收件。旧资料可搜索、定位；点 **刷新旧资料** 同步目录变化。原文件不复制、不改写。

旧待办、未分类收件和知识地图不会自动迁移。请保留旧资料库。新资料库默认在 `%LOCALAPPDATA%\cn.qiuizi.coursemanager`，可从应用中打开；备份时建议先关闭应用。

## 从源码构建

开发需要 Rust（MSVC 工具链）、Visual Studio C++ Build Tools 和 WebView2。只有制作安装器时才需要 Node.js/npm。

```powershell
cargo test --manifest-path core/Cargo.toml --locked
cargo test --manifest-path src-tauri/Cargo.toml --locked
cargo build --manifest-path src-tauri/Cargo.toml --release --locked
.\src-tauri\target\release\coursemanager.exe
```

用 `pwsh -File scripts/package-windows.ps1` 生成安装包、便携 ZIP 和校验清单。发布记录见 [Changelog](CHANGELOG.md)；界面取舍与同类项目调研见 [设计说明](docs/design.md) / [GitHub 参考](docs/benchmarks.md)。
