# CourseManager

在一个桌面窗口管理学期、课程资料和截止日期。用类似 Finder 的栏位浏览课程，资料与待办并排显示。核心功能完全在本机运行，不需要账号，也不会把课程资料上传到服务器。

![CourseManager 的课程视图](docs/coursemanager.png)

## 三步开始

1. 打开 Windows x64 版 `CourseManager.exe`，新建学期与课程。
2. 点击「收资料」或拖入文件，核对归属后导入。可以给整批设置同一门课，也可逐个分配。
3. 在课程中新建待办和截止日期；从总览看最近任务，在资料库定位原样存放的副本。

**从 CourseWorkspace 过来？** 左下角选择「连接旧资料库」，选中包含 `workspace.json` 的目录并确认。CourseManager 导入活跃学期与课程名称，索引原位置的课程资料和已分配到课程的收件，可搜索并在资源管理器定位，不会移动或改写文件。「刷新旧资料」重新读取源目录。旧待办、未分类收件、知识地图和 JARVIS 不会转换为 Rust 版数据。

## 文件怎么存

- Windows 默认保存在 `%LOCALAPPDATA%\cn.qiuizi.coursemanager`，可从应用中查看位置。关闭应用后，备份整个目录即可保留新库文件及其索引；已连接的旧资料库仍需独立备份。开发或测试可用 `COURSEMANAGER_HOME` 指定独立目录。
- 导入只复制文件；同课程相同内容会去重，同名不同内容不会被覆盖。学期与课程名称和内部 ID 分离。
- 当前面向 Windows x64，使用系统 WebView2。暂不提供课程平台登录、跨设备同步或旧版 AI 功能。

## 从源码运行

需要 Rust、Windows MSVC C++ Build Tools 和 WebView2 Runtime；应用本身不需要 Node.js 或 .NET 运行时。

```powershell
cargo test --manifest-path core/Cargo.toml --locked
cargo build --manifest-path src-tauri/Cargo.toml --release --locked
.\src-tauri\target\release\coursemanager.exe
```

`core/` 负责课程、去重和本地存储，`src-tauri/` 负责窗口与原生文件操作，`ui/` 是无需打包脚本的界面。[设计依据：十个 GitHub 参考项目](docs/benchmarks.md)。
