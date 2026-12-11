# CourseManager

在一个桌面窗口管理学期、课程资料和截止日期。CourseManager 在本机整理文件，不需要账号、云端服务或后台上传。

![CourseManager 的课程视图](docs/coursemanager.png)

## 三步开始

1. 打开 Windows x64 版 `CourseManager.exe`，新建学期与课程。
2. 点击「收资料」或拖入文件，核对归属后导入。可以给整批设置同一门课，也可逐个分配。
3. 在课程中新建待办和截止日期；从总览看最近任务，在资料库定位原样存放的副本。

**从 CourseWorkspace 过来？** 左下角可选择旧资料库根目录并预览。首版只导入活跃的学期与课程名称，旧待办和资料不会自动迁移，原目录不会被修改。资料可随后从旧目录选择导入。

## 文件怎么存

- Windows 默认保存在 `%LOCALAPPDATA%\cn.qiuizi.coursemanager`，可从应用中查看位置。关闭应用后，备份整个目录即可同时保留资料和索引；开发或测试可用 `COURSEMANAGER_HOME` 指定独立目录。
- 导入只复制文件；同课程相同内容会去重，同名不同内容不会被覆盖。学期与课程名称和内部 ID 分离。
- 首版面向 Windows x64，使用系统 WebView2。暂不提供课程平台登录、跨设备同步或旧资料自动迁移。

## 从源码运行

需要 Rust、Windows MSVC C++ Build Tools 和 WebView2 Runtime；应用本身不需要 Node.js 或 .NET 运行时。

```powershell
cargo test --manifest-path core/Cargo.toml --locked
cargo build --manifest-path src-tauri/Cargo.toml --release --locked
.\src-tauri\target\release\coursemanager.exe
```

`core/` 负责课程、去重和本地存储，`src-tauri/` 负责窗口与原生文件操作，`ui/` 是无需打包脚本的界面。[设计依据：十个 GitHub 参考项目](docs/benchmarks.md)。
