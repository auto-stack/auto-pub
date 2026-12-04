//! AutoPub 桌面应用入口。应用实现在 `app.rs`。

mod app;

fn main() -> auto_ui_runtime::ui::AppResult<()> {
    app::main()
}
